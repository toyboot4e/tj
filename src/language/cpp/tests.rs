use super::{super::dependencies::Dependencies, *};
use crate::language::Target;

fn compiler(cxx: &str) -> Compiler {
    Compiler {
        cxx: cxx.into(),
        flags: vec![],
    }
}

#[test]
fn ignore_by_compiler() {
    let ignored = |cxx: &str, key: &str| {
        Target {
            attributes: Attributes::from([(key.into(), String::new())]),
            builder: Box::new(compiler(cxx)),
            dependencies: Dependencies::Compiler,
            list_dependencies: None,
        }
        .is_ignored()
    };
    assert!(ignored("/usr/bin/g++-12", "IGNORE_IF_GCC"));
    assert!(!ignored("/usr/bin/g++-12", "IGNORE_IF_CLANG"));
    assert!(ignored("clang++", "IGNORE_IF_CLANG"));
    assert!(!ignored("clang++", "IGNORE_IF_GCC"));
    assert!(ignored("clang++", "IGNORE"));
    assert!(!ignored("c++", "IGNORE_IF_GCC"));
    assert!(!ignored("c++", "IGNORE_IF_CLANG"));
}

#[test]
fn make_rules() {
    let rule = "a.o: a.test.cpp \\\n  lib/b.hpp dir\\ with\\ space/c.hpp \\\n d$$\\#.hpp\n";
    let expected = ["a.test.cpp", "lib/b.hpp", "dir with space/c.hpp", "d$#.hpp"];
    assert_eq!(parse_make_rule(rule).unwrap(), expected.map(PathBuf::from));
    let rule = "a.o: a.test.cpp C:\\lib\\b.hpp \\\r\n C:/c.hpp\r\n";
    let expected = ["a.test.cpp", r"C:\lib\b.hpp", "C:/c.hpp"];
    assert_eq!(parse_make_rule(rule).unwrap(), expected.map(PathBuf::from));
    assert!(parse_make_rule("").is_err());
}
