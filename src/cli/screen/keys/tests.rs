use super::*;
use crate::cli::screen::{CTRL_E, CTRL_Q, CTRL_Y};

#[test]
fn decodes_keys() {
    let unknown = |text: &str| Key::UnknownEscSeq(text.chars().collect());
    for (bytes, expected) in [
        ("j", vec![Key::Char('j')]),
        ("\x05\x1b[F", vec![Key::Char(CTRL_E), Key::End]),
        ("\x19\x11", vec![Key::Char(CTRL_Y), Key::Char(CTRL_Q)]),
        ("\x01\x1b[H\x1b[1~", vec![Key::Home; 3]),
        ("\x1b[4~\x1b[8~", vec![Key::End; 2]),
        ("\x1b[A\x1b[B", vec![Key::ArrowUp, Key::ArrowDown]),
        ("\x1b[C\x1b[D", vec![Key::ArrowRight, Key::ArrowLeft]),
        ("\x1b[5~\x1b[6~", vec![Key::PageUp, Key::PageDown]),
        (
            "\r\n\t\x03",
            vec![Key::Enter, Key::Enter, Key::Tab, Key::CtrlC],
        ),
        ("\x1b", vec![Key::Escape]),
        ("\x1b[", vec![unknown("[")]),
        ("\x1bxj", vec![unknown("x"), Key::Char('j')]),
        (
            "\x1b[<0;35;10Mj",
            vec![unknown("[<0;35;10M"), Key::Char('j')],
        ),
        ("\x1b[1;129A\x1b[5;129~", vec![Key::ArrowUp, Key::PageUp]),
        ("\x1b[32u\x1b[32;1;32u", vec![Key::Char(' '); 2]),
        (
            "\x1b[32;2u\x1b[32;2;32u\x1b[32;66;32u",
            vec![Key::PageUp; 3],
        ),
        (
            "\x1b[106;;106u\x1b[103;2;71u",
            vec![Key::Char('j'), Key::Char('G')],
        ),
        ("\x1b[106;65;74u", vec![Key::Char('J')]),
        (
            "\x1b[101;5u\x1b[121;133u",
            vec![Key::Char(CTRL_E), Key::Char(CTRL_Y)],
        ),
        (
            "\x1b[99;5u\x1b[27u\x1b[13u",
            vec![Key::CtrlC, Key::Escape, Key::Enter],
        ),
        ("\x1b[57441;2u", vec![unknown("[57441;2u")]),
        ("\x1b[106;3u", vec![unknown("[106;3u")]),
    ] {
        let mut rest = bytes.bytes();
        let mut keys = vec![];
        while rest.len() > 0 {
            keys.push(decode(|_| Ok(rest.next())).unwrap());
        }
        assert_eq!(keys, expected, "{bytes:?}");
    }
}
