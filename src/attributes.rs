use std::{collections::BTreeMap, sync::LazyLock};

use regex::Regex;

pub type Attributes = BTreeMap<String, String>;

#[expect(clippy::unwrap_used, reason = "the pattern is a constant")]
static SPECIAL_COMMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:verify|verification)-helper:\s*([0-9A-Z_]+)(?:\s(.*))?$").unwrap()
});

/// Collects `verification-helper: KEY value` comments.
///
/// ```
/// let source = "// verification-helper: PROBLEM https://judge.yosupo.jp/problem/aplusb";
/// let attributes = toy_verify::attributes::from_comments(source);
/// assert_eq!(attributes["PROBLEM"], "https://judge.yosupo.jp/problem/aplusb");
/// ```
#[must_use]
pub fn from_comments(source: &str) -> Attributes {
    source
        .lines()
        .filter_map(|line| SPECIAL_COMMENT.captures(line))
        .map(|c| {
            let value = c.get(2).map_or("", |m| m.as_str().trim());
            (c[1].to_owned(), value.to_owned())
        })
        .collect()
}

/// Parses the output of `$CXX -dM -E`.
///
/// ```
/// let attributes = toy_verify::attributes::from_macros("#define ERROR \"1e-6\"\n");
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

fn unquote(s: &str) -> &str {
    ['"', '\'']
        .into_iter()
        .find_map(|q| s.strip_prefix(q)?.strip_suffix(q))
        .unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments() {
        let attributes = from_comments(
            "// verification-helper: PROBLEM https://example.com/a \r\n\
             # verify-helper: ERROR 1e-6\n\
             // verification-helper: IGNORE\n\
             // verification-helper: lowercase ignored\n",
        );
        assert_eq!(attributes.len(), 3);
        assert_eq!(attributes["PROBLEM"], "https://example.com/a");
        assert_eq!(attributes["ERROR"], "1e-6");
        assert_eq!(attributes["IGNORE"], "");
    }

    #[test]
    fn macros() {
        let attributes = from_macros(
            "#define PROBLEM \"https://example.com/a\"\n#define ERROR 1e-6\n#define IGNORE\n#define Q \"\n",
        );
        assert_eq!(attributes["PROBLEM"], "https://example.com/a");
        assert_eq!(attributes["ERROR"], "1e-6");
        assert_eq!(attributes["IGNORE"], "");
        assert_eq!(attributes["Q"], "\"");
    }
}
