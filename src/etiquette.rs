//! How `tj` treats the servers it accesses.
//!
//! This file only declares the rules. [`crate::http::Client`] applies the spacing and the identity
//! to every request.
//!
//! | Rule | Value |
//! |---|---|
//! | Spacing | [`HOSTS`], or [`DEFAULT_INTERVAL`] for other hosts, within each process |
//! | Concurrency | up to [`AOJ_CONNECTIONS`] requests at the same time for the test cases of Aizu Online Judge, otherwise one for each judge |
//! | Downloading ahead | `tj verify` downloads the test cases of later files while it runs earlier ones, and `tj new` and `tj add` the samples of later tasks while they set up earlier ones |
//! | Submitting | only what the user asks for, once. If AtCoder asks for a CAPTCHA, `tj` leaves it to the browser |
//! | Polling for verdicts | [`ATCODER_POLL_INTERVAL`], [`CODEFORCES_POLL_INTERVAL`], [`SHAREOJ_POLL_INTERVAL`], [`POLL_TIMEOUT`] |
//! | Polling for standings | `tj standings` until it quits: [`ATCODER_STANDINGS_INTERVAL`], [`ATCODER_STANDINGS_TIMEOUT`] |
//! | Other polling | none |
//! | Retries | none |
//! | Cache | `tj verify` downloads the test cases of a problem once and keeps them |
//! | AtCoder Problems | only when `tj history` runs: one request for every [`ATCODER_PROBLEMS_PAGE`] submissions, and only for those since [`ATCODER_PROBLEMS_OVERLAP`] before the last one in the cache |
//! | ac-predictor | two requests when `tj standings` starts, or one if the contest is unrated |
//! | Identity | [`USER_AGENT`] |
//! | Git | outside of the client: the problems of Library Checker are cloned once, and pulled when `tj` needs them after [`LIBRARY_CHECKER_INTERVAL`] or for a problem that is not there, at most once per run |

use std::time::Duration;

/// The spacing of requests to a host.
#[derive(Debug, Clone, Copy)]
pub struct Host {
    pub name: &'static str,
    /// The minimum time between the starts of two requests.
    pub interval: Duration,
}

pub const HOSTS: &[Host] = &[
    Host {
        name: "atcoder.jp",
        interval: Duration::from_secs(1),
    },
    // The API allows one request per two seconds.
    Host {
        name: "codeforces.com",
        interval: Duration::from_secs(2),
    },
    Host {
        name: "yukicoder.me",
        interval: Duration::from_secs(1),
    },
    Host {
        name: "judgeapi.u-aizu.ac.jp",
        interval: Duration::from_secs(1),
    },
    // Each test case takes two requests, and a problem can have dozens of them.
    Host {
        name: "judgedat.u-aizu.ac.jp",
        interval: Duration::from_millis(100),
    },
    Host {
        name: "api.share-oj.net",
        interval: Duration::from_secs(1),
    },
    // The API of AtCoder Problems asks to sleep for more than one second.
    Host {
        name: "kenkoooo.com",
        interval: Duration::from_secs(2),
    },
];

/// The spacing for hosts that are not in [`HOSTS`].
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(1);

/// How many requests for the test cases of Aizu Online Judge may be in progress at the same time.
/// They are still spaced out.
pub const AOJ_CONNECTIONS: usize = 4;

/// The time between looks at the submissions to an AtCoder contest.
pub const ATCODER_POLL_INTERVAL: Duration = Duration::from_secs(5);
/// The time between looks at the submissions of a Codeforces user.
pub const CODEFORCES_POLL_INTERVAL: Duration = Duration::from_secs(3);
/// The time between looks at a submission to ShareOJ, whose website does the same.
pub const SHAREOJ_POLL_INTERVAL: Duration = Duration::from_secs(3);
/// How long to wait for a verdict.
pub const POLL_TIMEOUT: Duration = Duration::from_mins(30);

/// The time between updates of the standings of an AtCoder contest, which take megabytes.
pub const ATCODER_STANDINGS_INTERVAL: Duration = Duration::from_mins(1);
/// How long to keep the standings up to date, in case they are left open.
pub const ATCODER_STANDINGS_TIMEOUT: Duration = Duration::from_hours(6);

/// The most submissions in a response of AtCoder Problems.
pub const ATCODER_PROBLEMS_PAGE: usize = 500;
/// How long before the last known submission to look again, as AtCoder Problems can collect
/// submissions late and AtCoder can judge them again.
pub const ATCODER_PROBLEMS_OVERLAP: Duration = Duration::from_hours(48);

/// How old the problems of Library Checker can be before `tj` pulls them again.
pub const LIBRARY_CHECKER_INTERVAL: Duration = Duration::from_hours(24);

/// The name, version and repository of `tj`, from `Cargo.toml`.
pub const USER_AGENT: &str = concat!(
    env!("CARGO_PKG_NAME"),
    "/",
    env!("CARGO_PKG_VERSION"),
    " (+",
    env!("CARGO_PKG_REPOSITORY"),
    ")"
);
