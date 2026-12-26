use super::*;

#[test]
fn scroll_bars() {
    let bar = |top, page, rows| scroll_bar(top, page, rows).into_iter().collect::<String>();
    assert_eq!(bar(0, 4, 4), "    ");
    assert_eq!(bar(0, 4, 8), "██││");
    assert_eq!(bar(2, 4, 8), "│██│");
    assert_eq!(bar(4, 4, 8), "││██");
    assert_eq!(bar(0, 4, 9999), "█│││");
    assert_eq!(bar(9995, 4, 9999), "│││█");
}

#[test]
fn fits_wide_characters() {
    assert_eq!(fit("ab", 3), "ab ");
    assert_eq!(fit("abcd", 3), "abc");
    assert_eq!(fit("あい", 4), "あい");
    assert_eq!(fit("あい", 3), "あ ");
}
