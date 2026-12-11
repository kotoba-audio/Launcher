//! Accès à l'API publique GitHub de l'organisation `kotoba-audio`.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{header, Client, Response, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

pub const ORG: &str = "kotoba-audio";
/// Dépôts du launcher lui-même, exclus de la liste (comparaison insensible à la casse).
pub const LAUNCHER_REPOS: &[&str] = &["kotoba-launcher", "launcher"];
/// Topics GitHub qui désignent un dépôt de plugin.
pub const PLUGIN_TOPICS: &[&str] = &["vst3", "vst", "plugin", "audio-plugin"];

const API: &str = "https://api.github.com";
const API_TIMEOUT: Duration = Duration::from_secs(20);
const USER_AGENT: &str = concat!("kotoba-launcher/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, Deserialize)]
pub struct Repo {
    pub name: String,
    pub description: Option<String>,
    pub html_url: String,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub disabled: bool,
}

impl Repo {
    pub fn is_launcher(&self) -> bool {
        LAUNCHER_REPOS.iter().any(|l| self.name.eq_ignore_ascii_case(l))
    }

    pub fn has_plugin_topic(&self) -> bool {
        self.topics.iter().any(|t| PLUGIN_TOPICS.contains(&t.as_str()))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub name: Option<String>,
    pub body: Option<String>,
    pub html_url: String,
    pub published_at: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub name: String,
    pub size: u64,
    #[serde(rename(deserialize = "browser_download_url"))]
    pub download_url: String,
}

#[derive(Deserialize)]
struct ApiError {
    #[serde(default)]
    message: String,
}

pub struct GitHub {
    client: Client,
    /// Jeton optionnel (`KOTOBA_GITHUB_TOKEN`) pour dépasser 60 requêtes/heure.
    token: Option<String>,
}

impl GitHub {
    pub fn new() -> Result<Self> {
        let client = Client::builder()
            .user_agent(USER_AGENT) // obligatoire pour l'API GitHub
            .connect_timeout(Duration::from_secs(15))
            .build()?;
        let token = std::env::var("KOTOBA_GITHUB_TOKEN")
            .ok()
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty());
        Ok(Self { client, token })
    }

    pub fn http(&self) -> &Client {
        &self.client
    }

    /// GET JSON sur l'API ; `Ok(None)` pour un 404.
    async fn get_json<T: DeserializeOwned>(&self, url: &str) -> Result<Option<T>> {
        let mut req = self
            .client
            .get(url)
            .header(header::ACCEPT, "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .timeout(API_TIMEOUT);
        if let Some(token) = &self.token {
            req = req.bearer_auth(token);
        }
        let resp = req.send().await?;
        let status = resp.status();
        if status.is_success() {
            return Ok(Some(resp.json().await?));
        }
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if is_rate_limited(&resp) {
            return Err(Error::RateLimited(reset_hint(&resp)));
        }
        let message = resp.json::<ApiError>().await.map(|e| e.message).unwrap_or_default();
        Err(Error::GitHub(format!("HTTP {} {}", status.as_u16(), message).trim().to_owned()))
    }

    /// Tous les dépôts publics de l'organisation (paginé, 100 par page).
    pub async fn org_repos(&self) -> Result<Vec<Repo>> {
        let mut all = Vec::new();
        for page in 1..=10 {
            let url = format!("{API}/orgs/{ORG}/repos?type=public&sort=full_name&per_page=100&page={page}");
            let batch: Vec<Repo> = self
                .get_json(&url)
                .await?
                .ok_or_else(|| Error::GitHub(format!("organisation « {ORG} » introuvable")))?;
            let len = batch.len();
            all.extend(batch);
            if len < 100 {
                break;
            }
        }
        Ok(all)
    }

    /// Dernière release **publiée** (`releases/latest` exclut déjà brouillons et pré-releases).
    pub async fn latest_release(&self, repo: &str) -> Result<Option<Release>> {
        let url = format!("{API}/repos/{ORG}/{repo}/releases/latest");
        let release: Option<Release> = self.get_json(&url).await?;
        Ok(release.filter(|r| !r.draft && !r.prerelease))
    }
}

fn header_str<'a>(resp: &'a Response, name: &str) -> Option<&'a str> {
    resp.headers().get(name).and_then(|v| v.to_str().ok())
}

fn is_rate_limited(resp: &Response) -> bool {
    match resp.status() {
        StatusCode::TOO_MANY_REQUESTS => true,
        StatusCode::FORBIDDEN => {
            header_str(resp, "x-ratelimit-remaining") == Some("0")
                || resp.headers().contains_key(header::RETRY_AFTER)
        }
        _ => false,
    }
}

fn reset_hint(resp: &Response) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let wait_secs = header_str(resp, "x-ratelimit-reset")
        .and_then(|v| v.parse::<u64>().ok())
        .map(|reset| reset.saturating_sub(now))
        .or_else(|| header_str(resp, "retry-after").and_then(|v| v.parse().ok()));
    match wait_secs {
        Some(s) => format!("dans environ {} min", s.div_ceil(60).max(1)),
        None => "dans quelques minutes".to_owned(),
    }
}

/// Nom de dépôt sûr à injecter dans une URL d'API.
pub fn validate_repo_name(repo: &str) -> Result<()> {
    let ok = !repo.is_empty()
        && repo.len() <= 100
        && repo != "."
        && repo != ".."
        && repo.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(())
    } else {
        Err(Error::Invalid(format!("nom de plugin « {repo} »")))
    }
}

/// `v1.2.0` → `1.2.0`.
pub fn normalize_version(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).to_owned()
}

/// Vrai si `latest` est plus récent que `installed` (semver, sinon simple différence).
pub fn is_newer(latest: &str, installed: &str) -> bool {
    let (a, b) = (normalize_version(latest), normalize_version(installed));
    match (semver::Version::parse(&a), semver::Version::parse(&b)) {
        (Ok(a), Ok(b)) => a > b,
        _ => a != b,
    }
}

/// `koe` → `Koe`, `nami-delay` → `Nami Delay`.
pub fn display_name(repo: &str) -> String {
    repo.split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().chain(c).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
}

/// Système sur lequel tourne le launcher (macOS ou, par défaut, Windows).
pub const CURRENT_OS: Os = if cfg!(target_os = "macos") { Os::MacOs } else { Os::Windows };

/// Choisit l'asset VST3 le plus pertinent d'une release pour le système courant.
pub fn select_asset(assets: &[Asset]) -> Option<&Asset> {
    select_asset_for(assets, CURRENT_OS, cfg!(target_arch = "aarch64"))
}

fn select_asset_for(assets: &[Asset], os: Os, arm: bool) -> Option<&Asset> {
    assets
        .iter()
        .filter_map(|a| asset_score(&a.name, os, arm).map(|s| (s, a)))
        .rev() // à score égal, garder le premier de la liste
        .max_by_key(|(s, _)| *s)
        .map(|(_, a)| a)
}

fn asset_score(name: &str, os: Os, arm: bool) -> Option<i32> {
    let lower = name.to_ascii_lowercase();
    let is_zip = lower.ends_with(".zip");
    let is_vst3_file = lower.ends_with(".vst3");
    if !is_zip && !is_vst3_file {
        return None;
    }
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let has = |t: &str| tokens.contains(&t);
    let has_any = |ts: &[&str]| ts.iter().any(|t| has(t));

    const WIN: &[&str] = &["win", "windows", "win64", "win10", "win11", "msvc"];
    const MAC: &[&str] = &["mac", "macos", "osx", "darwin", "apple"];
    const LINUX: &[&str] = &["linux", "ubuntu", "debian"];
    let (own, foreign) = match os {
        Os::Windows => (WIN, [MAC, LINUX].concat()),
        Os::MacOs => (MAC, [WIN, LINUX].concat()),
    };
    if has_any(&foreign) {
        return None;
    }
    let vst3 = is_vst3_file || has("vst3");
    if !vst3 && has_any(&["clap", "aax", "au", "auv3", "lv2", "standalone", "app", "src", "source"]) {
        return None;
    }

    let mut score = 0;
    if has_any(own) {
        score += 10;
    }
    let x64 = has_any(&["x64", "win64", "amd64", "intel"]) || lower.contains("x86_64") || lower.contains("x86-64");
    let arm_asset = has_any(&["arm64", "aarch64"]);
    match os {
        Os::Windows => {
            if x64 {
                score += 3;
            }
            if (arm_asset || has_any(&["win32", "x86"])) && !lower.contains("x86_64") && !lower.contains("x86-64") {
                score -= 8;
            }
        }
        Os::MacOs => {
            if has("universal") {
                score += 3;
            } else if x64 && arm_asset {
                // les deux architectures citées : probablement universel
            } else if (arm && arm_asset) || (!arm && x64) {
                score += 3;
            } else if arm_asset || x64 {
                score -= 8;
            }
        }
    }
    if vst3 {
        score += 4;
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets(names: &[&str]) -> Vec<Asset> {
        names
            .iter()
            .map(|n| Asset { name: (*n).into(), size: 1, download_url: String::new() })
            .collect()
    }

    #[test]
    fn picks_windows_zip() {
        let a = assets(&["Koe-1.0.0-macOS.zip", "Koe-1.0.0-Windows-x64-VST3.zip", "Koe-1.0.0-Linux.zip"]);
        assert_eq!(select_asset_for(&a, Os::Windows, false).unwrap().name, "Koe-1.0.0-Windows-x64-VST3.zip");
    }

    #[test]
    fn picks_macos_zip_matching_arch() {
        let a = assets(&["Koe-Windows-x64-VST3.zip", "Koe-macOS-x64-VST3.zip", "Koe-macOS-arm64-VST3.zip", "Koe-Linux.zip"]);
        assert_eq!(select_asset_for(&a, Os::MacOs, true).unwrap().name, "Koe-macOS-arm64-VST3.zip");
        assert_eq!(select_asset_for(&a, Os::MacOs, false).unwrap().name, "Koe-macOS-x64-VST3.zip");
        let u = assets(&["Koe-macOS-arm64.zip", "Koe-macOS-universal.zip"]);
        assert_eq!(select_asset_for(&u, Os::MacOs, false).unwrap().name, "Koe-macOS-universal.zip");
        assert!(select_asset_for(&assets(&["Koe-Windows.zip"]), Os::MacOs, true).is_none());
    }

    #[test]
    fn prefers_vst3_over_clap_and_x64_over_arm() {
        let a = assets(&["nami-win-clap.zip", "nami-win-arm64-vst3.zip", "nami-win-x64-vst3.zip"]);
        assert_eq!(select_asset_for(&a, Os::Windows, false).unwrap().name, "nami-win-x64-vst3.zip");
    }

    #[test]
    fn accepts_plain_vst3_or_generic_zip() {
        assert_eq!(select_asset_for(&assets(&["Koe.vst3"]), Os::Windows, false).unwrap().name, "Koe.vst3");
        assert_eq!(select_asset_for(&assets(&["checksums.txt", "koe-1.2.zip"]), Os::Windows, false).unwrap().name, "koe-1.2.zip");
        assert!(select_asset_for(&assets(&["koe-mac.zip", "notes.pdf"]), Os::Windows, false).is_none());
    }

    #[test]
    fn versions() {
        assert!(is_newer("v1.2.0", "v1.1.9"));
        assert!(!is_newer("v1.0.0", "1.0.0"));
        assert!(!is_newer("v1.0.0", "v1.0.1"));
        assert!(is_newer("2024-06", "2024-05"));
        assert_eq!(display_name("nami-delay"), "Nami Delay");
    }

    #[test]
    fn repo_names() {
        assert!(validate_repo_name("koe").is_ok());
        assert!(validate_repo_name("../x").is_err());
        assert!(validate_repo_name("a/b").is_err());
    }
}
