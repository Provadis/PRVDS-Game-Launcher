use std::collections::BTreeMap;
use std::fmt;
use std::io::ErrorKind;
use std::path::PathBuf;

use serde::Serialize;

/// Something to tell the user. The interface translates it: like everywhere
/// there, the German text is the key, with `{name}` for what is filled in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Message {
    pub text: &'static str,
    pub params: BTreeMap<&'static str, String>,
    /// What the system or a library said, for the log.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// A [`Message`]: `msg!("Kein Zugriff auf {path}", path = file.display())`.
/// The interface's tests look for these to check that all are translated.
#[macro_export]
macro_rules! msg {
    ($text:literal $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::error::Message {
            text: $text,
            params: ::std::collections::BTreeMap::from([
                $((stringify!($name), $value.to_string())),*
            ]),
            detail: None,
        }
    };
}

impl Message {
    #[must_use]
    pub fn detail(self, detail: impl ToString) -> Self {
        Self {
            detail: Some(detail.to_string()),
            ..self
        }
    }
}

/// For the log: in German, with everything there is to know.
impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut rest = self.text;
        while let Some((before, after)) = rest.split_once('{') {
            let Some((name, after)) = after.split_once('}') else {
                break;
            };
            f.write_str(before)?;
            match self.params.get(name) {
                Some(value) => f.write_str(value)?,
                None => write!(f, "{{{name}}}")?,
            }
            rest = after;
        }
        f.write_str(rest)?;
        match &self.detail {
            Some(detail) => write!(f, " ({detail})"),
            None => Ok(()),
        }
    }
}

#[derive(Debug)]
pub enum Error {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Db(rusqlite::Error),
    Json(serde_json::Error),
    Http(reqwest::Error),
    /// Something asked for does not exist (any more).
    NotFound(Message),
    /// Anything else, with its reason.
    Reason(Message),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn message(&self) -> Message {
        match self {
            Self::Io { path, source } => {
                let path = path.display();
                let message = match source.kind() {
                    ErrorKind::NotFound => msg!("Nicht gefunden: {path}", path = path),
                    ErrorKind::PermissionDenied => msg!("Kein Zugriff auf {path}", path = path),
                    ErrorKind::StorageFull => {
                        msg!("Kein Platz mehr auf dem Datenträger: {path}", path = path)
                    }
                    // Sharing and lock violation.
                    _ if cfg!(windows) && matches!(source.raw_os_error(), Some(32 | 33)) => {
                        msg!("Ein anderes Programm benutzt gerade {path}", path = path)
                    }
                    _ => msg!(
                        "Fehler beim Zugriff auf {path}: {error}",
                        path = path,
                        error = source
                    ),
                };
                message.detail(source)
            }
            Self::Db(e) => msg!("Datenbankfehler: {error}", error = e),
            Self::Json(e) => msg!("Unlesbare Daten: {error}", error = e),
            Self::Http(e) => {
                let host = e.url().and_then(|u| u.host_str()).unwrap_or("?");
                let message = match e.status() {
                    Some(status) => msg!(
                        "{host} meldet Fehler {status}",
                        host = host,
                        status = status.as_u16()
                    ),
                    None if e.is_connect() || e.is_timeout() => {
                        msg!("{host} ist nicht erreichbar", host = host)
                    }
                    None => msg!("Netzwerkfehler bei {host}", host = host),
                };
                message.detail(e)
            }
            Self::NotFound(m) | Self::Reason(m) => m.clone(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.message().fmt(f)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Db(e) => Some(e),
            Self::Json(e) => Some(e),
            Self::Http(e) => Some(e),
            Self::NotFound(_) | Self::Reason(_) => None,
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Db(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Self::Http(e)
    }
}

impl From<Message> for Error {
    fn from(message: Message) -> Self {
        Self::Reason(message)
    }
}

impl From<Error> for Message {
    fn from(e: Error) -> Self {
        e.message()
    }
}

pub trait IoContext<T> {
    fn ctx(self, path: impl Into<PathBuf>) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn ctx(self, path: impl Into<PathBuf>) -> Result<T> {
        self.map_err(|source| Error::Io {
            path: path.into(),
            source,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_goes_to_the_interface_as_text_and_values() {
        let message = msg!("Kein Zugriff auf {path}", path = "C:\\x").detail("os error 5");
        assert_eq!(message.to_string(), "Kein Zugriff auf C:\\x (os error 5)");
        assert_eq!(
            serde_json::to_value(&message).unwrap(),
            serde_json::json!({
                "text": "Kein Zugriff auf {path}",
                "params": { "path": "C:\\x" },
                "detail": "os error 5",
            })
        );
    }

    #[test]
    fn values_are_not_filled_in_again() {
        let message = msg!("{a} und {b}", a = "{b}", b = 1);
        assert_eq!(message.to_string(), "{b} und 1");
    }

    #[test]
    fn the_usual_file_errors_say_what_is_wrong() {
        let text = |kind: ErrorKind| {
            let failed: std::io::Result<()> = Err(kind.into());
            failed.ctx("x").unwrap_err().message().text
        };
        assert_eq!(text(ErrorKind::NotFound), "Nicht gefunden: {path}");
        assert_eq!(text(ErrorKind::PermissionDenied), "Kein Zugriff auf {path}");
        assert!(text(ErrorKind::Other).ends_with("{error}"));
    }
}
