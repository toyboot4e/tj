use std::{collections::BTreeMap, sync::LazyLock};

use regex::Regex;

pub type Attributes = BTreeMap<String, String>;

#[expect(clippy::unwrap_used, reason = "the pattern is a constant")]
static COMMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(verification-helper|verify-helper|competitive-verifier):\s*(?<key>[A-Z0-9_]+)(\s+(?<value>.*))?$",
    )
    .unwrap()
});

/// Collects `verification-helper: KEY value` comments. `verify-helper:` and
/// `competitive-verifier:` work as well.
///
/// ```
/// let source = "// verification-helper: PROBLEM https://judge.yosupo.jp/problem/aplusb";
/// let attributes = tj::attributes::from_comments(source);
/// assert_eq!(attributes["PROBLEM"], "https://judge.yosupo.jp/problem/aplusb");
/// ```
#[must_use]
pub fn from_comments(source: &str) -> Attributes {
    source
        .lines()
        .filter_map(|line| COMMENT.captures(line.trim_end()))
        .map(|captures| {
            let get = |name| captures.name(name).map_or("", |m| m.as_str()).to_owned();
            (get("key"), get("value"))
        })
        .collect()
}

/// Parses the output of `$CXX -dM -E`.
///
/// ```
/// let attributes = tj::attributes::from_macros("#define ERROR \"1e-6\"\n");
/// assert_eq!(attributes["ERROR"], "1e-6");
/// ```
#[must_use]
pub fn from_macros(preprocessed: &str) -> Attributes {
    preprocessed
        .lines()
        .filter_map(|line| line.strip_prefix("#define "))
        .map(|line| {
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            (key.to_owned(), unquote(value.trim()).to_owned())
        })
        .collect()
}

/// Tells whether another tool runs the tests of the file, so that there is no program to run.
#[must_use]
pub fn has_only_unit_tests(attributes: &Attributes) -> bool {
    let has = |key| attributes.contains_key(key);
    has("UNITTEST") && !["PROBLEM", "LOCALCASE", "STANDALONE"].into_iter().any(has)
}

fn unquote(s: &str) -> &str {
    ['"', '\'']
        .into_iter()
        .find_map(|q| s.strip_prefix(q)?.strip_suffix(q))
        .unwrap_or(s)
}

#[cfg(test)]
mod tests;
