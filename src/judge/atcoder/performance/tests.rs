use super::{Predictor, predictor};
use crate::{
    http::Client,
    judge::atcoder::{Row, Standings},
    session::Session,
};

/// Fetches the predictor of a contest with the given details and average performances.
fn fetch(
    kind: &str,
    start_time: i64,
    rated_range: (i32, i32),
    averages: &str,
) -> Option<Predictor> {
    let contest = serde_json::json!({
        "contestScreenName": "x", "contestType": kind, "startTime": start_time,
        "ratedrange": rated_range,
    });
    let averages = averages.to_owned();
    let client = Client::fake(Session::default(), move |url| match url {
        "https://data.ac-predictor.com/contest-details.json" => Some(format!("[{contest}]")),
        "https://data.ac-predictor.com/aperfs/x.json" => Some(averages.clone()),
        _ => None,
    });
    assert!(predictor(&client, "unknown").unwrap().is_none());
    predictor(&client, "x").unwrap()
}

/// Creates standings from the name, the rank, whether it is rated, and the number of submissions.
fn standings(users: &[(&str, u32, bool, u32)]) -> Standings {
    let row = |&(user, rank, is_rated, count): &(&str, u32, bool, u32)| {
        serde_json::from_value::<Row>(serde_json::json!({
            "Rank": rank, "UserScreenName": user, "IsRated": is_rated, "TaskResults": {},
            "TotalResult": {"Score": 0, "Elapsed": 0, "Penalty": 0, "Count": count},
        }))
        .unwrap()
    };
    Standings {
        is_final: false,
        tasks: vec![],
        rows: users.iter().map(row).collect(),
    }
}

fn predict(predictor: &Predictor, users: &[(&str, u32, bool, u32)]) -> Vec<Option<i32>> {
    let mut standings = standings(users);
    predictor.predict(&mut standings);
    standings.rows.iter().map(|row| row.performance).collect()
}

#[test]
fn predicts() {
    let averages = r#"{"a": 1600, "b": 1600.0}"#;
    let abc = fetch("algorithm", 0, (-10000, 1999), averages).unwrap();
    // Half of a win against two equal users is the middle.
    let tie = [("a", 1, true, 1), ("b", 1, true, 1)];
    assert_eq!(predict(&abc, &tie), [Some(1600); 2]);
    // 1 / (1 + 6^(x / 400)) is 1/4 for x = 400 log6(3), or 245.3.
    let apart = [("a", 1, true, 1), ("b", 2, true, 1)];
    assert_eq!(predict(&abc, &apart), [Some(1845), Some(1355)]);
    // Unrated users take no place, but see the performance of the next rated one.
    let unrated = [
        ("x", 1, false, 1),
        ("a", 2, true, 1),
        ("y", 3, false, 1),
        ("b", 4, true, 1),
        ("z", 5, false, 1),
    ];
    let expected = [Some(1845), Some(1845), Some(1355), Some(1355), None];
    assert_eq!(predict(&abc, &unrated), expected);
    assert_eq!(predict(&abc, &[("x", 1, false, 1)]), [None]);

    let capped = fetch("algorithm", 0, (-10000, 1999), r#"{"a": 3000}"#).unwrap();
    assert_eq!(predict(&capped, &[("a", 1, true, 1)]), [Some(2400)]);

    // Rated users without a submission don't count in heuristic contests.
    let ahc = fetch("heuristic", 0, (-10000, 10000), averages).unwrap();
    let idle = [("a", 1, true, 1), ("b", 2, true, 0)];
    assert_eq!(predict(&ahc, &idle), [Some(1600), None]);
}

#[test]
fn newcomers() {
    let day = 24 * 60 * 60;
    for (kind, start, range, expected) in [
        ("algorithm", 0, (-10000, 1199), 800),
        ("algorithm", 0, (-10000, 1999), 800),
        ("algorithm", 0, (-10000, 2799), 1000),
        ("algorithm", 0, (-10000, 10000), 1200),
        ("algorithm", 1_761_955_200 + day, (-10000, 1999), 1200),
        ("heuristic", 1_761_955_200 + day, (-10000, 10000), 1000),
    ] {
        let predictor = fetch(kind, start, range, "{}").unwrap();
        let performance = predict(&predictor, &[("new", 1, true, 1)]);
        assert_eq!(performance, [Some(expected)], "{kind} {start} {range:?}");
    }
}

#[test]
fn performances_are_positive() {
    let predict_against = |average: &str| {
        let averages = format!(r#"{{"a": {average}, "b": {average}}}"#);
        let predictor = fetch("algorithm", 0, (-10000, 1999), &averages).unwrap();
        predict(&predictor, &[("a", 1, true, 1), ("b", 1, true, 1)])[0]
    };
    assert_eq!(predict_against("400"), Some(400));
    assert_eq!(predict_against("0"), Some(147));
    assert_eq!(predict_against("-400"), Some(54));

    // Newcomers count as 0 in contests that are only for strong users.
    let div1 = fetch("algorithm", 0, (1600, 2999), "{}").unwrap();
    assert_eq!(predict(&div1, &[("new", 1, true, 1)]), [Some(147)]);
}

#[test]
fn unrated_contests_have_no_predictor() {
    assert!(fetch("algorithm", 0, (1, 0), "{}").is_none());
}
