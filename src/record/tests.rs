use super::*;

#[test]
fn records_expire() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    fs::write(&a, "a").unwrap();
    fs::write(&b, "b").unwrap();
    let records = Records::new(dir.path().join("records"));
    assert!(!records.is_current(&a, "x"));
    records.remove(&a).unwrap();

    let record = || Record::new("x".into(), [a.clone(), b.clone()]).unwrap();
    records.save(&a, &record()).unwrap();
    assert!(records.is_current(&a, "x"));
    assert!(!records.is_current(&a, "y"));
    assert!(!records.is_current(&b, "x"));

    fs::write(&b, "changed").unwrap();
    assert!(!records.is_current(&a, "x"));
    records.save(&a, &record()).unwrap();
    assert!(records.is_current(&a, "x"));
    fs::remove_file(&b).unwrap();
    assert!(!records.is_current(&a, "x"));
    assert!(Record::new("x".into(), [b.clone()]).is_err());

    fs::write(&b, "changed").unwrap();
    assert!(records.is_current(&a, "x"));
    records.remove(&a).unwrap();
    assert!(!records.is_current(&a, "x"));
}

#[test]
fn failure_to_forget_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let records = Records::new(dir.path().into());
    let path = Path::new("a");
    fs::create_dir(records.location(path)).unwrap();
    assert!(records.remove(path).is_err());
}

#[test]
fn leading_dot_does_not_matter() {
    let records = Records::new("x".into());
    assert_eq!(
        records.location(Path::new("./a/b")),
        records.location(Path::new("a/b"))
    );
}

#[test]
fn directories_change_with_their_files() {
    let dir = tempfile::tempdir().unwrap();
    let cases = dir.path().join("cases");
    fs::create_dir_all(cases.join("sub")).unwrap();
    let record = Record::new("x".into(), [cases.clone()]).unwrap();
    assert!(record.is_current("x"));
    fs::write(cases.join("sub/a.in"), "").unwrap();
    assert!(!record.is_current("x"));
}
