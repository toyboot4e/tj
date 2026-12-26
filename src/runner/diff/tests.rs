use console::strip_ansi_codes;

use super::*;

fn render(expected: &str, output: &str) -> String {
    let text = Diff::new(expected, output).render(10);
    strip_ansi_codes(&text).into_owned()
}

/// Returns what is highlighted in each line.
fn highlights(expected: &str, output: &str) -> Vec<String> {
    let rows = Diff::new(expected, output).rows;
    let lines = rows.into_iter().filter_map(|row| match row {
        Row::Line { parts, .. } => Some(parts),
        Row::Omitted(_) => None,
    });
    let changed = lines.map(|parts| {
        let parts = parts.into_iter().filter(|(is_changed, _)| *is_changed);
        let texts: Vec<_> = parts.map(|(_, text)| text).collect();
        texts.join("|")
    });
    changed.collect()
}

#[test]
fn shows_signs() {
    assert_eq!(
        render("4000000000\n", "-294967296\n"),
        "- 4000000000\n+ -294967296\n"
    );
    assert_eq!(render("a\n\nb\n", "a\nb\n"), "  a\n- \n  b\n");
    assert_eq!(render("a\n", "a\n"), "");
}

#[test]
fn counts_omitted_lines() {
    let lines: Vec<_> = (1..=20).map(|i| i.to_string()).collect();
    let expected = lines.join("\n") + "\n";
    let output = expected.replace("\n5\n", "\nx\n").replace("\n15\n", "\n");
    assert_eq!(
        render(&expected, &output),
        "... (1 lines)\n  2\n  3\n  4\n- 5\n+ x\n  6\n  7\n  8\n... (3 lines)\n  12\n  13\n  14\n\
         - 15\n  16\n  17\n  18\n... (2 lines)\n"
    );
}

#[test]
fn highlights_words() {
    let check = |expected, output, highlighted: [&str; 2]| {
        assert_eq!(highlights(expected, output), highlighted);
    };
    check("3 40 5\n", "3 -29 5\n", ["40", "-29"]);
    check("0.12 f(bar, 1)\n", "0.13 f(baz, 1)\n", ["12|bar", "13|baz"]);
    check("1 2\n", "1 2 \n", ["", " "]);
    check("1 2\n", "1 2\r\n", ["", "␍"]);
    // Half of the line matches.
    check("a;\n", "b;\n", ["a", "b"]);
    check("1 2 3\n", "4 5 6\n", ["", ""]);
}

#[test]
fn shows_what_is_invisible() {
    assert_eq!(render("a\n", "a"), "- a\n+ a\n\\ no newline at the end\n");
    assert_eq!(render("a\n", "\x1b[1m\tb\n"), "- a\n+ \u{fffd}[1m    b\n");
}

#[test]
fn cuts_long_lines() {
    let texts = ["0123456789\n", "0123456789a\n"];
    let diff = Diff::new(texts[0], texts[1]);
    assert!(diff.has_longer_line(10));
    assert!(!diff.has_longer_line(11));
    assert_eq!(
        render(texts[0], texts[1]),
        "- 0123456789\n+ 0123456789...\n"
    );
    assert_eq!(
        render("aa bb cc dd ee\n", "aa xx cc dd ee\n"),
        "- aa bb cc d...\n+ aa xx cc d...\n"
    );
}
