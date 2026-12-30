use super::*;
use crate::session::Session;

const STATEMENT: &str = r"## 入力
```input
$N$
```
<!-- sample-begin: a.txt -->
## サンプル 1
### 入力
```text
1

2
```
### 出力
````text
```
````
```text
note
```
<!-- sample-end: a.txt -->
### 出力の説明
```text
note
```
## 入力例 $2$
~~~
3
~~~
## 出力例 $2$
```
4
```
## 入出力例
```text
both
```
";

fn problem(url: &str) -> Problem {
    let path = url.strip_prefix("https://www.share-oj.net/").unwrap();
    Problem::from_path(&path.split('/').collect::<Vec<_>>()).unwrap()
}

fn client(samples: &'static str, contest: &'static str) -> Client {
    Client::fake(Session::default(), move |url| {
        let statement = || serde_json::json!({ "markdown": STATEMENT }).to_string();
        let page = match url.strip_prefix("https://api.share-oj.net/") {
            Some("problems/debdb195-5846-4af8-b8db-46fcef14052c/samples") => samples.to_owned(),
            Some(
                "problems/debdb195-5846-4af8-b8db-46fcef14052c"
                | "contests/00000000-0000-0000-0000-00000000003e/problems/x",
            ) => statement(),
            Some("contests/00000000-0000-0000-0000-00000000003e") => contest.to_owned(),
            None if url == "https://files.example.com/in?key=x" => "long".to_owned(),
            _ => return None,
        };
        Some(page)
    })
}

fn case(name: &str, input: &str, output: &str) -> Case {
    Case {
        name: name.into(),
        input: input.into(),
        output: output.into(),
    }
}

#[test]
fn ids() {
    for (short, uuid) in [
        (
            "0000000000000000000010",
            "00000000-0000-0000-0000-00000000003e",
        ),
        (
            "7n42DGM5Tflk9n8mt7Fhc7",
            "ffffffff-ffff-ffff-ffff-ffffffffffff",
        ),
    ] {
        assert_eq!(Id::parse(short).unwrap().uuid(), uuid);
        assert_eq!(Id::parse(uuid).unwrap().short(), short);
    }
    for id in [
        "",
        "7n42DGM5Tflk9n8mt7Fhc8",
        "zzzzzzzzzzzzzzzzzzzzzz",
        "000000000000000000001-",
        "00000000000000000000000000000000003e",
        "0000000000-00-0000-0000-00000000003e",
        "+0000000-0000-0000-0000-00000000003e",
    ] {
        assert_eq!(Id::parse(id), None, "{id}");
    }
}

#[test]
fn labels() {
    for (label, expected) in [
        ("A", Some(0)),
        ("Z", Some(25)),
        ("AA", Some(26)),
        ("BA", Some(52)),
        ("AAA", Some(702)),
        ("AAAA", None),
        ("a", None),
        ("", None),
    ] {
        assert_eq!(index(label), expected, "{label}");
    }
}

#[test]
fn published() {
    let samples = r#"{"items": [
        {"name": "", "input": " 1\n", "output": "2"},
        {"name": "a", "input": "", "output": "3", "inputFile": {"url": "https://files.example.com/in?key=x"}}
    ]}"#;
    let expected = [case("sample-1", " 1\n", "2"), case("sample-2", "long", "3")];
    let ended = r#"{"status": "ended", "problems": [
        {"id": "x"}, {"id": "debdb195-5846-4af8-b8db-46fcef14052c"}]}"#;
    let client = client(samples, ended);
    for url in [
        "https://www.share-oj.net/problems/debdb195-5846-4af8-b8db-46fcef14052c",
        "https://www.share-oj.net/contests/0000000000000000000010/B",
    ] {
        assert_eq!(problem(url).samples(&client).unwrap(), expected, "{url}");
    }
}

#[test]
fn only_in_statement() {
    let expected = [
        case("sample-1", "1\n\n2\n", "```\n"),
        case("sample-2", "3\n", "4\n"),
    ];
    let running = r#"{"status": "running", "problems": [{"id": "x"}]}"#;
    let client = client(r#"{"items": []}"#, running);
    let id = "https://www.share-oj.net/problems/debdb195-5846-4af8-b8db-46fcef14052c";
    for url in [
        id,
        "https://www.share-oj.net/contests/0000000000000000000010/A",
    ] {
        assert_eq!(problem(url).samples(&client).unwrap(), expected, "{url}");
    }
}

#[test]
fn contests_hide_problems_before_start() {
    let scheduled = r#"{"status": "scheduled", "problems": [{"id": "", "points": 100}]}"#;
    let client = client("", scheduled);
    for label in ["A", "B"] {
        let url = format!("https://www.share-oj.net/contests/0000000000000000000010/{label}");
        let error = problem(&url).samples(&client).unwrap_err();
        assert!(matches!(error, Error::NotInContest(l) if l == label));
    }
}

#[test]
fn urls_are_those_of_pages() {
    for url in [
        "https://www.share-oj.net/problems/0000000000000000000010",
        "https://www.share-oj.net/contests/0000000000000000000010/AB",
    ] {
        assert_eq!(problem(url).url(), url);
    }
}
