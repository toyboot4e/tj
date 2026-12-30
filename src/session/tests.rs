use std::fs;

use super::*;

#[test]
fn round_trips_privately() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/session.json");
    assert!(Session::read(&path).unwrap() == Session::default());

    let session = Session {
        atcoder: Some("cookie".into()),
        yukicoder: None,
        shareoj: Some(ShareOjTokens {
            access: "s".into(),
            refresh: "r".into(),
            expires_at: u64::MAX,
        }),
    };
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    // Older versions of `tj` saved this.
    fs::write(&path, r#"{"atcoder": null, "yukicoder": "y"}"#).unwrap();
    assert!(Session::read(&path).unwrap().yukicoder.is_some());
    session.write(&path).unwrap();
    assert!(Session::read(&path).unwrap() == session);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0);
    }
}
