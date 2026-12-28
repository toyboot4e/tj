use crate::project::{Project, stderr};

/// Returns the code of the color of a user with the rating, or an empty one without a color.
fn colors(ratings: &[i32]) -> Vec<String> {
    let rows = ratings.iter().enumerate().map(|(i, rating)| {
        serde_json::json!({
            "Rank": i + 1, "UserScreenName": format!("user{i}"), "Rating": rating,
            "TaskResults": {}, "TotalResult": {"Score": 0, "Elapsed": 0, "Penalty": 0},
        })
    });
    let rows: Vec<_> = rows.collect();
    let standings = serde_json::json!({"Fixed": true, "TaskInfo": [], "StandingsData": rows});

    let project = Project::new(&[]);
    project.write(
        "../home/.local/share/tj/session.json",
        r#"{"atcoder": "x"}"#,
    );
    let account = "<ul id='user-nav-tabs'><li><a href='/users/me'>Profile</a></li></ul>\
                   <script>var favs = [];</script>";
    let contest = "https://atcoder.jp/contests/abc300";
    let pages = [
        ("https://atcoder.jp/settings/fav", account),
        (
            &*format!("{contest}/standings/json"),
            &*standings.to_string(),
        ),
        ("https://data.ac-predictor.com/contest-details.json", "[]"),
    ];
    let output = project
        .offline(&["standings", "-c", "abc300", "--once"], &pages)
        .env("CLICOLOR_FORCE", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    let text = String::from_utf8(output.stdout).unwrap();
    let color = |i: usize| {
        let (before, _) = text.split_once(&format!("user{i}")).unwrap();
        let code = before.rsplit_once("\x1b[").unwrap().1;
        // A code that ends earlier belongs to something else.
        code.strip_suffix('m').unwrap_or_default().to_owned()
    };
    (0..ratings.len()).map(color).collect()
}

#[test]
fn ratings_have_colors() {
    // The lowest and the highest rating of each color on AtCoder.
    let ranges = [
        [-1, -1],
        [0, 0],
        [1, 399],
        [400, 799],
        [800, 1199],
        [1200, 1599],
        [1600, 1999],
        [2000, 2399],
        [2400, 2799],
        [2800, 4000],
    ];
    let found = colors(&ranges.concat());
    for (range, colors) in ranges.iter().zip(found.chunks(2)) {
        assert_eq!(colors[0], colors[1], "{range:?}");
        assert_eq!(colors[0].is_empty(), range[0] == 0, "{range:?}");
    }
    let mut different = found;
    different.sort();
    different.dedup();
    assert_eq!(different.len(), ranges.len(), "{different:?}");
}
