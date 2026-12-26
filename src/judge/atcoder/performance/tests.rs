use std::collections::HashMap;

use super::{Contest, Predictor, positive, predictor};
use crate::{
    http::Client,
    judge::atcoder::{Row, Standings},
    session::Session,
};

fn contest(kind: &str, start_time: i64, rated_range: (i32, i32)) -> Contest {
    Contest {
        id: "x".into(),
        kind: kind.into(),
        start_time,
        rated_range,
    }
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
    let averages: HashMap<_, _> = [("a".into(), 1600.0), ("b".into(), 1600.0)].into();
    let abc = Predictor::new(&contest("algorithm", 0, (-10000, 1999)), averages.clone());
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

    let strong = [("a".into(), 3000.0)].into();
    let capped = Predictor::new(&contest("algorithm", 0, (-10000, 1999)), strong);
    assert_eq!(predict(&capped, &[("a", 1, true, 1)]), [Some(2400)]);

    // Rated users without a submission don't count in heuristic contests.
    let ahc = Predictor::new(&contest("heuristic", 0, (-10000, 10000)), averages);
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
        let predictor = Predictor::new(&contest(kind, start, range), HashMap::new());
        let performance = predict(&predictor, &[("new", 1, true, 1)]);
        assert_eq!(performance, [Some(expected)], "{kind} {start} {range:?}");
    }
    let div1 = Predictor::new(&contest("algorithm", 0, (1600, 2999)), HashMap::new());
    assert_eq!(predict(&div1, &[("new", 1, true, 1)]), [Some(positive(0))]);
}

#[test]
fn shows_positive_performances() {
    assert_eq!([400, 1234].map(positive), [400, 1234]);
    assert_eq!([0, -400, -2048].map(positive), [147, 54, 1]);
}

#[test]
fn asks_only_for_rated_contests() {
    let client = Client::fake(Session::default(), |url| {
        Some(match url.rsplit('/').next()? {
            "contest-details.json" => r#"[
                {"contestScreenName": "abc1", "contestType": "algorithm", "startTime": 0,
                 "ratedrange": [-10000, 1999]},
                {"contestScreenName": "unrated", "contestType": "algorithm", "startTime": 0,
                 "ratedrange": [1, 0]}]"#
                .to_owned(),
            "abc1.json" => r#"{"a": 1600, "b": -12.5}"#.to_owned(),
            _ => return None,
        })
    });
    let found = predictor(&client, "abc1").unwrap().unwrap();
    assert_eq!(found.averages["b"], -12.5);
    assert!(predictor(&client, "unrated").unwrap().is_none());
    assert!(predictor(&client, "private").unwrap().is_none());
}
