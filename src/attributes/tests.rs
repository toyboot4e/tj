use super::*;

#[test]
fn comments() {
    let attributes = from_comments(
        "// verification-helper: PROBLEM https://example.com/a \r\n\
         # verify-helper: ERROR 1e-6\n\
         // verification-helper: IGNORE\n\
         // competitive-verifier: TLE 5\n\
         // verification-helper: lowercase ignored\n",
    );
    assert_eq!(attributes.len(), 4);
    assert_eq!(attributes["PROBLEM"], "https://example.com/a");
    assert_eq!(attributes["ERROR"], "1e-6");
    assert_eq!(attributes["IGNORE"], "");
    assert_eq!(attributes["TLE"], "5");
}

#[test]
fn macros() {
    let attributes = from_macros(
        "#define PROBLEM \"https://example.com/a\"\n#define ERROR 1e-6\n#define IGNORE\n#define Q \"\n",
    );
    assert_eq!(attributes["PROBLEM"], "https://example.com/a");
    assert_eq!(attributes["ERROR"], "1e-6");
    assert_eq!(attributes["IGNORE"], "");
    assert_eq!(attributes["Q"], "\"");
}
