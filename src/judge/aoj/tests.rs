use super::*;
use crate::session::Session;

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

/// A client for a problem whose page and test cases are the given ones.
fn client(samples: &'static str) -> Client {
    Client::fake(Session::default(), move |url| {
        let page = match url {
            "https://judgedat.u-aizu.ac.jp/testcases/samples/A" => samples,
            "https://judgeapi.u-aizu.ac.jp/resources/descriptions/ja/A" => {
                r#"{"html": "<h3>入力例</h3><pre>5</pre><h3>出力例</h3><pre>6</pre>"}"#
            }
            "https://judgeapi.u-aizu.ac.jp/arenas/Camp/problems" => {
                r#"[{"id": "B", "problemId": "X"}, {"id": "C", "problemId": "A"}]"#
            }
            "https://judgedat.u-aizu.ac.jp/testcases/A/header" => {
                r#"{"headers": [{"serial": 1, "name": "x"}, {"serial": 2, "name": "y"}]}"#
            }
            "https://judgedat.u-aizu.ac.jp/testcases/A/1/in" => "1",
            "https://judgedat.u-aizu.ac.jp/testcases/A/1/out" => "2",
            "https://judgedat.u-aizu.ac.jp/testcases/A/2/in" => "3",
            "https://judgedat.u-aizu.ac.jp/testcases/A/2/out" => "4",
            _ => return None,
        };
        Some(page.to_owned())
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
fn downloads() {
    let problem = Problem::Id("A".into());
    assert_eq!(problem.url(), "https://onlinejudge.u-aizu.ac.jp/problems/A");
    let samples = r#"[{"serial": 1, "in": "1", "out": "2"}]"#;
    assert_eq!(
        problem.samples(&client(samples)).unwrap(),
        [case("sample-1", "1", "2")]
    );
    assert_eq!(
        problem.samples(&client("[]")).unwrap(),
        [case("sample-1", "5\n", "6\n")]
    );
    assert_eq!(
        problem.system_cases(&client("[]")).unwrap(),
        [case("x", "1", "2"), case("y", "3", "4")]
    );
}

#[test]
fn arenas() {
    let problem = |letter| Problem::Arena {
        arena: "Camp".into(),
        letter,
    };
    assert_eq!(
        problem('C').url(),
        "https://onlinejudge.u-aizu.ac.jp/services/room.html#Camp/problems/C"
    );
    let client = client("[]");
    assert_eq!(
        problem('C').system_cases(&client).unwrap(),
        [case("x", "1", "2"), case("y", "3", "4")]
    );
    assert_eq!(
        problem('C').samples(&client).unwrap(),
        [case("sample-1", "5\n", "6\n")]
    );
    let error = problem('D').samples(&client).unwrap_err();
    assert_eq!(error.to_string(), "problem D not found in arena Camp");
}
