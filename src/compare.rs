use clap::ValueEnum;

/// How to compare outputs. Every mode treats CRLF as LF except for `ExactMatch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum Mode {
    ExactMatch,
    #[default]
    CrlfInsensitiveExactMatch,
    /// Compare the words of each line
    IgnoreSpaces,
    /// Compare the words of the whole output
    IgnoreSpacesAndNewlines,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Comparator {
    pub mode: Mode,
    /// Absolute or relative tolerance. It makes the exact modes work like [`Mode::IgnoreSpaces`].
    pub error: Option<f64>,
}

/// The first difference between two texts, counted from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mismatch {
    pub line: usize,
    /// The number of characters before it in the line, or 0 if some differences don't matter.
    pub column: usize,
}

impl Comparator {
    /// Tells whether the output is accepted.
    ///
    /// ```
    /// use tj::compare::Comparator;
    ///
    /// let exact = Comparator::default();
    /// assert!(exact.matches(b"1 2\r\n", b"1 2\n"));
    /// assert!(!exact.matches(b"1  2\n", b"1 2\n"));
    ///
    /// let float = Comparator { error: Some(1e-6), ..exact };
    /// assert!(float.matches(b"0.3333333\n", b"0.33333333\n"));
    /// ```
    #[must_use]
    pub fn matches(&self, actual: &[u8], expected: &[u8]) -> bool {
        if self.mode == Mode::ExactMatch && self.error.is_none() {
            return actual == expected;
        }
        let (actual, expected) = (crlf_to_lf(actual), crlf_to_lf(expected));
        match self.mode {
            Mode::CrlfInsensitiveExactMatch if self.error.is_none() => actual == expected,
            Mode::IgnoreSpacesAndNewlines => self.words_match(&actual, &expected),
            _ => {
                let (actual, expected) = (lines(&actual), lines(&expected));
                actual.len() == expected.len()
                    && actual
                        .iter()
                        .zip(&expected)
                        .all(|(a, e)| self.words_match(a, e))
            }
        }
    }

    /// Finds where the output starts to differ, or returns `None` if every line matches.
    ///
    /// Lines are compared one by one, even with [`Mode::IgnoreSpacesAndNewlines`].
    #[must_use]
    pub fn mismatch(&self, actual: &str, expected: &str) -> Option<Mismatch> {
        let (mut actual, mut expected) =
            (actual.split_inclusive('\n'), expected.split_inclusive('\n'));
        let mut line = 0;
        loop {
            let (a, e) = match (actual.next(), expected.next()) {
                (None, None) => return None,
                (a, e) => (a.unwrap_or_default(), e.unwrap_or_default()),
            };
            if !self.matches(a.as_bytes(), e.as_bytes()) {
                let column = if self.is_exact() {
                    a.chars().zip(e.chars()).take_while(|(a, e)| a == e).count()
                } else {
                    0
                };
                return Some(Mismatch { line, column });
            }
            line += 1;
        }
    }

    /// Tells whether any difference matters, except for that between CRLF and LF.
    #[must_use]
    pub const fn is_exact(&self) -> bool {
        self.error.is_none()
            && matches!(
                self.mode,
                Mode::ExactMatch | Mode::CrlfInsensitiveExactMatch
            )
    }

    fn words_match(&self, actual: &[u8], expected: &[u8]) -> bool {
        let (mut actual, mut expected) = (words(actual), words(expected));
        loop {
            match (actual.next(), expected.next()) {
                (None, None) => return true,
                (Some(a), Some(e)) if self.word_matches(a, e) => {}
                _ => return false,
            }
        }
    }

    fn word_matches(&self, actual: &[u8], expected: &[u8]) -> bool {
        match (self.error, parse_float(actual), parse_float(expected)) {
            (Some(error), Some(a), Some(e)) => is_close(a, e, error),
            _ => actual == expected,
        }
    }
}

#[expect(clippy::float_cmp, reason = "equal infinities are close")]
fn is_close(a: f64, b: f64, error: f64) -> bool {
    if a == b {
        return true;
    }
    a.is_finite() && b.is_finite() && (a - b).abs() <= error * a.abs().max(b.abs()).max(1.0)
}

fn parse_float(word: &[u8]) -> Option<f64> {
    str::from_utf8(word).ok()?.parse().ok()
}

fn words(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        // `is_ascii_whitespace` leaves out the vertical tab, which `isspace` of C includes.
        .split(|b| b.is_ascii_whitespace() || *b == b'\x0b')
        .filter(|w| !w.is_empty())
}

fn lines(bytes: &[u8]) -> Vec<&[u8]> {
    let end = bytes.iter().rposition(|&b| b != b'\n').map_or(0, |i| i + 1);
    bytes[..end].split(|&b| b == b'\n').collect()
}

pub(crate) fn crlf_to_lf(bytes: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(bytes.len());
    for (i, &b) in bytes.iter().enumerate() {
        if b != b'\r' || bytes.get(i + 1) != Some(&b'\n') {
            result.push(b);
        }
    }
    result
}

#[cfg(test)]
mod tests;
