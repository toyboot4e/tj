use super::*;

fn expand_template(template: &str) -> Result<Vec<String>, Error> {
    expand(
        template,
        Path::new("a b.test.sh"),
        Path::new("/base"),
        Path::new("tmp"),
    )
}

#[test]
fn template() {
    assert_eq!(
        expand_template("cc {path} -o '{tempdir}/a.out' {{x}} -I{basedir}").unwrap(),
        ["cc", "a b.test.sh", "-o", "tmp/a.out", "{x}", "-I/base"]
    );
    assert!(expand_template("cc {unknown}").is_err());
    assert!(expand_template("cc {path").is_err());
    assert!(expand_template("cc 'x").is_err());
    assert!(expand_template("").is_err());
}
