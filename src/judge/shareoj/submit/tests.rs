use super::*;

fn submission(json: &str) -> Submission {
    serde_json::from_str(json).unwrap()
}

#[test]
fn shows_progress_and_verdicts() {
    for (rest, expected, is_accepted) in [
        (
            r#""status": "QUEUED", "result": null"#,
            "waiting for the judge",
            false,
        ),
        (
            r#""status": "RUNNING", "result": null,
               "progress": {"phase": "PREPARING", "completed": 0, "total": 0}"#,
            "waiting for the judge",
            false,
        ),
        (
            r#""status": "RUNNING", "progress": {"phase": "JUDGING", "completed": 3, "total": 10}"#,
            "judging 3/10",
            false,
        ),
        // While it is judged again, the last result is not final.
        (
            r#""status": "QUEUED", "result": {"verdict": "AC"}"#,
            "waiting for the judge",
            false,
        ),
        (
            r#""status": "DONE", "result": {"verdict": "AC", "cpuTimeMs": 12.4, "memoryBytes": 3145728}"#,
            "AC (12 ms, 3 MB)",
            true,
        ),
        (
            r#""status": "DONE", "result": {"verdict": "CE"}"#,
            "CE",
            false,
        ),
        (
            r#""status": "DONE", "result": {"verdict": "WA",
               "scoring": {"score": 3050, "maxScore": 10000}}"#,
            "WA 30.5/100 points",
            false,
        ),
    ] {
        let submission = submission(&format!(
            r#"{{"id": "x", "problemTitle": "A + B", "runtime": "text", {rest}}}"#
        ));
        assert_eq!(submission.to_string(), format!("A + B (text): {expected}"));
        assert_eq!(submission.is_accepted(), is_accepted, "{expected}");
    }
}

#[test]
fn pages_have_short_ids() {
    let submission = submission(
        r#"{"id": "00000000-0000-0000-0000-00000000003e", "problemTitle": "", "runtime": "", "status": "QUEUED"}"#,
    );
    let url = "https://www.share-oj.net/my/submissions/0000000000000000000010";
    assert_eq!(submission.url(), url);
}

#[test]
fn stops_waiting() {
    let client = Client::fake(crate::session::Session::default(), |_| {
        Some(r#"{"id": "x", "problemTitle": "", "runtime": "", "status": "RUNNING"}"#.to_owned())
    });
    let submission =
        submission(r#"{"id": "x", "problemTitle": "", "runtime": "", "status": "QUEUED"}"#);
    let result = wait_for_verdict(&client, submission, Duration::from_millis(30));
    assert!(matches!(result, Err(Error::TimedOut)));
}
