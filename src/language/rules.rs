//! What is built in about each language.

use std::{fs, path::Path};

use super::dependencies::Dependencies;
use crate::{
    attributes,
    config::{Config, LanguageConfig},
};

/// A language, or a group of extensions whose files may import each other.
pub(super) struct Rule {
    name: &'static str,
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
    pub(super) dependencies: Dependencies,
    /// What users should know in addition to what [`descriptions`] derives from the other fields.
    notes: &'static [&'static str],
}

/// How `tj verify` handles a language by default, for users.
pub struct Description {
    pub name: &'static str,
    /// Extensions and names in the config file.
    pub aliases: Vec<&'static str>,
    /// Labels, each with its lines.
    pub fields: Vec<(&'static str, Vec<String>)>,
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
        name: "C++",
        extensions: &[
            ("cpp", &["cpp"]),
            ("hpp", &["hpp"]),
            ("cc", &["cc"]),
            ("h", &["h"]),
        ],
        backend: Backend::Cpp,
        dependencies: Dependencies::Compiler,
        ..CUSTOM
    },
    Rule {
        name: "Go",
        extensions: &[("go", &["go"])],
        execute: Some("go run {path}"),
        ..CUSTOM
    },
    Rule {
        name: "Haskell",
        extensions: &[("hs", &["haskell", "hs"])],
        execute: Some("runghc {path}"),
        notes: &[
            "Cabal configures the project again whenever `$PATH` changes, and `tj` from Nix adds \
             its own `git` to `$PATH`. So `cabal run` or `cabal list-bin` inside `tj` slows down \
             both itself and the next `cabal build` outside",
            "In `tj test`, run the program itself: \
             `cabal build a && tj test -c \"$(cabal list-bin a)\"`",
            "In `execute`, give Cabal another directory: `cabal run -v0 --builddir=dist-tj a`",
            "Stack is not affected",
        ],
        ..CUSTOM
    },
    Rule {
        name: "Java",
        extensions: &[("java", &["java"])],
        tests: &[DOT_TEST, Pattern::NameEndsWith("_test.java")],
        backend: Backend::JavaClass,
        execute: Some("java {path}"),
        notes: &["The package of a class must match its directory, except in `.test.java` files"],
        ..CUSTOM
    },
    Rule {
        name: "Nim",
        extensions: &[("nim", &["nim"])],
        tests: &[DOT_TEST, Pattern::NameEndsWith("_test.nim")],
        backend: Backend::Nim,
        compile: Some(
            "nim cpp -p:. -o:{tempdir}/a.out --nimcache:{tempdir}/nimcache -d:release --hints:off {path}",
        ),
        execute: Some("{tempdir}/a.out"),
        ..CUSTOM
    },
    Rule {
        name: "Python",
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
        name: "Ruby",
        // `oj-verify` reads `ruby` only for `.ruby` files.
        extensions: &[("rb", &["rb", "ruby"]), ("ruby", &["ruby"])],
        execute: Some("ruby {path}"),
        ..CUSTOM
    },
    Rule {
        name: "Rust",
        extensions: &[("rs", &["rs"])],
        tests: &[
            DOT_TEST,
            Pattern::HasAttribute("PROBLEM"),
            Pattern::HasAttribute("LOCALCASE"),
        ],
        backend: Backend::Cargo,
        dependencies: Dependencies::Cargo,
        notes: &[
            "Files must be binaries or examples of a Cargo package",
            "Commands in `[languages.rs]` replace Cargo, and then the files are handled like those \
             of other languages",
            "Build scripts with `rerun-if-env-changed=PATH` run again whenever `$PATH` changes, \
             and `tj` from Nix adds its own `git` to it. Other packages are not affected",
        ],
        ..CUSTOM
    },
];

/// Languages that only the config file has.
const CUSTOM: Rule = Rule {
    name: "Others",
    extensions: &[],
    tests: &[DOT_TEST],
    backend: Backend::Commands,
    compile: None,
    execute: None,
    dependencies: Dependencies::SameLanguage,
    notes: &[],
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

/// Describes every language, with those that only the config file has as the last one.
#[must_use]
pub fn descriptions() -> Vec<Description> {
    RULES.iter().chain([&CUSTOM]).map(Rule::describe).collect()
}

impl Description {
    /// Tells whether users may call the language this, in any case.
    #[must_use]
    pub fn has_name(&self, name: &str) -> bool {
        self.aliases
            .iter()
            .chain([&self.name])
            .any(|alias| alias.eq_ignore_ascii_case(name))
    }
}

impl Rule {
    fn describe(&self) -> Description {
        let owned = |lines: &[&str]| lines.iter().map(|&line| line.to_owned()).collect();
        let mut tables: Vec<_> = self.extensions.iter().flat_map(|(_, t)| *t).collect();
        tables.sort();
        tables.dedup();
        let extensions: Vec<_> = self.extensions.iter().map(|(e, _)| *e).collect();

        let mut fields = vec![];
        if !extensions.is_empty() {
            let names: Vec<_> = extensions.iter().map(|e| format!("`.{e}`")).collect();
            fields.push(("Extensions", vec![names.join(", ")]));
        }
        let tests = self
            .tests
            .iter()
            .chain([&Pattern::HasAttribute("UNITTEST")]);
        let tests: Vec<_> = tests.map(Pattern::describe).collect();
        fields.push(("Verification files", vec![tests.join(", ")]));
        fields.push(("Commands", self.describe_commands()));
        let settings = match self.backend {
            Backend::Cpp => vec!["`[[languages.cpp.environments]]`".to_owned()],
            _ if tables.is_empty() => vec!["`[languages.<extension>]`".to_owned()],
            Backend::Nim => vec![
                "`[[languages.nim.environments]]`".to_owned(),
                "`[languages.nim]`".to_owned(),
            ],
            Backend::Cargo | Backend::JavaClass | Backend::Commands => tables
                .iter()
                .map(|t| format!("`[languages.{t}]`"))
                .collect(),
        };
        fields.push(("Settings", settings));
        fields.push((
            "Verified again after changes in",
            owned(self.dependencies.describe()),
        ));
        if !self.notes.is_empty() {
            fields.push(("Notes", owned(self.notes)));
        }

        let mut aliases = extensions;
        aliases.extend(tables);
        aliases.sort_unstable();
        aliases.dedup();
        Description {
            name: self.name,
            aliases,
            fields,
        }
    }

    fn describe_commands(&self) -> Vec<String> {
        let templates = || {
            let commands = [self.compile, self.execute].into_iter().flatten();
            commands.map(|command| format!("`{command}`"))
        };
        match self.backend {
            Backend::Cpp => vec!["every one of `g++` and `clang++` in `$PATH`".to_owned()],
            Backend::Cargo => vec!["`cargo build --release`".to_owned()],
            Backend::JavaClass => templates()
                .map(|command| format!("{command} for `.test.java` files"))
                .chain(["`javac` and `java` for others".to_owned()])
                .collect(),
            Backend::Commands if self.execute.is_none() => {
                vec!["`compile`, which is optional, and `execute` in the settings".to_owned()]
            }
            Backend::Nim | Backend::Commands => templates().collect(),
        }
    }
}

impl Pattern {
    fn describe(&self) -> String {
        match self {
            Self::NameContains(part) => format!("`*{part}*`"),
            Self::NameEndsWith(end) => format!("`*{end}`"),
            Self::HasAttribute(key) => format!("files with `{key}`"),
        }
    }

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
