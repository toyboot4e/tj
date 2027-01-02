//! Prints the values in `src/etiquette.rs` as Markdown, for README.

use tj::etiquette::{
    AOJ_CONNECTIONS, ATCODER_POLL_INTERVAL, ATCODER_PROBLEMS_OVERLAP, ATCODER_PROBLEMS_PAGE,
    ATCODER_STANDINGS_INTERVAL, ATCODER_STANDINGS_TIMEOUT, CODEFORCES_POLL_INTERVAL,
    DEFAULT_INTERVAL, HOSTS, LIBRARY_CHECKER_INTERVAL, POLL_TIMEOUT, SHAREOJ_POLL_INTERVAL,
    USER_AGENT,
};

fn main() {
    println!("| Host | Time between requests |\n|---|---|");
    for host in HOSTS {
        println!("| `{}` | {:?} |", host.name, host.interval);
    }
    println!("| Others | {DEFAULT_INTERVAL:?} |");
    println!();
    println!(
        "- Up to {AOJ_CONNECTIONS} requests for the test cases of Aizu Online Judge can overlap. \
         Other downloads from a judge go one by one."
    );
    println!(
        "- `tj verify` downloads the test cases of later files while it runs earlier ones. \
         `tj new` and `tj add` do the same for tasks."
    );
    println!(
        "- The problems of Library Checker come from GitHub. `tj` clones them once, and pulls when \
         it needs them {} hours after the last time, or needs a problem that is not there.",
        LIBRARY_CHECKER_INTERVAL.as_secs() / 3600
    );
    println!(
        "- `tj submit` sends only what you ask for, once. If AtCoder asks for a CAPTCHA, it leaves \
         that to you in the browser."
    );
    println!(
        "- While waiting for a verdict, `tj` checks every {ATCODER_POLL_INTERVAL:?} on AtCoder, \
         every {CODEFORCES_POLL_INTERVAL:?} on Codeforces and every {SHAREOJ_POLL_INTERVAL:?} on \
         ShareOJ, for up to {} minutes.",
        POLL_TIMEOUT.as_secs() / 60
    );
    println!(
        "- `tj standings` updates the standings every {ATCODER_STANDINGS_INTERVAL:?} while it is \
         open, for up to {} hours.",
        ATCODER_STANDINGS_TIMEOUT.as_secs() / 3600
    );
    println!(
        "- `tj standings` gets the data for performances from the server of ac-predictor once, when \
         it starts, with up to two requests."
    );
    println!(
        "- `tj history` sends AtCoder Problems one request for every {ATCODER_PROBLEMS_PAGE} \
         submissions, so usually one each time you run it. It keeps the submissions, and asks only \
         for those since {} hours before the last one.",
        ATCODER_PROBLEMS_OVERLAP.as_secs() / 3600
    );
    println!("- The User-Agent is `{USER_AGENT}`.");
}
