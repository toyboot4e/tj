//! What is built in about each language.

use std::{fs, path::Path};

use crate::{
    attributes,
    config::{Config, LanguageConfig},
};

/// A language, or a group of extensions whose files may import each other.
pub(super) struct Rule {
    /// Extensions, each with the tables under `languages` in the config file that may have its
    /// settings. Only the first one that exists counts.
    pub(super) extensions: &'static [(&'static str, &'static [&'static str])],
    /// Any of these makes a file a verification file, as does `UNITTEST`.
    pub(super) tests: &'static [Pattern],
    pub(super) backend: Backend,
    /// Default command to compile.
    pub(super) compile: Option<&'static str>,
    /// Default command to execute.
    pub(super) execute: Option<&'static str>,
}

pub(super) enum Pattern {
    NameContains(&'static str),
    NameEndsWith(&'static str),
    /// Comments of the file have the attribute.
    HasAttribute(&'static str),
}

/// Code that builds what command templates cannot express.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Backend {
    Cpp,
    /// Applies unless the language is configured.
    Cargo,
    /// Applies if environments are configured.
    Nim,
    /// Applies unless commands are configured or the name cannot be of a class.
    JavaClass,
    Commands,
}

/// Matches names like `a.test.cpp`.
pub(super) const DOT_TEST: Pattern = Pattern::NameContains(".test.");

const RULES: &[Rule] = &[
    Rule {
        extensions: &[
            ("cpp", &["cpp"]),
            ("hpp", &["hpp"]),
            ("cc", &["cc"]),
            ("h", &["h"]),
        ],
        backend: Backend::Cpp,
        ..CUSTOM
    },
    Rule {
        extensions: &[("go", &["go"])],
        execute: Some("go run {path}"),
        ..CUSTOM
    },
    Rule {
        extensions: &[("hs", &["haskell", "hs"])],
        execute: Some("runghc {path}"),
        ..CUSTOM
    },
    Rule {
        extensions: &[("java", &["java"])],
        tests: &[DOT_TEST, Pattern::NameEndsWith("_test.java")],
        backend: Backend::JavaClass,
        execute: Some("java {path}"),
        ..CUSTOM
    },
    Rule {
        extensions: &[("nim", &["nim"])],
        tests: &[DOT_TEST, Pattern::NameEndsWith("_test.nim")],
        backend: Backend::Nim,
        compile: Some(
            "nim cpp -p:. -o:{tempdir}/a.out --nimcache:{tempdir}/nimcache -d:release --hints:off {path}",
        ),
        execute: Some("{tempdir}/a.out"),
    },
    Rule {
        extensions: &[("py", &["py"])],
        tests: &[Pattern::NameContains(".test.py")],
        // `python3` may be a stub that opens the store on Windows.
        execute: Some(if cfg!(windows) {
            "env PYTHONPATH={basedir} python {path}"
        } else {
            "env PYTHONPATH={basedir} python3 {path}"
        }),
        ..CUSTOM
    },
    Rule {
        // `oj-verify` reads `ruby` only for `.ruby` files.
        extensions: &[("rb", &["rb", "ruby"]), ("ruby", &["ruby"])],
        execute: Some("ruby {path}"),
        ..CUSTOM
    },
    Rule {
        extensions: &[("rs", &["rs"])],
        tests: &[
            DOT_TEST,
            Pattern::HasAttribute("PROBLEM"),
            Pattern::HasAttribute("LOCALCASE"),
        ],
        backend: Backend::Cargo,
        ..CUSTOM
    },
];

/// Languages that only the config file has.
const CUSTOM: Rule = Rule {
    extensions: &[],
    tests: &[DOT_TEST],
    backend: Backend::Commands,
    compile: None,
    execute: None,
};

impl Rule {
    /// Finds the rule for an extension and its settings, or `None` if it is neither built in nor
    /// configured.
    pub(super) fn find<'a>(
        config: &'a Config,
        extension: &str,
    ) -> Option<(&'static Self, Option<&'a LanguageConfig>)> {
        let built_in = RULES.iter().find_map(|rule| {
            let (_, tables) = rule.extensions.iter().find(|(e, _)| *e == extension)?;
            Some((rule, *tables))
        });
        let Some((rule, tables)) = built_in else {
            return Some((&CUSTOM, Some(config.languages.get(extension)?)));
        };
        let settings = tables.iter().find_map(|&name| config.languages.get(name));
        // A configured language has nothing to do with Cargo.
        let rule = if rule.backend == Backend::Cargo && settings.is_some() {
            &CUSTOM
        } else {
            rule
        };
        Some((rule, settings))
    }

    pub(super) fn is_verification_file(&self, path: &Path) -> bool {
        // Test frameworks have their own rules for names, such as `_test.go`.
        self.tests
            .iter()
            .chain([&Pattern::HasAttribute("UNITTEST")])
            .any(|pattern| pattern.matches(path))
    }
}

/// Tells whether files with the extensions may import each other.
pub(super) fn is_same_language(a: &str, b: &str) -> bool {
    let has = |rule: &Rule, extension| rule.extensions.iter().any(|(e, _)| *e == extension);
    a == b || RULES.iter().any(|rule| has(rule, a) && has(rule, b))
}

impl Pattern {
    pub(super) fn matches(&self, path: &Path) -> bool {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match self {
            Self::NameContains(part) => name.contains(part),
            Self::NameEndsWith(end) => name.ends_with(end),
            Self::HasAttribute(key) => fs::read(path).is_ok_and(|source| {
                attributes::from_comments(&String::from_utf8_lossy(&source)).contains_key(*key)
            }),
        }
    }
}
