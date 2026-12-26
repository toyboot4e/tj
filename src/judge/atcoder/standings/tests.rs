use super::{find, parse_user};

const STANDINGS: &str = r#"{"Fixed": false, "TaskInfo": [
    {"Assignment": "A", "TaskName": "First", "TaskScreenName": "abc300_a"},
    {"Assignment": "B", "TaskName": "Second", "TaskScreenName": "abc300_b"},
    {"Assignment": "C", "TaskName": "Third", "TaskScreenName": "abc300_c"},
    {"Assignment": "D", "TaskName": "Fourth", "TaskScreenName": "abc300_d"}],
  "StandingsData": [
    {"Rank": 1, "UserScreenName": "other", "TaskResults": {},
     "TotalResult": {"Count": 0, "Penalty": 0, "Score": 0, "Elapsed": 0}},
    {"Rank": 2, "UserScreenName": "Me", "TaskResults": {
       "abc300_c": {"Count": 2, "Failure": 2, "Penalty": 0, "Score": 0, "Elapsed": 0},
       "abc300_b": {"Count": 2, "Failure": 0, "Penalty": 1, "Score": 20050, "Elapsed": 605000000000},
       "abc300_a": {"Count": 1, "Failure": 0, "Penalty": 0, "Score": 10000, "Elapsed": 83000000000}},
     "TotalResult": {"Count": 5, "Penalty": 1, "Score": 30050, "Elapsed": 605000000000}}]}"#;

#[test]
fn finds_user() {
    let standing = |user| find(serde_json::from_str(STANDINGS).unwrap(), user);
    assert_eq!(
        standing("me").unwrap().to_string(),
        "Me: rank 2 of 2, 300.50 points, 10:05 (1 wrong)\n\
         A: 100 points, 1:23\n\
         B: 200.50 points, 10:05 (1 wrong)\n\
         C: 0 points (2 wrong)\n"
    );
    assert_eq!(standing("nobody"), None);
}

#[test]
fn owner_of_session() {
    let page = |name| format!("<script>var userScreenName = \"{name}\";</script>");
    assert_eq!(parse_user(&page("me_1")).as_deref(), Some("me_1"));
    assert_eq!(parse_user(&page("")), None);
}
