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
            "Aoj(Problem { id: \"DSL_1_A\" })",
        ),
        (
            "https://onlinejudge.u-aizu.ac.jp/problems/0423",
            "Aoj(Problem { id: \"0423\" })",
        ),
        (
            "https://onlinejudge.u-aizu.ac.jp/courses/library/4/CGL/3/CGL_3_B",
            "Aoj(Problem { id: \"CGL_3_B\" })",
        ),
        (
            "https://onlinejudge.u-aizu.ac.jp/challenges/sources/JAG/Prelim/2881",
            "Aoj(Problem { id: \"2881\" })",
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
        "https://judge.u-aizu.ac.jp/onlinejudge/description.jsp",
        "https://onlinejudge.u-aizu.ac.jp/home",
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
