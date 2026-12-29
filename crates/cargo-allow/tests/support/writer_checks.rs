//! Fallible checks for CLI file and receipt tests. Include the call site so
//! a failure in a table of paths identifies the exact observation.
use std::fmt::{Debug, Display};
use std::io;
use std::panic::Location;

#[track_caller]
pub fn require(condition: bool, detail: impl Display) -> io::Result<()> {
    if condition {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "{}: {detail}",
        Location::caller()
    )))
}

#[track_caller]
pub fn equal<L, R>(actual: &L, expected: &R, detail: impl Display) -> io::Result<()>
where
    L: PartialEq<R> + Debug + ?Sized,
    R: Debug + ?Sized,
{
    if actual == expected {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "{}: {detail}: expected {expected:?}, got {actual:?}",
        Location::caller()
    )))
}
