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
