use super::*;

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
