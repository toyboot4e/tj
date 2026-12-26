//! Prints which outputs `tj` accepts, for `compare.py`.

use std::{char::TryFromCharError, error::Error, io};

use clap::ValueEnum as _;
use tj::compare::{Comparator, Mode};

/// Mode, tolerance, actual output and expected output. Each character of the outputs is a byte.
type Case = (String, Option<f64>, String, String);

fn main() -> Result<(), Box<dyn Error>> {
    let cases: Vec<Case> = serde_json::from_reader(io::stdin().lock())?;
    let accepted = cases
        .into_iter()
        .map(|(mode, error, actual, expected)| {
            let mode = Mode::from_str(&mode, false)?;
            Ok(Comparator { mode, error }.matches(&bytes(&actual)?, &bytes(&expected)?))
        })
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
    println!("{}", serde_json::to_string(&accepted)?);
    Ok(())
}

fn bytes(s: &str) -> Result<Vec<u8>, TryFromCharError> {
    s.chars().map(u8::try_from).collect()
}
