use super::*;

fn samples(statement: &str) -> Vec<(String, String)> {
    parse_samples(&format!("<div id='task-statement'>{statement}</div>"))
        .unwrap()
        .into_iter()
        .map(|c| {
            (
                String::from_utf8(c.input).unwrap(),
                String::from_utf8(c.output).unwrap(),
            )
        })
        .collect()
}

fn pair(input: &str, output: &str) -> (String, String) {
    (input.into(), output.into())
}

#[test]
fn current_layout() {
    let part = |title: &str, content: &str| {
        format!("<div class='part'><section><h3>{title}</h3><pre>{content}</pre></section></div>")
    };
    let statement = [
        "<span class='lang'><span class='lang-ja'>",
        &part("入力", "<var>N</var>"),
        &part("入力例 1", "3 125\r\n200\r\n"),
        &part("出力例 1", "2\r\n"),
        &part("入力例 2", "1 &lt; 2"),
        &part("出力例 2", "Yes"),
        "</span><span class='lang-en'>",
        &part("Input", "<var>N</var>"),
        &part("Sample Input 1", "3 125\r\n200\r\n"),
        &part("Sample Output 1", "2\r\n"),
        "</span></span>",
    ]
    .concat();
    assert_eq!(
        samples(&statement),
        [pair("3 125\n200\n", "2\n"), pair("1 < 2\n", "Yes\n")]
    );
}

#[test]
fn old_layouts() {
    let section = "<h3>入力例 1</h3><section><pre>1</pre><p>note</p><pre>x</pre></section>\
                   <h3>出力例 1</h3><section><pre>2</pre></section>";
    assert_eq!(samples(section), [pair("1\n", "2\n")]);

    let literal = "<p>入力例 1:</p><pre class='literal-block'>1</pre>\
                   <p>入力例 1 に対する出力例:</p><pre class='literal-block'>2</pre>\
                   <p>入力例</p><pre>x</pre>";
    assert_eq!(samples(literal), [pair("1\n", "2\n")]);
}

#[test]
fn no_samples() {
    assert!(parse_samples("<div id='task-statement'><pre>1</pre></div>").is_err());
    assert!(parse_samples("<h3>Sample Input 1</h3><pre>1</pre>").is_err());
}

#[test]
fn contest_pages() {
    assert_eq!(
        parse_title("<title>AtCoder Beginner Contest 300 - AtCoder</title>").unwrap(),
        "AtCoder Beginner Contest 300"
    );
    let row = |href: &str| {
        format!(
            "<div id='main-div'><table><tbody><tr>\
             <td><a href='{href}'>A</a></td><td><a href='{href}'>N-choice question</a></td>\
             <td>2 sec</td></tr></tbody></table></div>"
        )
    };
    let tasks = parse_tasks(&row("/contests/abc300/tasks/abc300_a")).unwrap();
    assert_eq!(
        tasks,
        [Task {
            id: "abc300_a".into(),
            label: "A".into(),
            title: "N-choice question".into(),
            url: "https://atcoder.jp/contests/abc300/tasks/abc300_a".into(),
        }]
    );
    assert!(parse_tasks(&row("/contests/abc300/tasks/..")).is_err());
}

fn latest_submission(status: &str) -> Submission {
    let row = |task: &str, status: &str| {
        format!(
            "<tr><td class='no-break'><time>2025-04-24 19:15:34+0900</time></td>\
             <td><a href='/contests/abc300/tasks/abc300_a'>{task}</a></td>\
             <td><a href='/users/me'>me</a></td>\
             <td><a href='/contests/abc300/submissions/me?f.Language=5055'>Python</a></td>\
             <td class='text-right submission-score' data-id='1'>0</td>\
             <td class='text-right'>265 Byte</td>{status}\
             <td><a href='/contests/abc300/submissions/1'>Detail</a></td></tr>"
        )
    };
    let rows = row("A - New", status) + &row("B - Old", JUDGED);
    parse_latest_submission(&format!("<table><tbody>{rows}</tbody></table>"))
        .unwrap()
        .unwrap()
}

const JUDGED: &str = "<td class='text-center'><span class='label label-success'>AC</span></td>\
                      <td class='text-right'>10 ms</td><td class='text-right'>8932 KB</td>";

#[test]
fn verdicts() {
    let waiting = |label: &str| {
        format!(
            "<td colspan='3' class='text-center waiting-judge' data-id='1'>\
             <span class='label label-default'>{label}</span></td>"
        )
    };
    let wrong = JUDGED.replace("AC", "WA");
    let compile_error = "<td colspan='3'><span class='label label-warning'>CE</span></td>";
    for (status, is_judged, is_accepted, expected) in [
        (JUDGED, true, true, "AC (10 ms, 8932 KB)"),
        (&wrong, true, false, "WA (10 ms, 8932 KB)"),
        (compile_error, true, false, "CE"),
        (&waiting("WJ"), false, false, "WJ"),
        (&waiting("2/7 WA"), false, false, "2/7 WA"),
        (&waiting("AC"), false, false, "AC"),
    ] {
        let submission = latest_submission(status);
        assert_eq!(submission.is_judged(), is_judged, "{expected}");
        assert_eq!(submission.is_accepted(), is_accepted, "{expected}");
        assert_eq!(
            submission.to_string(),
            format!("A - New (Python): {expected}")
        );
    }
}

#[test]
fn no_submissions() {
    let filters = "<table><tbody><tr><td>Task</td></tr></tbody></table>";
    assert_eq!(parse_latest_submission(filters).unwrap(), None);
    let broken = "<table><tbody><tr><td class='submission-score'>0</td></tr></tbody></table>";
    assert!(matches!(
        parse_latest_submission(broken),
        Err(Error::MalformedSubmission("task"))
    ));
}
