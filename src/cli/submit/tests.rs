use super::*;
use crate::session::Session;

#[test]
fn language_queries() {
    let find = |query: &str| {
        let languages = [("cpp", "C++17"), ("cpp23", "C++23"), ("rust", "Rust")]
            .map(|(id, name)| yukicoder::Language {
                id: id.into(),
                name: name.into(),
                ver: String::new(),
            })
            .into();
        find_language(languages, query).ok().map(|l| l.id)
    };
    assert_eq!(find("cpp").as_deref(), Some("cpp"));
    assert_eq!(find("c++23").as_deref(), Some("cpp23"));
    assert_eq!(find("RUST").as_deref(), Some("rust"));
    assert_eq!(find("c++"), None);
    assert_eq!(find(""), None);
    assert_eq!(find("java"), None);
}

#[test]
fn submits_without_asking() {
    let session = Session {
        atcoder: None,
        yukicoder: Some("x".into()),
    };
    let client = Client::fake(session, |url| {
        let page = match url {
            "https://yukicoder.me/api/v1/languages" => {
                r#"[{"Id": "cpp", "Name": "C++", "Ver": "1"}]"#
            }
            "https://yukicoder.me/api/v1/problems/no/1" => r#"{"ProblemId": 5}"#,
            "https://yukicoder.me/api/v1/problems/5/submit" => "submitted",
            _ => return None,
        };
        Some(page.to_owned())
    });
    let file = files::temporary(b"x").unwrap();
    let submit = Submit {
        file: Some(file.path().to_owned()),
        url: Some("https://yukicoder.me/problems/no/1".into()),
        language: Some("cpp".into()),
        no_watch: false,
        yes: true,
    };
    assert!(submit.run(&client).unwrap());
}
