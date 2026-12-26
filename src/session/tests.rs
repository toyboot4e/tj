use super::*;

#[test]
fn round_trips_privately() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/session.json");
    assert!(Session::read(&path).unwrap() == Session::default());

    let session = Session {
        atcoder: Some("cookie".into()),
        yukicoder: None,
    };
    session.write(&path).unwrap();
    assert!(Session::read(&path).unwrap() == session);
    #[cfg(unix)]
    {
        use std::{fs, os::unix::fs::PermissionsExt};
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0);
    }
}
