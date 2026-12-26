use super::*;

#[test]
fn urls() {
    for (url, expected) in [
        (
            "https://atcoder.jp/contests/abc300/tasks/abc300_a?lang=en",
            "AtCoder(Problem { contest: \"abc300\", task: \"abc300_a\" })",
        ),
        (
            "http://judge.u-aizu.ac.jp/onlinejudge/description.jsp?id=DSL_1_A&lang=jp",
            "Aoj(Id(\"DSL_1_A\"))",
        ),
        (
            "https://onlinejudge.u-aizu.ac.jp/problems/0423",
            "Aoj(Id(\"0423\"))",
        ),
        (
            "https://onlinejudge.u-aizu.ac.jp/courses/library/4/CGL/3/CGL_3_B",
            "Aoj(Id(\"CGL_3_B\"))",
        ),
        (
            "https://onlinejudge.u-aizu.ac.jp/challenges/sources/JAG/Prelim/2881",
            "Aoj(Id(\"2881\"))",
        ),
        (
            "https://onlinejudge.u-aizu.ac.jp/services/room.html#RitsCamp19Day2/problems/a",
            "Aoj(Arena { arena: \"RitsCamp19Day2\", letter: 'A' })",
        ),
        (
            "https://yukicoder.me/problems/no/499",
            "Yukicoder(Number(499))",
        ),
        ("https://yukicoder.me/problems/1476", "Yukicoder(Id(1476))"),
        (
            "https://judge.yosupo.jp/problem/unionfind",
            "LibraryChecker(Problem { id: \"unionfind\" })",
        ),
    ] {
        let problem = Problem::from_url(url).unwrap();
        assert_eq!(format!("{problem:?}"), expected);
    }
    for url in [
        "",
        "ftp://atcoder.jp/contests/abc300/tasks/abc300_a",
        "https://atcoder.jp/contests/abc300",
        "https://atcoder.jp/contests/abc300/tasks",
        "https://atcoder.jp/contests/abc300/tasks/a.b",
        "https://atcoder.jp/contests/a.b/tasks/abc300_a",
        "https://judge.u-aizu.ac.jp/onlinejudge/description.jsp",
        "https://judge.u-aizu.ac.jp/onlinejudge/description.jsp?id=",
        "https://judge.u-aizu.ac.jp/onlinejudge/description.jsp?id=a.b",
        "https://onlinejudge.u-aizu.ac.jp/home",
        "https://onlinejudge.u-aizu.ac.jp/services/room.html",
        "https://onlinejudge.u-aizu.ac.jp/services/room.html#A",
        "https://onlinejudge.u-aizu.ac.jp/services/room.html#A/problems/",
        "https://onlinejudge.u-aizu.ac.jp/services/room.html#A/problems/AB",
        "https://onlinejudge.u-aizu.ac.jp/services/room.html#A/problems/1",
        "https://onlinejudge.u-aizu.ac.jp/services/room.html#a.b/problems/A",
        "https://yukicoder.me/problems/no/x",
        "https://yukicoder.me/contests/276",
        "https://judge.yosupo.jp/problem/..%2f",
        "https://judge.yosupo.jp/submission/1",
        "https://example.com/problem/unionfind",
    ] {
        assert!(Problem::from_url(url).is_err(), "{url}");
    }
}

#[test]
fn contest_urls_need_valid_ids() {
    assert!(ContestId::parse("https://atcoder.jp/contests/abc300/tasks").is_ok());
    assert!(ContestId::parse("https://atcoder.jp/contests/a.b").is_err());
}

#[test]
fn cache_needs_checker_of_library_checker() {
    let dir = tempfile::tempdir().unwrap();
    let aoj = Problem::from_url("https://onlinejudge.u-aizu.ac.jp/problems/0423").unwrap();
    let library_checker = Problem::from_url("https://judge.yosupo.jp/problem/aplusb").unwrap();
    let is_cached = |problem| super::is_cached(dir.path(), problem);
    assert!(!is_cached(&aoj) && !is_cached(&library_checker));
    files::create_dir(&dir.path().join(TEST_DIR)).unwrap();
    assert!(is_cached(&aoj) && !is_cached(&library_checker));
    files::write(&dir.path().join(TEST_DIR).join(CHECKER), "").unwrap();
    assert!(is_cached(&library_checker));
}

#[test]
fn only_missing_directories_need_no_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a");
    remove_dir_if_exists(&path).unwrap();
    files::write(&path, "").unwrap();
    assert!(remove_dir_if_exists(&path).is_err());
}

#[test]
fn partial_downloads_are_discarded() {
    let root = tempfile::tempdir().unwrap();
    let dir = cache_dir(root.path(), "https://example.com");
    let failed = fill(&dir, |dir| {
        files::write(&dir.join("stale"), "")?;
        Err(Error::NoCases)
    });
    assert!(matches!(failed, Err(Error::NoCases)));
    assert!(!dir.exists());

    fill(&dir, |dir| Ok(files::write(&dir.join("a"), "")?)).unwrap();
    assert!(dir.join("a").exists());
    assert!(!dir.join("stale").exists());

    fill(&dir, |_| Ok(())).unwrap();
    assert!(!dir.join("a").exists());
}

#[test]
fn problems_need_cases() {
    let dir = tempfile::tempdir().unwrap();
    let format = Format::new(DEFAULT_FORMAT).unwrap();
    assert!(write_cases(dir.path(), &format, &[]).is_err());
    let case = Case {
        name: "a".into(),
        input: b"1".into(),
        output: b"2".into(),
    };
    write_cases(dir.path(), &format, &[case]).unwrap();
    assert_eq!(fs::read(dir.path().join("a.out")).unwrap(), b"2");
}
