//! Opérations fichiers sur le dossier VST3, avec repli UAC.
//!
//! Une opération est décrite par un [`Job`] sérialisable. Le launcher tente de
//! l'appliquer directement ; si Windows refuse l'accès (cas de
//! `C:\Program Files\Common Files\VST3`), il se relance lui-même via
//! `ShellExecuteExW("runas")` avec `--elevated-job <fichier>`. Le processus élevé
//! n'exécute que ce job (voir `main.rs`) puis se termine.
//!
//! Garde-fou : un job ne peut supprimer ou écrire que des chemins absolus dont le
//! nom se termine par `.vst3`.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

pub const ELEVATED_FLAG: &str = "--elevated-job";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Op {
    /// Supprime un bundle (dossier) ou un fichier `.vst3` s'il existe.
    Remove { path: PathBuf },
    /// Copie `src` (bundle préparé dans le dossier temporaire) vers `dst`, en remplaçant.
    Install { src: PathBuf, dst: PathBuf },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Job {
    pub ops: Vec<Op>,
}

impl Job {
    fn validate(&self) -> io::Result<()> {
        for op in &self.ops {
            match op {
                Op::Remove { path } => check_vst3_target(path)?,
                Op::Install { src, dst } => {
                    check_vst3_target(dst)?;
                    if !src.is_absolute() || !src.exists() {
                        return Err(invalid(format!("source introuvable : {}", src.display())));
                    }
                }
            }
        }
        Ok(())
    }
}

fn invalid(msg: String) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, msg)
}

fn check_vst3_target(path: &Path) -> io::Result<()> {
    let clean = path
        .components()
        .all(|c| matches!(c, Component::Prefix(_) | Component::RootDir | Component::Normal(_)));
    let named_vst3 = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase().ends_with(".vst3"))
        .unwrap_or(false);
    // Jamais un bundle à la racine d'un disque.
    let deep_enough = path.parent().and_then(Path::parent).is_some();
    if path.is_absolute() && clean && named_vst3 && deep_enough {
        Ok(())
    } else {
        Err(invalid(format!("chemin refusé : {}", path.display())))
    }
}

/// Applique le job avec les droits du processus courant.
pub fn apply(job: &Job) -> io::Result<()> {
    job.validate()?;
    for op in &job.ops {
        match op {
            Op::Remove { path } => remove_any(path)?,
            Op::Install { src, dst } => install(src, dst)?,
        }
    }
    Ok(())
}

fn remove_any(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

/// Copie vers `<dst>.kotoba-new`, puis échange avec l'ancien bundle : en cas
/// d'échec (DAW qui verrouille la DLL…), l'ancienne version reste en place.
fn install(src: &Path, dst: &Path) -> io::Result<()> {
    let parent = dst.parent().ok_or_else(|| invalid(format!("chemin refusé : {}", dst.display())))?;
    fs::create_dir_all(parent)?;

    let staged = with_suffix(dst, ".kotoba-new");
    let backup = with_suffix(dst, ".kotoba-old");
    remove_any(&staged)?;
    remove_any(&backup)?;
    copy_recursive(src, &staged).inspect_err(|_| {
        let _ = remove_any(&staged);
    })?;

    let had_previous = fs::symlink_metadata(dst).is_ok();
    if had_previous {
        if let Err(e) = fs::rename(dst, &backup) {
            let _ = remove_any(&staged);
            return Err(e);
        }
    }
    if let Err(e) = fs::rename(&staged, dst) {
        if had_previous {
            let _ = fs::rename(&backup, dst);
        }
        let _ = remove_any(&staged);
        return Err(e);
    }
    let _ = remove_any(&backup);
    Ok(())
}

fn copy_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    if fs::metadata(src)?.is_dir() {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        }
    } else {
        fs::copy(src, dst)?;
    }
    Ok(())
}

fn error_file(job_path: &Path) -> PathBuf {
    with_suffix(job_path, ".err")
}

/// Point d'entrée du processus élevé. `None` si le launcher est lancé normalement.
pub fn handle_cli() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()?.as_os_str() != OsStr::new(ELEVATED_FLAG) {
        return None;
    }
    let Some(job_path) = args.next().map(PathBuf::from) else {
        return Some(2);
    };
    let result = fs::read(&job_path)
        .and_then(|bytes| serde_json::from_slice::<Job>(&bytes).map_err(io::Error::other))
        .and_then(|job| apply(&job));
    match result {
        Ok(()) => Some(0),
        Err(e) => {
            let _ = fs::write(error_file(&job_path), e.to_string());
            Some(1)
        }
    }
}

/// Relance le launcher en administrateur (invite UAC) pour exécuter `job`,
/// et attend la fin du processus élevé.
#[cfg(windows)]
pub fn run_elevated(job: &Job, work_dir: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    const ERROR_CANCELLED: u32 = 1223;

    fn wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    let job_path = work_dir.join("elevated-job.json");
    fs::write(&job_path, serde_json::to_vec(job)?)?;
    let err_path = error_file(&job_path);
    let _ = fs::remove_file(&err_path);

    let exe = std::env::current_exe()?;
    let params = format!("{ELEVATED_FLAG} {}", quote_arg(&job_path.to_string_lossy()));

    let verb = wide(OsStr::new("runas"));
    let file = wide(exe.as_os_str());
    let params = wide(OsStr::new(&params));

    // SAFETY: structure POD initialisée à zéro puis remplie ; les buffers UTF-16
    // vivent jusqu'à la fin de la fonction ; le handle est fermé après usage.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = params.as_ptr();
        info.nShow = SW_HIDE;

        if ShellExecuteExW(&mut info) == 0 {
            let code = GetLastError();
            return Err(if code == ERROR_CANCELLED {
                Error::ElevationCancelled
            } else {
                Error::Other(format!("impossible de demander l'élévation (code Windows {code})"))
            });
        }
        if info.hProcess.is_null() {
            return Err(Error::Other("processus élevé introuvable".into()));
        }
        let mut exit_code: u32 = 1;
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut exit_code);
        CloseHandle(info.hProcess);

        if exit_code == 0 {
            Ok(())
        } else {
            let msg = fs::read_to_string(&err_path).unwrap_or_else(|_| format!("code de sortie {exit_code}"));
            Err(Error::ElevatedFailed(msg))
        }
    }
}

#[cfg(not(windows))]
pub fn run_elevated(job: &Job, _work_dir: &Path) -> Result<()> {
    let target = job
        .ops
        .iter()
        .map(|op| match op {
            Op::Remove { path } | Op::Install { dst: path, .. } => path.display().to_string(),
        })
        .next()
        .unwrap_or_default();
    Err(Error::PermissionDenied(target))
}

/// Échappement d'un argument selon les règles de `CommandLineToArgvW`.
#[cfg_attr(not(windows), allow(dead_code))]
fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_owned();
    }
    let mut out = String::from('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting() {
        assert_eq!(quote_arg(r"C:\Temp\job.json"), r"C:\Temp\job.json");
        assert_eq!(quote_arg(r"C:\Users\Jean Dupont\job.json"), r#""C:\Users\Jean Dupont\job.json""#);
        assert_eq!(quote_arg(r"C:\a b\"), r#""C:\a b\\""#);
    }

    #[test]
    fn rejects_non_vst3_targets() {
        let tmp = std::env::temp_dir();
        assert!(check_vst3_target(&tmp.join("Koe.vst3")).is_ok());
        assert!(check_vst3_target(&tmp).is_err());
        assert!(check_vst3_target(&tmp.join("..").join("x.vst3")).is_err());
        assert!(check_vst3_target(Path::new("relative/Koe.vst3")).is_err());
    }

    #[test]
    fn install_replaces_and_remove_deletes() {
        let root = std::env::temp_dir().join(format!("kotoba-elev-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let src = root.join("staging").join("Koe.vst3");
        fs::create_dir_all(src.join("Contents/x86_64-win")).unwrap();
        fs::write(src.join("Contents/x86_64-win/Koe.vst3"), b"v2").unwrap();
        let dst = root.join("VST3").join("Koe.vst3");
        fs::create_dir_all(dst.join("old")).unwrap();

        apply(&Job { ops: vec![Op::Install { src: src.clone(), dst: dst.clone() }] }).unwrap();
        assert_eq!(fs::read(dst.join("Contents/x86_64-win/Koe.vst3")).unwrap(), b"v2");
        assert!(!dst.join("old").exists());
        assert!(!with_suffix(&dst, ".kotoba-old").exists());

        apply(&Job { ops: vec![Op::Remove { path: dst.clone() }] }).unwrap();
        assert!(!dst.exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
