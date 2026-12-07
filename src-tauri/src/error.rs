use serde::ser::{SerializeStruct, Serializer};
use serde::Serialize;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Erreur réseau : {0}")]
    Http(#[from] reqwest::Error),

    #[error("Erreur de fichier : {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON invalide : {0}")]
    Json(#[from] serde_json::Error),

    #[error("Archive ZIP invalide : {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("API GitHub : {0}")]
    GitHub(String),

    #[error("Limite de requêtes GitHub atteinte (60/h sans authentification). Réessayez {0}.")]
    RateLimited(String),

    #[error("Aucune release publiée pour « {0} ».")]
    NoRelease(String),

    #[error("La release {0} ne contient aucun binaire VST3 Windows (.zip ou .vst3).")]
    NoWindowsAsset(String),

    #[error("L'archive téléchargée ne contient aucun bundle .vst3.")]
    NoVst3InArchive,

    #[error("Accès refusé à « {0} ». Lancez le launcher en administrateur ou choisissez un dossier VST3 accessible en écriture.")]
    PermissionDenied(String),

    #[error("Élévation administrateur annulée : aucune modification n'a été faite.")]
    ElevationCancelled,

    #[error("L'opération administrateur a échoué : {0}. Vérifiez qu'aucun DAW n'utilise le plugin.")]
    ElevatedFailed(String),

    #[error("« {0} » n'est pas installé.")]
    NotInstalled(String),

    #[error("Une opération est déjà en cours pour « {0} ».")]
    Busy(String),

    #[error("Paramètre invalide : {0}")]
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
            Error::NoRelease(_) | Error::NoWindowsAsset(_) => "unavailable",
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
        Error::Other(format!("tâche interrompue : {e}"))
    }
}
