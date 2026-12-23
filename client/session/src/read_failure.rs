//! Why a file's bytes didn't come: what a [`crate::FileReader`] read ends with when it fails.

/// Why a file's bytes didn't come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadFailure {
    /// The person may not read it now.
    Refused,
    /// Its link was turned away (out of date): ask for a new one.
    TurnedAway,
    /// No link came in time, the server wasn't reached, or it was bigger
    /// than asked.
    Unreachable,
}

impl std::fmt::Display for ReadFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Refused => "the file isn't the person's to read",
            Self::TurnedAway => "its download link was turned away",
            Self::Unreachable => "the file couldn't be read",
        })
    }
}
