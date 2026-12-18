use std::fmt;

#[derive(Debug)]
pub enum Ft2Error {
    Io(std::io::Error),
    Format(String),
    Unsupported(String),
}

impl fmt::Display for Ft2Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ft2Error::Io(e) => write!(f, "I/O error: {e}"),
            Ft2Error::Format(s) => write!(f, "Format error: {s}"),
            Ft2Error::Unsupported(s) => write!(f, "Unsupported: {s}"),
        }
    }
}

impl std::error::Error for Ft2Error {}

impl From<std::io::Error> for Ft2Error {
    fn from(e: std::io::Error) -> Self {
        Ft2Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Ft2Error>;

pub fn format_err<T>(msg: impl Into<String>) -> Result<T> {
    Err(Ft2Error::Format(msg.into()))
}
