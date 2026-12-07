//! Commandes exposées au frontend via `invoke()`.

use futures_util::stream::{self, StreamExt};
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::error::Result;
use crate::github::{self, Asset, Release, Repo};
use crate::registry::{self, InstalledPlugin};
use crate::settings::{self, Settings};
use crate::{installer, AppState};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub name: Option<String>,
    /// Changelog Markdown de la release.
    pub notes: String,
    pub published_at: Option<String>,
    pub url: String,
    pub asset: Option<Asset>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PluginStatus {
    NotInstalled,
    UpdateAvailable { installed: String, latest: String },
    Installed { version: String },
    Unavailable { reason: String },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    /// Nom du dépôt GitHub, identifiant stable (`koe`).
    pub id: String,
    /// Nom affiché (`Koe`).
    pub name: String,
    pub description: Option<String>,
    pub repo_url: String,
    pub topics: Vec<String>,
    pub latest: Option<ReleaseInfo>,
    pub installed: Option<InstalledPlugin>,
    pub status: PluginStatus,
}

fn release_info(r: Release) -> ReleaseInfo {
    let asset = github::select_windows_asset(&r.assets).cloned();
    ReleaseInfo {
        version: github::normalize_version(&r.tag_name),
        tag: r.tag_name,
        name: r.name.filter(|n| !n.trim().is_empty()),
        notes: r.body.unwrap_or_default(),
        published_at: r.published_at,
        url: r.html_url,
        asset,
    }
}

fn status_for(latest: Option<&ReleaseInfo>, installed: Option<&InstalledPlugin>) -> PluginStatus {
    match (latest, installed) {
        (None, Some(i)) => PluginStatus::Installed { version: i.version.clone() },
        (None, None) => PluginStatus::Unavailable { reason: "Aucune release publiée".into() },
        (Some(l), _) if l.asset.is_none() => match installed {
            Some(i) => PluginStatus::Installed { version: i.version.clone() },
            None => PluginStatus::Unavailable { reason: format!("Pas de binaire Windows dans {}", l.tag) },
        },
        (Some(l), Some(i)) if github::is_newer(&l.tag, &i.tag) => PluginStatus::UpdateAvailable {
            installed: i.version.clone(),
            latest: l.version.clone(),
        },
        (Some(_), Some(i)) => PluginStatus::Installed { version: i.version.clone() },
        (Some(_), None) => PluginStatus::NotInstalled,
    }
}

/// Liste les plugins de `kotoba-audio` avec leur dernière release et leur état local.
///
/// Sélection : dépôts portant un topic `vst3`/`vst`/`plugin`/`audio-plugin` ;
/// si aucun n'en porte, repli sur tous les dépôts ayant au moins une release.
#[tauri::command]
pub async fn fetch_plugins(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<PluginInfo>> {
    let repos: Vec<Repo> = state
        .github
        .org_repos()
        .await?
        .into_iter()
        .filter(|r| !r.archived && !r.disabled && !r.is_launcher() && !r.name.starts_with('.'))
        .collect();

    let by_topic = repos.iter().any(Repo::has_plugin_topic);
    let candidates: Vec<Repo> = if by_topic {
        repos.into_iter().filter(Repo::has_plugin_topic).collect()
    } else {
        repos
    };

    // Releases récupérées en parallèle (8 requêtes simultanées max).
    let gh = &state.github;
    let releases: Vec<(Repo, Option<Release>)> = stream::iter(candidates)
        .map(|repo| async move {
            let release = gh.latest_release(&repo.name).await?;
            Ok::<_, crate::error::Error>((repo, release))
        })
        .buffered(8)
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .collect::<Result<_>>()?;

    let mut registry = registry::load(&app)?;
    let mut plugins = Vec::new();

    for (repo, release) in releases {
        // En mode repli, un dépôt sans release n'est pas un plugin.
        if release.is_none() && !by_topic {
            continue;
        }
        let installed = registry.plugins.remove(&repo.name).filter(InstalledPlugin::is_present);
        let latest = release.map(release_info);
        plugins.push(PluginInfo {
            status: status_for(latest.as_ref(), installed.as_ref()),
            name: github::display_name(&repo.name),
            id: repo.name,
            description: repo.description,
            repo_url: repo.html_url,
            topics: repo.topics,
            latest,
            installed,
        });
    }

    // Plugins encore installés dont le dépôt a disparu : affichés pour pouvoir les désinstaller.
    for (id, installed) in registry.plugins.into_iter().filter(|(_, i)| i.is_present()) {
        plugins.push(PluginInfo {
            status: status_for(None, Some(&installed)),
            name: github::display_name(&id),
            repo_url: format!("https://github.com/{}/{id}", github::ORG),
            id,
            description: None,
            topics: Vec::new(),
            latest: None,
            installed: Some(installed),
        });
    }

    plugins.sort_by_key(|p| p.name.to_lowercase());
    Ok(plugins)
}

/// Installe ou met à jour un plugin. La progression est émise sur `plugin-progress`.
#[tauri::command]
pub async fn install_or_update_plugin(
    app: AppHandle,
    state: State<'_, AppState>,
    repo: String,
) -> Result<InstalledPlugin> {
    github::validate_repo_name(&repo)?;
    let _busy = state.begin(&repo)?;
    installer::install_or_update(&app, &state, &repo).await
}

#[tauri::command]
pub async fn uninstall_plugin(app: AppHandle, state: State<'_, AppState>, repo: String) -> Result<()> {
    github::validate_repo_name(&repo)?;
    let _busy = state.begin(&repo)?;
    installer::uninstall(&app, &state, &repo).await
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Result<Settings> {
    settings::load(&app)
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings> {
    settings::save(&app, &settings)?;
    Ok(settings)
}

#[tauri::command]
pub fn default_vst3_path() -> String {
    settings::default_vst3_path().to_string_lossy().into_owned()
}
