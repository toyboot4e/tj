use std::fs;

use proptest::prelude::*;

use super::*;

fn case(name: &str) -> Case {
    Case {
        name: name.into(),
        input: b"1\n".to_vec(),
        output: b"2\n".to_vec(),
    }
}

#[test]
fn writes_and_finds() {
    let dir = tempfile::tempdir().unwrap();
    for format in ["%s.%e", "%e/%s", "nested/%e/%s.txt"] {
        let dir = dir.path().join(format.replace(['%', '/'], "_"));
        let format = Format::new(format).unwrap();
        for name in ["b", "a.b", "a"] {
            format.write(&dir, &case(name)).unwrap();
        }
        let found = format.find(&dir).unwrap();
        let names: Vec<_> = found.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["a", "a.b", "b"]);
        assert_eq!(fs::read(&found[0].input).unwrap(), b"1\n");
        assert_eq!(fs::read(found[0].output.as_ref().unwrap()).unwrap(), b"2\n");
    }
}

#[test]
fn ignores_unrelated_files() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.in", "checker", ".b.in", "c.in~", "#d.in#", "e.inn"] {
        fs::write(dir.path().join(name), "").unwrap();
    }
    let format = Format::new(DEFAULT_FORMAT).unwrap();
    let found = format.find(dir.path()).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].name.as_str(), &found[0].output), ("a", &None));

    fs::write(dir.path().join("z.out"), "").unwrap();
    assert!(format.find(dir.path()).is_err());
}

#[test]
fn ignores_backups_whatever_the_format() {
    let dir = tempfile::tempdir().unwrap();
    let format = Format::new("%e/%s").unwrap();
    for name in ["a", "#b", "c#", "d~", "#e#", ".f"] {
        files::write(&dir.path().join("in").join(name), "").unwrap();
    }
    let found = format.find(dir.path()).unwrap();
    let names: Vec<_> = found.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["#b", "a", "c#"]);
}

#[test]
fn rejects_bad_formats_and_names() {
    for format in ["%s", "%e", "%s%s.%e", "a"] {
        assert!(Format::new(format).is_err(), "{format}");
    }
    let dir = tempfile::tempdir().unwrap();
    let format = Format::new(DEFAULT_FORMAT).unwrap();
    for name in ["", "..", "../a", "/a", "a/b", "a\\b", ".a"] {
        assert!(format.write(dir.path(), &case(name)).is_err(), "{name}");
    }
}

fn block(title: &str, content: &str) -> (String, String) {
    (title.into(), content.into())
}

#[test]
fn samples() {
    let cases = pair_samples([
        block("入力例 1", "\r\n1 2\r\n3"),
        block("入力例 1 に対する出力例", "6\n"),
        block("Sample Input 2", "1"),
        block("Output for Sample Input 2", ""),
    ])
    .unwrap();
    assert_eq!(cases[0].name, "sample-1");
    assert_eq!(cases[0].input, b"1 2\n3\n");
    assert_eq!(cases[0].output, b"6\n");
    assert_eq!(cases[1].name, "sample-2");
    assert_eq!(cases[1].output, b"\n");

    assert!(pair_samples([block("Sample Input 1", "1")]).is_err());
    assert!(pair_samples([block("Output", "1"), block("Input", "1")]).is_err());
    assert!(pair_samples([block("Input", "1"), block("Input", "1")]).is_err());
}

proptest! {
    #[test]
    fn format_round_trips(name in "[a-z%_]([a-z%_.-]{0,10}[a-z%_-])?") {
        for format in ["%s.%e", "%e/%s", "x%s-%e.txt"] {
            let dir = tempfile::tempdir().unwrap();
            let format = Format::new(format).unwrap();
            format.write(dir.path(), &case(&name)).unwrap();
            let found = format.find(dir.path()).unwrap();
            prop_assert_eq!(found.len(), 1);
            prop_assert_eq!(&found[0].name, &name);
            prop_assert!(found[0].output.is_some());
        }
    }
}
