use std::fmt;

#[derive(Debug, Clone)]
pub enum Error {
    /// Socket or I/O failure (connect, read, write).
    Io(String),
    /// The core answered with a JSON-RPC error. `kind` is herdr-core's stable
    /// `data.kind` (`not_found`, `unavailable`, `conflict`, ...).
    Rpc { code: i64, message: String, kind: Option<String>, hint: Option<String> },
    /// No reply within the call's timeout.
    Timeout,
    /// The connection is gone.
    Closed,
    /// The core sent something this client does not understand.
    Protocol(String),
}

impl Error {
    pub fn kind(&self) -> Option<&str> {
        match self {
            Error::Rpc { kind, .. } => kind.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn from_rpc(v: &serde_json::Value) -> Error {
        Error::Rpc {
            code: v["code"].as_i64().unwrap_or(0),
            message: v["message"].as_str().unwrap_or("").to_string(),
            kind: v["data"]["kind"].as_str().map(String::from),
            hint: v["data"]["hint"].as_str().map(String::from),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "hc: {e}"),
            Error::Rpc { message, kind, .. } => match kind {
                Some(k) => write!(f, "hc: {message} ({k})"),
                None => write!(f, "hc: {message}"),
            },
            Error::Timeout => write!(f, "hc: no reply in time"),
            Error::Closed => write!(f, "hc: connection closed"),
            Error::Protocol(e) => write!(f, "hc: protocol: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}
