//! Shows errors to users.

use std::{error::Error, fmt};

/// Displays an error with its causes, separated by colons.
///
/// ```
/// use tj::{error::Chain, files::Error};
///
/// let error = Error::Temporary(std::io::Error::other("no space"));
/// assert_eq!(Chain(&error).to_string(), "failed to create a temporary file: no space");
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Chain<'a>(pub &'a (dyn Error + 'static));

impl fmt::Display for Chain<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)?;
        let mut source = self.0.source();
        while let Some(error) = source {
            write!(f, ": {error}")?;
            source = error.source();
        }
        Ok(())
    }
}
