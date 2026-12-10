//! What a scenario's checks say when they fail ([`Failure`]), and the
//! checks themselves: [`is_refusal`] and the macros [`ensure!`],
//! [`same!`] and [`want!`] (each returns the scenario's failure, naming
//! what came instead).

use std::fmt;

use kizuna_client_core::backend::{ApiError, ErrorCode};

/// Why a scenario failed, in words for whoever reads the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure(pub String);

impl Failure {
    #[must_use]
    pub fn new(why: impl Into<String>) -> Self {
        Self(why.into())
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for Failure {
    fn from(why: String) -> Self {
        Self(why)
    }
}

/// `e` is a refusal with `code` in exactly the words `message` (its error
/// id, which only the server's logs know, aside).
///
/// # Errors
/// It isn't.
pub fn is_refusal(e: &ApiError, code: ErrorCode, message: &str) -> Result<(), Failure> {
    if e.code == code && e.message == message {
        Ok(())
    } else {
        Err(Failure::new(format!(
            "refused with {:?} {:?}, expected {code:?} {message:?}",
            e.code, e.message
        )))
    }
}

/// Fails the scenario with `why` (format arguments) unless `cond` holds.
#[macro_export]
macro_rules! ensure {
    ($cond:expr, $($why:tt)+) => {
        if !$cond {
            return Err($crate::Failure::new(format!($($why)+)));
        }
    };
}

/// Fails the scenario unless `got == want`, saying both and why (format
/// arguments).
#[macro_export]
macro_rules! same {
    ($got:expr, $want:expr, $($why:tt)+) => {{
        let (got, want) = (&$got, &$want);
        if got != want {
            return Err($crate::Failure::new(format!(
                "{}: got {:?}, expected {:?}",
                format!($($why)+),
                got,
                want
            )));
        }
    }};
}

/// The value `pattern` binds in `value`, or a failure saying what came
/// instead.
#[macro_export]
macro_rules! want {
    ($value:expr, $pattern:pat => $out:expr) => {
        match $value {
            $pattern => $out,
            #[allow(unreachable_patterns)]
            other => {
                return Err($crate::Failure::new(format!(
                    "expected {}, got {:?}",
                    stringify!($pattern),
                    other
                )));
            }
        }
    };
}
