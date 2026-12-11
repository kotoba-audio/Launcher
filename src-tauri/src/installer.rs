//! Téléchargement, extraction et installation des bundles VST3.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

use crate::elevation::{self, Job, Op};
use crate::error::{Error, Result};
use crate::github::{self, Asset};
use crate::registry::{self, InstalledPlugin};
use crate::{settings, AppState};

/// Événement Tauri écouté par le frontend (`listen("plugin-progress", …)`).
pub const PROGRESS_EVENT: &str = "plugin-progress";

/// Taille décompressée maximale acceptée (protection « zip bomb »).
const MAX_UNPACKED: u64 = 2 * 1024 * 1024 * 1024;
/// Délai maximal sans recevoir d'octet pendant un téléchargement.
const STALL_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Resolving,
    Downloading,
    Extracting,
    AwaitingElevation,
    Installing,
    Removing,
    Done,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress<'a> {
    pub repo: &'a str,
    pub stage: Stage,
    pub downloaded: u64,
    pub total: Option<u64>,
    /// 0–100, si la taille totale est connue.
    pub percent: Option<f64>,
}

fn emit(app: &AppHandle, repo: &str, stage: Stage, downloaded: u64, total: Option<u64>) {
    let percent = total.filter(|t| *t > 0).map(|t| (downloaded as f64 / t as f64 * 100.0).min(100.0));
    let _ = app.emit(PROGRESS_EVENT, Progress { repo, stage, downloaded, total, percent });
}

/// Dossier temporaire propre à une opération, supprimé automatiquement.
pub struct WorkDir(PathBuf);

impl WorkDir {
    pub fn new(repo: &str) -> Result<Self> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let path = std::env::temp_dir()
            .join("kotoba-launcher")
            .join(format!("{repo}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// Installe (ou met à jour) la dernière release publiée de `repo`.
pub async fn install_or_update(app: &AppHandle, state: &AppState, repo: &str) -> Result<InstalledPlugin> {
    let target_dir = settings::load(app)?.vst3_path;

    // On relit la release côté backend : jamais d'URL fournie par le frontend.
    emit(app, repo, Stage::Resolving, 0, None);
    let release = state
        .github
        .latest_release(repo)
        .await?
        .ok_or_else(|| Error::NoRelease(repo.to_owned()))?;
    let asset = github::select_asset(&release.assets)
        .cloned()
        .ok_or_else(|| Error::NoAsset(release.tag_name.clone()))?;

    let work = WorkDir::new(repo)?;
    let file_name = Path::new(&asset.name)
        .file_name()
        .map(|n| n.to_owned())
        .unwrap_or_else(|| "asset.zip".into());
    let archive = work.path().join(file_name);
    download(app, state, repo, &asset, &archive).await?;

    emit(app, repo, Stage::Extracting, 0, None);
    let staging = work.path().join("staging");
    let bundles = {
        let (archive, staging) = (archive.clone(), staging.clone());
        tauri::async_runtime::spawn_blocking(move || stage_bundles(&archive, &staging)).await??
    };

    // Retire les bundles de la version précédente qui ne seraient pas écrasés
    // (bundle renommé, ou dossier VST3 modifié entre-temps).
    let previous = registry::load(app)?.plugins.remove(repo);
    let mut ops = Vec::new();
    if let Some(prev) = &previous {
        for b in &prev.bundles {
            let overwritten = prev.install_dir == target_dir && bundles.contains(b);
            if !overwritten {
                ops.push(Op::Remove { path: prev.install_dir.join(b) });
            }
        }
    }
    ops.extend(bundles.iter().map(|b| Op::Install { src: staging.join(b), dst: target_dir.join(b) }));

    emit(app, repo, Stage::Installing, 0, None);
    apply_with_elevation(Job { ops }, work.path(), || {
        emit(app, repo, Stage::AwaitingElevation, 0, None)
    })
    .await?;

    let entry = InstalledPlugin {
        version: github::normalize_version(&release.tag_name),
        tag: release.tag_name,
        install_dir: target_dir,
        bundles,
        asset_name: asset.name,
        installed_at: now_unix(),
    };
    {
        let _lock = state.registry_lock.lock().await;
        let mut reg = registry::load(app)?;
        reg.plugins.insert(repo.to_owned(), entry.clone());
        registry::save(app, &reg)?;
    }
    emit(app, repo, Stage::Done, 0, None);
    Ok(entry)
}

/// Supprime les bundles d'un plugin et l'efface du registre.
pub async fn uninstall(app: &AppHandle, state: &AppState, repo: &str) -> Result<()> {
    let entry = registry::load(app)?
        .plugins
        .remove(repo)
        .ok_or_else(|| Error::NotInstalled(repo.to_owned()))?;

    emit(app, repo, Stage::Removing, 0, None);
    let ops = entry.bundles.iter().map(|b| Op::Remove { path: entry.install_dir.join(b) }).collect();
    let work = WorkDir::new(repo)?;
    apply_with_elevation(Job { ops }, work.path(), || {
        emit(app, repo, Stage::AwaitingElevation, 0, None)
    })
    .await?;

    let _lock = state.registry_lock.lock().await;
    let mut reg = registry::load(app)?;
    reg.plugins.remove(repo);
    registry::save(app, &reg)?;
    emit(app, repo, Stage::Done, 0, None);
    Ok(())
}

/// Applique le job directement ; en cas d'accès refusé, le relance via UAC.
async fn apply_with_elevation(job: Job, work_dir: &Path, on_elevate: impl FnOnce()) -> Result<()> {
    if job.ops.is_empty() {
        return Ok(());
    }
    let direct = {
        let job = job.clone();
        tauri::async_runtime::spawn_blocking(move || elevation::apply(&job)).await?
    };
    match direct {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            on_elevate();
            let work_dir = work_dir.to_path_buf();
            tauri::async_runtime::spawn_blocking(move || elevation::run_elevated(&job, &work_dir)).await?
        }
        Err(e) => Err(e.into()),
    }
}

/// Téléchargement en streaming avec progression (≈ 12 événements/s max).
async fn download(app: &AppHandle, state: &AppState, repo: &str, asset: &Asset, dest: &Path) -> Result<()> {
    let resp = state
        .github
        .http()
        .get(&asset.download_url)
        .header(reqwest::header::ACCEPT, "application/octet-stream")
        .send()
        .await?
        .error_for_status()?;
    let total = resp.content_length().or(Some(asset.size).filter(|s| *s > 0));

    let mut file = tokio::fs::File::create(dest).await?;
    let mut stream = resp.bytes_stream();
    let mut downloaded = 0u64;
    let mut last_emit = Instant::now();
    emit(app, repo, Stage::Downloading, 0, total);

    loop {
        let next = tokio::time::timeout(STALL_TIMEOUT, stream.next())
            .await
            .map_err(|_| Error::Other("téléchargement interrompu : aucune donnée reçue depuis 30 s".into()))?;
        let Some(chunk) = next else { break };
        let chunk = chunk?;
        file.write_all(&chunk).await?;
        downloaded += chunk.len() as u64;
        if last_emit.elapsed() >= Duration::from_millis(80) {
            emit(app, repo, Stage::Downloading, downloaded, total);
            last_emit = Instant::now();
        }
    }
    file.flush().await?;
    drop(file);
    emit(app, repo, Stage::Downloading, downloaded, total);

    if let Some(expected) = total {
        if downloaded != expected {
            return Err(Error::Other(format!(
                "téléchargement incomplet ({downloaded} / {expected} octets)"
            )));
        }
    }
    Ok(())
}

/// Prépare les bundles dans `staging` et renvoie leurs noms (`Koe.vst3`…).
fn stage_bundles(archive: &Path, staging: &Path) -> Result<Vec<String>> {
    fs::create_dir_all(staging)?;
    let name = archive.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if name.to_ascii_lowercase().ends_with(".vst3") {
        // Asset `.vst3` direct (ancien format mono-fichier).
        fs::copy(archive, staging.join(&name))?;
        return Ok(vec![name]);
    }
    extract_vst3_bundles(archive, staging)
}

/// Extrait de l'archive chaque bundle `*.vst3` (dossier ou fichier) vers `out`,
/// quel que soit son niveau d'imbrication (`Koe-1.0/VST3/Koe.vst3/...`).
pub fn extract_vst3_bundles(archive: &Path, out: &Path) -> Result<Vec<String>> {
    let mut zip = zip::ZipArchive::new(BufReader::new(File::open(archive)?))?;
    // nom du bundle → préfixe dans l'archive (le premier rencontré l'emporte)
    let mut roots: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut unpacked = 0u64;

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        // `enclosed_name` rejette les chemins absolus et les `..` (zip-slip).
        let Some(path) = entry.enclosed_name() else { continue };
        let comps: Vec<String> = path
            .components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect();
        if comps.iter().any(|c| c == "__MACOSX" || c.starts_with("._")) {
            continue;
        }
        // Premier composant en `.vst3` = racine du bundle (le binaire interne
        // `Contents/x86_64-win/Koe.vst3` porte aussi l'extension, d'où « premier »).
        let Some(idx) = comps.iter().position(|c| c.to_ascii_lowercase().ends_with(".vst3")) else {
            continue;
        };
        let bundle = comps[idx].clone();
        let prefix: PathBuf = comps[..idx].iter().collect();
        match roots.get(&bundle) {
            Some(p) if *p != prefix => continue, // doublon ailleurs dans l'archive
            Some(_) => {}
            None => {
                roots.insert(bundle.clone(), prefix);
            }
        }

        let mut dest = out.join(&bundle);
        dest.extend(&comps[idx + 1..]);
        if entry.is_dir() {
            fs::create_dir_all(&dest)?;
            continue;
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let remaining = MAX_UNPACKED.saturating_sub(unpacked);
        let mut file = File::create(&dest)?;
        let written = io::copy(&mut (&mut entry).take(remaining + 1), &mut file)?;
        // Conserve le bit exécutable (binaire `Contents/MacOS/<nom>` des bundles macOS).
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(mode & 0o777))?;
        }
        unpacked += written;
        if unpacked > MAX_UNPACKED {
            return Err(Error::Other("archive trop volumineuse une fois décompressée".into()));
        }
    }

    if roots.is_empty() {
        Err(Error::NoVst3InArchive)
    } else {
        Ok(roots.into_keys().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn extracts_nested_bundle_and_ignores_junk() {
        let root = std::env::temp_dir().join(format!("kotoba-zip-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let zip_path = root.join("koe.zip");

        let mut w = zip::ZipWriter::new(File::create(&zip_path).unwrap());
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, data) in [
            ("Koe-1.0/README.txt", &b"doc"[..]),
            ("Koe-1.0/VST3/Koe.vst3/Contents/x86_64-win/Koe.vst3", b"dll"),
            ("Koe-1.0/VST3/Koe.vst3/Contents/Resources/moduleinfo.json", b"{}"),
            ("__MACOSX/Koe-1.0/._Koe.vst3", b"junk"),
            ("../evil.vst3", b"evil"),
        ] {
            w.start_file(name, opts).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();

        let out = root.join("out");
        let bundles = extract_vst3_bundles(&zip_path, &out).unwrap();
        assert_eq!(bundles, vec!["Koe.vst3".to_string()]);
        assert_eq!(fs::read(out.join("Koe.vst3/Contents/x86_64-win/Koe.vst3")).unwrap(), b"dll");
        assert!(out.join("Koe.vst3/Contents/Resources/moduleinfo.json").exists());
        assert!(!root.join("evil.vst3").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn errors_without_bundle() {
        let root = std::env::temp_dir().join(format!("kotoba-zip-empty-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let zip_path = root.join("x.zip");
        let mut w = zip::ZipWriter::new(File::create(&zip_path).unwrap());
        w.start_file("readme.txt", SimpleFileOptions::default()).unwrap();
        w.finish().unwrap();
        assert!(matches!(extract_vst3_bundles(&zip_path, &root.join("o")), Err(Error::NoVst3InArchive)));
        fs::remove_dir_all(&root).unwrap();
    }
}
