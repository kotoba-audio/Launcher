use serde::ser::{SerializeStruct, Serializer};
use serde::Serialize;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Network error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("File error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Invalid JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Invalid ZIP archive: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("GitHub API: {0}")]
    GitHub(String),

    #[error("GitHub rate limit reached (60 requests/hour without authentication). Try again {0}.")]
    RateLimited(String),

    #[error("No release published for “{0}”.")]
    NoRelease(String),

    #[error("Release {0} has no VST3 binary for this system (.zip or .vst3).")]
    NoAsset(String),

    #[error("The downloaded archive contains no .vst3 bundle.")]
    NoVst3InArchive,

    #[error("Access denied to “{0}”. Choose a VST3 folder you can write to.")]
    PermissionDenied(String),

    #[error("Administrator permission was declined: nothing was changed.")]
    ElevationCancelled,

    #[error("The administrator operation failed: {0}. Make sure no DAW is using the plugin.")]
    ElevatedFailed(String),

    #[error("“{0}” is not installed.")]
    NotInstalled(String),

    #[error("An operation is already running for “{0}”.")]
    Busy(String),

    #[error("Invalid setting: {0}")]
    Invalid(String),

    #[error("{0}")]
    Other(String),
}

impl Error {
    /// Identifiant stable exploité par le frontend pour adapter l'affichage.
    pub fn kind(&self) -> &'static str {
        match self {
            Error::Http(_) => "network",
            Error::Io(e) if e.kind() == std::io::ErrorKind::PermissionDenied => "permission",
            Error::Io(_) => "io",
            Error::Json(_) => "json",
            Error::Zip(_) | Error::NoVst3InArchive => "archive",
            Error::GitHub(_) => "github",
            Error::RateLimited(_) => "rateLimited",
            Error::NoRelease(_) | Error::NoAsset(_) => "unavailable",
            Error::PermissionDenied(_) => "permission",
            Error::ElevationCancelled => "elevationCancelled",
            Error::ElevatedFailed(_) => "elevatedFailed",
            Error::NotInstalled(_) => "notInstalled",
            Error::Busy(_) => "busy",
            Error::Invalid(_) => "invalid",
            Error::Other(_) => "other",
        }
    }
}

/// Sérialisé en `{ kind, message }` pour `invoke()` côté TypeScript.
impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut s = serializer.serialize_struct("Error", 2)?;
        s.serialize_field("kind", self.kind())?;
        s.serialize_field("message", &self.to_string())?;
        s.end()
    }
}

impl From<tauri::Error> for Error {
    fn from(e: tauri::Error) -> Self {
        Error::Other(e.to_string())
    }
}

impl From<tokio::task::JoinError> for Error {
    fn from(e: tokio::task::JoinError) -> Self {
        Error::Other(format!("task interrupted: {e}"))
    }
}
