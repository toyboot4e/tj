use std::fs;

use super::*;

/// Returns the only part that has the file.
fn part(path: &Path, size: u64) -> u64 {
    let parts: Vec<_> = (0..size)
        .filter(|&index| Split { size, index }.contains(path))
        .collect();
    assert_eq!(parts.len(), 1, "{}", path.display());
    parts[0]
}

#[test]
fn parts_are_even() {
    let mut counts = [0; 4];
    for i in 0..400 {
        let index = part(Path::new(&format!("{i}.test.cpp")), 4);
        counts[usize::try_from(index).unwrap()] += 1;
    }
    assert!(
        counts.iter().all(|count| (70..130).contains(count)),
        "{counts:?}"
    );
}

#[test]
fn parts_do_not_depend_on_the_spelling() {
    for i in 0..20 {
        let path = format!("a/{i}.test.cpp");
        assert_eq!(
            part(Path::new(&path), 100),
            part(Path::new(&format!("./{path}")), 100)
        );
    }
    // Other versions and systems must agree.
    assert_eq!(part(&Path::new("a").join("b"), 100), 61);
}

#[test]
fn files_of_a_judge_stay_together() {
    let dir = tempfile::tempdir().unwrap();
    let parts = |host: &str| {
        let parts: std::collections::BTreeSet<_> = (0..10)
            .map(|i| {
                let path = dir.path().join(format!("{i}.test.cpp"));
                fs::write(&path, format!("// verification-helper: PROBLEM {host}{i}")).unwrap();
                part(&path, 100)
            })
            .collect();
        parts.len()
    };
    assert_eq!(parts("https://onlinejudge.u-aizu.ac.jp/problems/"), 1);
    assert_eq!(parts("https://yukicoder.me/problems/no/"), 1);
    assert_eq!(
        parts("https://www.share-oj.net/problems/000000000000000000000"),
        1
    );
    assert!(parts("https://judge.yosupo.jp/problem/") > 1);
}
