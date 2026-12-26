use super::parse_account;

fn page(script: &str) -> String {
    format!(
        "<ul id='user-nav-tabs'><li><a href='/users/me_1'>Profile</a></li>\
         <li><a href='/users/me_1/history'>History</a></li></ul>\
         <script>var other = 1;</script><script>{script}</script>"
    )
}

#[test]
fn favorites() {
    let account = parse_account(&page(r#"var favs = ["a","b_c"]; var x = 1;"#)).unwrap();
    assert_eq!(account.user, "me_1");
    assert_eq!(account.favorites, ["a".into(), "b_c".into()].into());
    let account = parse_account(&page("var favs = null;")).unwrap();
    assert!(account.favorites.is_empty());
}

#[test]
fn unknown_page() {
    assert!(parse_account(&page("")).is_err());
    assert!(parse_account(&page("var favs = [")).is_err());
    assert!(parse_account("<script>var favs = [];</script>").is_err());
}
