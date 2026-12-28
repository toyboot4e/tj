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
    let record = Record::new("x".into(), []).unwrap();
    records.save(path, &record).unwrap();
    let saved = files::walk(dir.path()).unwrap().remove(0);
    fs::remove_file(&saved).unwrap();
    fs::create_dir(&saved).unwrap();
    assert!(records.remove(path).is_err());
}

#[test]
fn leading_dot_does_not_matter() {
    let dir = tempfile::tempdir().unwrap();
    let records = Records::new(dir.path().into());
    let record = Record::new("x".into(), []).unwrap();
    records.save(Path::new("./a/b"), &record).unwrap();
    assert!(records.is_current(Path::new("a/b"), "x"));
    assert!(!records.is_current(Path::new("a/c"), "x"));
}

#[test]
fn directories_change_with_their_files() {
    let dir = tempfile::tempdir().unwrap();
    let cases = dir.path().join("cases");
    fs::create_dir_all(cases.join("sub")).unwrap();
    let records = Records::new(dir.path().join("records"));
    let record = Record::new("x".into(), [cases.clone()]).unwrap();
    records.save(&cases, &record).unwrap();
    assert!(records.is_current(&cases, "x"));
    fs::write(cases.join("sub/a.in"), "").unwrap();
    assert!(!records.is_current(&cases, "x"));
}
