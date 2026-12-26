use super::*;
use crate::session::Session;

#[test]
fn only_accepted_submissions_succeed() {
    for (verdict, expected) in [("OK", true), ("WRONG_ANSWER", false)] {
        let page = format!(
            r#"{{"status": "OK", "result": [{{"id": 1, "contestId": 1900,
                "problem": {{"index": "A", "name": "Water"}}, "verdict": "{verdict}",
                "programmingLanguage": "C++20", "testset": "TESTS", "passedTestCount": 2,
                "timeConsumedMillis": 15, "memoryConsumedBytes": 0}}]}}"#
        );
        let client = Client::fake(Session::default(), move |_| Some(page.clone()));
        assert_eq!(watch(&client, "me", None).unwrap(), expected, "{verdict}");
    }
}
