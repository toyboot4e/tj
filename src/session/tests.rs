use super::*;

#[test]
fn round_trips_privately() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path().join("nested");
    assert!(Session::read(&dir).unwrap() == Session::default());

    let session = Session {
        atcoder: Some("cookie".into()),
        yukicoder: None,
    };
    session.write(&dir).unwrap();
    assert!(Session::read(&dir).unwrap() == session);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(dir.join(FILE)).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0);
    }
}
