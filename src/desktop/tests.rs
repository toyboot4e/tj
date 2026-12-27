use super::*;

#[test]
fn clipboard_fits_session() {
    let linux = ["wl-copy", "xclip", "xsel"];
    let both = ["WAYLAND_DISPLAY", "DISPLAY"];
    for (installed, variables, expected) in [
        (&linux[..], &both[..], Some("wl-copy")),
        (&linux, &["WAYLAND_DISPLAY"], Some("wl-copy")),
        (&linux, &["DISPLAY"], Some("xclip")),
        // Wayland sessions run programs for X11 too.
        (&["xclip"], &both, Some("xclip")),
        (&["xsel"], &["DISPLAY"], Some("xsel")),
        (&["xclip"], &["WAYLAND_DISPLAY"], None),
        // Such as over SSH.
        (&linux, &[], None),
        (&["pbcopy"], &[], Some("pbcopy")),
        (&["powershell.exe"], &[], Some("powershell.exe")),
        (&[], &both, None),
    ] {
        let found = choose(
            CLIPBOARDS,
            |name| installed.contains(&name),
            |variable| variables.contains(&variable),
        );
        assert_eq!(
            found.map(|argv| argv[0]),
            expected,
            "{installed:?} {variables:?}"
        );
    }
}
