use serde::Serialize;
use thiserror::Error;

/// Zentrale Fehler-Repräsentation für das Bitcrimp-Backend.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("Datenbankfehler: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("E/A-Fehler: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialisierungsfehler: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Ungültige Konfiguration: {0}")]
    InvalidConfig(String),

    #[error("Nicht gefunden: {0}")]
    NotFound(String),

    #[error("Vorgang abgebrochen")]
    Cancelled,

    #[error("Größenschutz ausgelöst: tatsächliche Ersparnis {actual_savings_pct:.2}% liegt unter dem Minimum von {min_savings_pct:.2}%")]
    InsufficientSavings {
        actual_savings_pct: f64,
        min_savings_pct: f64,
        output_size_bytes: u64,
    },

    /// Die Videodatei selbst ist kaputt oder unlesbar (z. B. abgebrochener Download).
    /// Kein Programmfehler, darum getrennt von `Internal`.
    #[error("Defekte Videodatei: {0}")]
    CorruptMedia(String),

    /// Bitcrimp hat das Ersetzen bewusst verweigert, damit keine Datei verloren geht
    /// (fremde Datei mit dem Zielnamen, Quelle inzwischen geändert, Ergebnis unvollständig).
    #[error("Original geschützt: {0}")]
    SourceProtected(String),

    #[error("Interner Fehler: {0}")]
    Internal(String),
}

impl AppError {
    fn code(&self) -> &'static str {
        match self {
            Self::Database(_) => "database_error",
            Self::Io(_) => "io_error",
            Self::Serialization(_) => "serialization_error",
            Self::InvalidConfig(_) => "invalid_config",
            Self::NotFound(_) => "not_found",
            Self::Cancelled => "cancelled",
            Self::InsufficientSavings { .. } => "insufficient_savings",
            Self::CorruptMedia(_) => "corrupt_media",
            Self::SourceProtected(_) => "source_protected",
            Self::Internal(_) => "internal_error",
        }
    }
}

#[derive(Serialize)]
struct SerializedError<'a> {
    code: &'a str,
    message: String,
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        SerializedError {
            code: self.code(),
            message: self.to_string(),
        }
        .serialize(serializer)
    }
}
