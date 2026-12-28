use proptest::prelude::*;

use super::*;

fn matches(mode: Mode, error: Option<f64>, actual: &str, expected: &str) -> bool {
    Comparator { mode, error }.matches(actual.as_bytes(), expected.as_bytes())
}

#[test]
fn modes() {
    use Mode::{CrlfInsensitiveExactMatch, ExactMatch, IgnoreSpaces, IgnoreSpacesAndNewlines};
    for (actual, expected, accepted) in [
        ("a b\n", "a b\n", [true; 4]),
        ("a b\r\n", "a b\n", [false, true, true, true]),
        ("a b", "a b\n", [false, false, true, true]),
        (" a  b \n", "a b\n", [false, false, true, true]),
        ("a\nb\n", "a b\n", [false, false, false, true]),
        ("a\n\nb\n", "a\nb\n", [false, false, false, true]),
        ("a\rb\n", "a\nb\n", [false, false, false, true]),
        ("a\x0bb\n", "a b\n", [false, false, true, true]),
        ("ab\n", "a b\n", [false; 4]),
        ("a\n", "a b\n", [false; 4]),
        ("1.0\n", "1\n", [false; 4]),
    ] {
        let modes = [
            ExactMatch,
            CrlfInsensitiveExactMatch,
            IgnoreSpaces,
            IgnoreSpacesAndNewlines,
        ];
        assert_eq!(
            modes.map(|mode| matches(mode, None, actual, expected)),
            accepted,
            "{actual:?} {expected:?}"
        );
    }
}

#[test]
fn floats() {
    let close = |a, b| matches(Mode::default(), Some(1e-3), a, b);
    assert!(close("0.0005", "0"));
    assert!(!close("0.002", "0"));
    assert!(close("1000.5", "1000"));
    assert!(!close("1002", "1000"));
    assert!(close("inf", "inf"));
    assert!(!close("inf", "1"));
    assert!(!close("inf", "-inf"));
    assert!(!close("nan", "1"));
    assert!(close("Yes 1.0", "Yes 1"));
    assert!(!close("Yes 1.0", "No 1"));
    assert!(!close("1\n2", "1 2"));
    assert!(matches(Mode::ExactMatch, Some(1e-3), "1.0", "1\n"));
}

proptest! {
    #[test]
    fn every_mode_accepts_itself(s in "[ab \r\n]{0,20}") {
        for &mode in Mode::value_variants() {
            prop_assert!(matches(mode, None, &s, &s));
        }
    }

    #[test]
    fn modes_get_more_lenient(a in "[ab \r\n]{0,8}", b in "[ab \r\n]{0,8}") {
        let accepted: Vec<_> = Mode::value_variants()
            .iter()
            .map(|&mode| matches(mode, None, &a, &b))
            .collect();
        prop_assert!(accepted.is_sorted(), "{accepted:?}");
    }

    #[test]
    fn tolerance_is_symmetric(a in -1e6..1e6_f64, b in -1e6..1e6_f64, error in 0.0..1.0) {
        let (a, b) = (a.to_string(), b.to_string());
        let close = |a, b| matches(Mode::default(), Some(error), a, b);
        prop_assert_eq!(close(&a, &b), close(&b, &a));
    }
}

#[test]
fn mismatches() {
    let exact = Comparator::default();
    let find = |comparator: Comparator, actual, expected| {
        let found = comparator.mismatch(actual, expected);
        found.map(|m| (m.line, m.column))
    };
    assert_eq!(find(exact, "1\r\n2\n", "1\n2\n"), None);
    assert_eq!(find(exact, "1\nあb\n", "1\nあc\n"), Some((1, 1)));
    assert_eq!(find(exact, "1\n", "1\n2\n"), Some((1, 0)));
    assert_eq!(find(exact, "1\n2\n", "1\n"), Some((1, 0)));
    assert_eq!(find(exact, "1", "1\n"), Some((0, 1)));
    let float = Comparator {
        error: Some(0.1),
        ..exact
    };
    assert_eq!(find(float, "1.01\n25\n", "1\n22\n"), Some((1, 0)));
}
