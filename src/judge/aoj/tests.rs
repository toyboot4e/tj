use super::*;

#[test]
fn samples_in_statement() {
    let cases = parse_samples(
        "<h3>Input</h3><pre>N</pre>\
         <h3>Sample Input 1</h3>\n<pre>\n1 &lt; 2\n</pre>\
         <h3>Sample Output 1</h3>\n<pre>3</pre>",
    )
    .unwrap();
    assert_eq!(cases.len(), 1);
    assert_eq!(cases[0].input, b"1 < 2\n");
    assert_eq!(cases[0].output, b"3\n");
}
