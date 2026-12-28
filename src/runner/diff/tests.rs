use console::strip_ansi_codes;

use super::*;

fn render(expected: &str, output: &str) -> String {
    let text = Diff::new(expected, output).render(10);
    strip_ansi_codes(&text).into_owned()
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
fn shows_what_is_invisible() {
    assert_eq!(render("a\n", "a"), "- a\n+ a\n\\ no newline at the end\n");
    assert_eq!(render("a\n", "\x1b[1m\tb\n"), "- a\n+ \u{fffd}[1m    b\n");
}

#[test]
fn cuts_long_lines() {
    let texts = ["0123456789\n", "0123456789a\n"];
    assert_eq!(
        render(texts[0], texts[1]),
        "- 0123456789\n+ 0123456789...\n"
    );
    assert_eq!(
        render("aa bb cc dd ee\n", "aa xx cc dd ee\n"),
        "- aa bb cc d...\n+ aa xx cc d...\n"
    );
}
