use std::io::Write as _;

use zip::{ZipWriter, write::SimpleFileOptions};

use super::*;

#[test]
fn samples() {
    let cases = parse_samples(
        "<pre>x</pre><div class='sample'><h5>サンプル1</h5><div class='paragraph'>\
         <h6>入力</h6><pre>yukicoder\n</pre><h6>出力</h6><pre>Hello World!\n</pre>\
         <p>note</p><pre>y</pre></div></div>",
    )
    .unwrap();
    assert_eq!(cases.len(), 1);
    assert_eq!(cases[0].input, b"yukicoder\n");
    assert_eq!(cases[0].output, b"Hello World!\n");
}

#[test]
fn zip_archive() {
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    for name in [
        "test_in/a.txt",
        "test_out/a.txt",
        "test_in/unpaired.txt",
        "test_in/nested/b.txt",
        "test_out/nested/b.txt",
        "readme.md",
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(name.as_bytes()).unwrap();
    }
    let cases = parse_zip(zip.finish().unwrap().get_ref()).unwrap();
    assert_eq!(
        cases,
        [Case {
            name: "a.txt".into(),
            input: b"test_in/a.txt".to_vec(),
            output: b"test_out/a.txt".to_vec(),
        }]
    );
    assert!(parse_zip(b"not a zip").is_err());
}

#[test]
fn multipart_body() {
    let (content_type, body) = multipart(&[("lang", b"cpp"), ("source", b"toy-verify-boundary")]);
    assert_eq!(
        content_type,
        "multipart/form-data; boundary=toy-verify-boundaryx"
    );
    assert_eq!(
        String::from_utf8(body).unwrap(),
        "--toy-verify-boundaryx\r\nContent-Disposition: form-data; name=\"lang\"\r\n\r\ncpp\r\n\
         --toy-verify-boundaryx\r\nContent-Disposition: form-data; name=\"source\"\r\n\r\n\
         toy-verify-boundary\r\n--toy-verify-boundaryx--\r\n"
    );
}
