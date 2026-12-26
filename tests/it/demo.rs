//! Runs the commands in the recordings of `tj demo` in a terminal, and compares what they print.
//!
//! With `$UPDATE_DEMO`, writes the recordings and the page with them instead.

use std::{
    collections::BTreeMap,
    env,
    fmt::Write as _,
    fs::{self, File},
    io::{Read as _, Write as _},
    os::unix::fs::{PermissionsExt as _, symlink},
    path::{Path, PathBuf},
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

use clap::CommandFactory as _;
use regex::Regex;
use rustix::{
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
    termios::{LocalModes, OptionalActions, Winsize, tcdrain, tcgetattr, tcsetattr, tcsetwinsize},
};
use similar::TextDiff;
use tj::{
    cli::Cli,
    demo::{RECORDINGS, command, window_width},
};

use crate::project::{Project, example};

/// The noon of 2026-06-20 in Japan.
const NOW: i64 = 1_781_924_400;
const DAY: i64 = 24 * 60 * 60;
const HOME: &str = "/home/me";
const CONTEST: &str = "https://atcoder.jp/contests/abc300";

const TITLES: [(&str, &str); 3] = [
    ("A", "N-choice question"),
    ("B", "Same Map in the RPG World"),
    ("C", "Cross"),
];

/// The samples of a task that asks to double a number.
const SAMPLES: [(&str, &str); 3] = [("3", "6"), ("0", "0"), ("2000000000", "4000000000")];

const DOUBLE: &str = "read n; echo $((n * 2))";

#[test]
fn recordings_are_current() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("demo");
    let is_update = env::var_os("UPDATE_DEMO").is_some();
    let mut drift = String::new();
    let mut check = |name: &str, expected: &str| {
        let path = dir.join(name);
        let actual = fs::read_to_string(&path).unwrap_or_default();
        if mask(&actual) == mask(expected) {
            return;
        }
        if is_update {
            fs::write(path, expected).unwrap();
        } else {
            let diff = TextDiff::from_lines(actual.as_str(), expected);
            let diff = diff.unified_diff().header(name, "now").to_string();
            write!(drift, "{}", diff.replace('\x1b', "\\e")).unwrap();
        }
    };

    let mut page = "# What `tj` looks like\n\n\
                    `tj demo` shows the same in the terminal, with colors. The contests, users and solutions are \
                    examples, but the output is real. `just demo-update` generates this directory.\n"
        .to_owned();
    for (name, _) in RECORDINGS {
        let file = format!("{name}.ansi");
        let old = fs::read_to_string(dir.join(&file)).unwrap();
        let new = record(name, &old);
        check(&file, &new);
        // Measurements differ in each run, so the page has those of the file.
        let shown = if mask(&old) == mask(&new) { old } else { new };
        let shown = console::strip_ansi_codes(&shown).into_owned();
        write!(page, "\n## {name}\n\n```console\n{shown}```\n").unwrap();
    }
    check("README.md", &page);
    assert!(
        drift.is_empty(),
        "the output of `tj` changed; if this is right, run `just demo-update`\n{drift}"
    );
}

#[test]
fn shows_recordings() {
    let project = Project::new(&[]);
    let all = project.succeed(&["demo"]);
    assert!(!all.contains('\x1b'), "{all}");
    let commands = |text: &str| text.lines().filter_map(command).count();
    let total: usize = RECORDINGS.iter().map(|(_, text)| commands(text)).sum();
    assert_eq!(commands(&all), total);

    let chosen = project.succeed(&["demo", "history"]);
    assert!(chosen.contains("\n$ tj history\n"), "{chosen}");
    assert!(all.contains(&chosen));
    assert_eq!(commands(&chosen), 1);
    project.fail(&["demo", "unknown"]);
}

#[test]
fn every_command_is_recorded() {
    // These need a browser or a secret, or show recordings themselves.
    let exceptions = ["listen", "login", "logout", "demo"];
    for subcommand in Cli::command().get_subcommands() {
        let name = subcommand.get_name();
        let is_recorded = RECORDINGS
            .iter()
            .flat_map(|(_, recording)| recording.lines())
            .filter_map(command)
            .any(|line| line.split(' ').take(2).eq(["tj", name]));
        assert_ne!(is_recorded, exceptions.contains(&name), "{name}");
    }
}

#[test]
fn quitting_stops_solutions() {
    let project = Project::new(&[]);
    prepare(&project, "test");
    script(&project, "home/stuck", "echo $$ > pid; exec sleep 30");
    let root = project.path("").canonicalize().unwrap();
    let start = Instant::now();
    let command = "tj test -i -c ./stuck sample-1; echo $? > status; \
                   sleep 0.2; kill -0 $(cat pid) 2> /dev/null || echo stopped >> status";
    let dir = root.join("home");
    let output = run_in_terminal(&project, &root, &dir, 80, command, "q", |output| {
        let is_running = output.contains("is running");
        while is_running && !dir.join("pid").exists() {
            assert!(start.elapsed() < Duration::from_secs(20));
            thread::sleep(Duration::from_millis(10));
        }
        is_running
    });
    assert!(start.elapsed() < Duration::from_secs(20));
    assert!(output.contains("0/1 finished"), "{output}");
    let status = fs::read_to_string(dir.join("status")).unwrap();
    assert_eq!(status, "1\nstopped\n");
}

#[test]
fn mouse_moves_scroll_bar() {
    let project = Project::new(&[]);
    prepare(&project, "");
    let input = "line\n".repeat(200);
    write(&project, "home/test/a.in", &input);
    write(&project, "home/test/a.out", "");
    script(&project, "home/a.out", "echo wrong");
    let root = project.path("").canonicalize().unwrap();
    let show = |mouse: &str| {
        let dir = root.join("home");
        let keys = format!("{mouse}q");
        let command = "tj test -i";
        // The window has 16 lines, so the text is in the lines from 3 to 15.
        run_in_terminal(&project, &root, &dir, 80, command, &keys, |output| {
            output.contains("accepted")
        })
    };
    let is_top = |output: &str| output.contains("input:");
    assert!(is_top(&show("")));
    let click = "\x1b[<0;80;15M\x1b[<0;80;15m";
    assert!(show(click).contains("│ wrong"));
    // Nothing moves after the release.
    assert!(show(&format!("{click}\x1b[<32;80;1M")).contains("│ wrong"));
    let hold = "\x1b[<0;80;3M\x1b[<32;80;9M";
    let output = show(hold);
    assert!(!is_top(&output) && !output.contains("│ wrong"), "{output}");
    assert!(is_top(&show(&format!("{hold}\x1b[<32;10;1M"))));
}

#[test]
fn browses_until_quit() {
    let project = Project::new(&[]);
    prepare(&project, "");
    for name in ["a", "b"] {
        write(&project, &format!("home/test/{name}.in"), "");
        write(&project, &format!("home/test/{name}.out"), "");
    }
    script(
        &project,
        "home/a.out",
        "head -c 2000000 /dev/zero | tr '\\0' x",
    );
    let root = project.path("").canonicalize().unwrap();
    // This goes to the second case, and drags the scroll bar to the end.
    let keys = "j\x1b[<0;80;15M\x1b[<0;80;15mq";
    let dir = root.join("home");
    let output = run_in_terminal(&project, &root, &dir, 80, "tj test -i", keys, |output| {
        output.contains("accepted")
    });
    let output = console::strip_ansi_codes(&output);
    assert!(output.contains("> WA  b"), "{output}");
    assert!(output.contains("(the rest is not shown)"), "{output}");
}

#[test]
fn colors_progress_by_failures() {
    let project = Project::new(&[]);
    prepare(&project, "");
    for (name, input) in [("a", "0\n"), ("b", "1\n")] {
        write(&project, &format!("home/test/{name}.in"), input);
        write(&project, &format!("home/test/{name}.out"), "");
    }
    script(
        &project,
        "home/a.out",
        "read n; [ $n = 0 ] || exec sleep 30; echo wrong",
    );
    let root = project.path("").canonicalize().unwrap();
    let dir = root.join("home");
    let output = record_terminal(&project, &root, &dir, 80, "tj test -i", "q", |output| {
        output.contains("1/2 finished")
    });
    assert!(output.contains("\x1b[2K0/2 finished, 0 failed"), "{output}");
    assert!(
        output.contains("\x1b[31m1/2 finished, 1 failed"),
        "{output}"
    );
}

#[test]
fn restores_terminal() {
    let project = Project::new(&[]);
    prepare(&project, "test");
    let root = project.path("").canonicalize().unwrap();
    let dir = root.join("home");
    let command = "stty -g > before; tj test -i; stty -g > after";
    let output = record_terminal(&project, &root, &dir, 80, command, "q", |output| {
        output.contains("accepted")
    });
    let enable = output.find("\x1b[?1002h\x1b[?1006h").unwrap();
    let disable = output.find("\x1b[?1006l\x1b[?1002l").unwrap();
    assert!(enable < disable, "{output}");
    let modes = |name: &str| fs::read_to_string(dir.join(name)).unwrap();
    assert_eq!(modes("before"), modes("after"));
}

#[test]
fn follows_standings_until_quit() {
    let project = Project::new(&[]);
    prepare(&project, "standings");
    let url = format!("{CONTEST}/standings/json");
    let is_ready = |output: &str| output.contains("no more updates") || output.contains("next in");
    let root = project.path("").canonicalize().unwrap();
    let dir = root.join("home");
    let run = |command: &str, keys: &str| {
        record_terminal(&project, &root, &dir, 80, command, keys, is_ready)
    };

    let output = run("tj standings -c abc300", "jq");
    let last = last_screen(&output).unwrap();
    let last = console::strip_ansi_codes(&last);
    assert!(last.contains("9-20 of 20"), "{last}");
    for command in [
        "tj standings -c abc300 --once",
        "tj standings -c abc300 < /dev/null",
    ] {
        let output = run(command, "q");
        assert!(output.contains("victor"), "{output}");
        assert!(!output.contains("j/k: "), "{output}");
    }

    // Neither final standings are followed, nor do users without a rating break the colors.
    let mut standings: serde_json::Value = serde_json::from_str(&standings()).unwrap();
    standings["Fixed"] = true.into();
    for row in standings["StandingsData"].as_array_mut().unwrap() {
        for key in ["Rating", "OldRating"] {
            row[key] = 0.into();
        }
    }
    page(&project, &url, &standings.to_string());
    let output = record_terminal(
        &project,
        &root,
        &dir,
        80,
        "tj standings -c abc300",
        "q",
        |output| output.contains("no more updates"),
    );
    assert!(output.contains("\x1b[32m"), "{output}");
    assert!(!output.contains(";m"), "{output}");
}

#[test]
fn asks_before_submission() {
    let project = Project::new(&[]);
    prepare(&project, "submit");
    page(
        &project,
        "https://yukicoder.me/api/v1/languages",
        r#"[{"Id": "cpp", "Name": "C++", "Ver": "1"}]"#,
    );
    page(
        &project,
        "https://yukicoder.me/api/v1/problems/no/1",
        r#"{"ProblemId": 5}"#,
    );
    page(
        &project,
        "https://yukicoder.me/api/v1/problems/5/submit",
        "accepted by the server",
    );
    let root = project.path("").canonicalize().unwrap();
    let dir = root.join("home");
    let command = "YUKICODER_TOKEN=x tj submit main.cpp -u https://yukicoder.me/problems/no/1; \
                   echo status $?";
    for (key, is_submitted) in [("y", true), ("n", false)] {
        let output = run_in_terminal(&project, &root, &dir, 80, command, key, |output| {
            output.contains("Submit?")
        });
        assert!(output.contains("Submit?"), "{output}");
        let has_response = output.contains("accepted by the server");
        assert_eq!(has_response, is_submitted, "{output}");
        assert_eq!(output.contains("status 0"), is_submitted, "{output}");
    }
}

/// Hides what differs in each run: measurements, temporary names and the clock.
fn mask(text: &str) -> String {
    let varying = Regex::new(r"\d+\.\d{3} s, \d+ MB|/build-\w+|\d+s ago, next in \d+s").unwrap();
    varying.replace_all(text, "_").into_owned()
}

/// Runs the commands of a recording, and returns the new one.
fn record(name: &str, recording: &str) -> String {
    let project = Project::new(&[]);
    prepare(&project, name);
    let root = project.path("").canonicalize().unwrap();
    let home = root.join("home");
    let mut dir = home.clone();
    let mut text = String::new();
    let mut width = 80;
    for line in recording.lines() {
        if line.starts_with("# ") {
            writeln!(text, "{line}").unwrap();
            width = window_width(line).unwrap_or(width);
            continue;
        }
        let Some(command) = command(line) else {
            continue;
        };
        writeln!(text, "$ {command}").unwrap();
        if let Some(path) = command.strip_prefix("cd ") {
            dir.push(path);
            continue;
        }
        let can_quit = |output: &str| {
            command.starts_with("tj standings") && output.contains("j/k: ")
                || command.starts_with("tj test -i") && output.contains("accepted")
        };
        let output = run_in_terminal(&project, &root, &dir, width, command, "q", can_quit);
        text.push_str(&output.replace(home.to_str().unwrap(), HOME));
    }
    text
}

/// Runs a command like a user does, and returns the text that stays on the screen.
///
/// Presses the keys once `is_ready` returns `true` for the output so far.
fn run_in_terminal(
    project: &Project,
    root: &Path,
    dir: &Path,
    width: u16,
    command: &str,
    keys: &str,
    is_ready: impl Fn(&str) -> bool,
) -> String {
    let output = record_terminal(project, root, dir, width, command, keys, is_ready);
    last_screen(&output).unwrap_or(output)
}

/// Does the same as [`run_in_terminal`], but returns everything that the terminal gets.
fn record_terminal(
    project: &Project,
    root: &Path,
    dir: &Path,
    width: u16,
    command: &str,
    keys: &str,
    is_ready: impl Fn(&str) -> bool,
) -> String {
    let terminal = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&terminal).unwrap();
    unlockpt(&terminal).unwrap();
    let path = ptsname(&terminal, vec![]).unwrap();
    let side = File::options()
        .read(true)
        .write(true)
        .open(path.to_str().unwrap())
        .unwrap();
    let mut modes = tcgetattr(&side).unwrap();
    modes.local_modes.remove(LocalModes::ECHO);
    tcsetattr(&side, OptionalActions::Now, &modes).unwrap();
    let window = Winsize {
        ws_row: 16,
        ws_col: width,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    tcsetwinsize(&side, window).unwrap();

    let mut shell = project.program_in(dir, "sh".as_ref());
    shell
        .args(["-c", command])
        .env("HOME", root.join("home"))
        .env("TJ_PAGES", root.join("pages"))
        .env("TJ_NOW", NOW.to_string())
        .env("BROWSER", "true")
        .env("TERM", "xterm-256color")
        .stdin(Stdio::from(side.try_clone().unwrap()))
        .stdout(Stdio::from(side.try_clone().unwrap()))
        .stderr(Stdio::from(side.try_clone().unwrap()));
    for variable in ["NO_COLOR", "CLICOLOR", "CLICOLOR_FORCE", "GITHUB_ACTIONS"] {
        shell.env_remove(variable);
    }
    let mut child = shell.spawn().unwrap();
    drop(shell);
    // The output ends when nobody has the other side of the terminal. macOS then drops what is not
    // read yet, so this keeps it open until everything is.
    let closer = thread::spawn(move || {
        child.wait().unwrap();
        tcdrain(&side).unwrap();
    });

    let mut terminal = File::from(terminal);
    let mut has_pressed = false;
    let mut output = vec![];
    let mut buffer = [0; 4096];
    // Linux reports the end as an error.
    while let Ok(count @ 1..) = terminal.read(&mut buffer) {
        output.extend_from_slice(&buffer[..count]);
        if !has_pressed && is_ready(&String::from_utf8_lossy(&output)) {
            terminal.write_all(keys.as_bytes()).unwrap();
            has_pressed = true;
        }
    }
    closer.join().unwrap();

    String::from_utf8(output).unwrap().replace("\r\n", "\n")
}

/// Returns what a full-screen command shows at the end, or `None` for other commands.
fn last_screen(output: &str) -> Option<String> {
    let (_, output) = output.rsplit_once("\x1b[2J")?;
    let row = Regex::new(r"\x1b\[(\d+);1H\x1b\[2K([^\n]*?)(?:\x1b\[\d+;1H|$)").unwrap();
    let mut lines = BTreeMap::new();
    let mut start = 0;
    while let Some(captures) = row.captures_at(output, start) {
        let text = captures.get(2).unwrap();
        lines.insert(captures[1].parse::<usize>().unwrap(), text.as_str());
        start = text.end();
    }
    Some(lines.into_values().flat_map(|line| [line, "\n"]).collect())
}

/// Creates the files and the pages that the commands of a recording need.
fn prepare(project: &Project, name: &str) {
    script(project, "bin/pbcopy", "cat > /dev/null");
    symlink(example("offline"), project.path("bin/tj")).unwrap();
    write(
        project,
        "home/.local/share/tj/session.json",
        r#"{"atcoder": "x", "yukicoder": null}"#,
    );
    pages(project);
    match name {
        "test" => {
            samples(project, "home/test", "sample-");
            script(project, "home/a.out", DOUBLE);
            // This has 32 bits, and gives up on zero.
            script(
                project,
                "home/wrong",
                "read n; [ $n != 0 ] || exit 1; echo $(((n * 2 + (1 << 31)) % (1 << 32) - (1 << 31)))",
            );
            script(
                project,
                "home/debug",
                "read n; echo \"n = $n\" >&2; echo $((n * 2))",
            );
            script(project, "home/slow", "sleep 10");
        }
        "test-reactive" => {
            script(project, "home/a.out", "echo 21; read answer");
            script(project, "home/judge", "read n; echo correct; [ $n = 21 ]");
        }
        "generate-input" => {
            script(project, "home/gen", "echo $(($1 * 7))");
            script(project, "home/naive", DOUBLE);
            script(
                project,
                "home/a.out",
                "read n; [ $n -lt 20 ] && echo $((n * 2)) || echo $((n * 2 + 1))",
            );
        }
        "submit" => {
            write(project, "home/main.cpp", "int main() {}\n");
            let contest = format!(
                r#"{{"contest": {{"id": "abc300", "title": "AtCoder Beginner Contest 300",
                "url": "{CONTEST}"}}, "tasks": [{{"id": "abc300_a", "label": "A",
                "title": "N-choice question", "url": "{CONTEST}/tasks/abc300_a",
                "directory": {{"path": "a", "testdir": "tests", "submit": "main.cpp"}}}}]}}"#
            );
            write(project, "home/abc300/contest.acc.json", &contest);
            write(project, "home/abc300/a/main.cpp", "int main() {}\n");
        }
        "doctor" => {
            for name in ["g++", "clang++", "git"] {
                script(project, &format!("bin/{name}"), "exit 1");
            }
            let config = "template = \"cpp\"\ncodeforces_handle = \"me\"\n";
            write(project, "home/.config/tj/config.toml", config);
            let template = "home/.config/tj/templates/cpp";
            write(project, &format!("{template}/main.cpp"), "int main() {}\n");
            write(
                project,
                &format!("{template}/template.json"),
                r#"{"task": {"program": ["main.cpp"], "submit": "main.cpp"}}"#,
            );
        }
        "session" => {
            for template in ["cpp", "rust"] {
                let path = format!("home/.config/tj/templates/{template}/template.json");
                write(project, &path, r#"{"task": {}}"#);
            }
        }
        "verify" => library(project),
        _ => {}
    }
}

/// Creates a library where one of two files is wrong for large numbers.
fn library(project: &Project) {
    let url = project.cache_problem();
    fs::rename(
        project.work().join(".verify-helper"),
        project.path("home/.verify-helper"),
    )
    .unwrap();
    let cache = fs::read_dir(project.path("home/.verify-helper/cache"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .file_name();
    let tests = format!("home/.verify-helper/cache/{}/test", cache.display());
    fs::remove_dir_all(project.path(&tests)).unwrap();
    samples(project, &tests, "");
    // Every system has this name for its compiler.
    let config = "[[languages.cpp.environments]]\nCXX = \"c++\"\nCXXFLAGS = [\"-fwrapv\"]\n";
    write(project, "home/.verify-helper/config.toml", config);
    // GCC in Nix warns about the ignored result of `scanf`, which would be in the recording.
    for (name, number) in [("double", "long long"), ("double_int", "int")] {
        let code = format!(
            "// verification-helper: PROBLEM {url}\n#include <iostream>\n#include \"double.hpp\"\n\
             int main() {{\n    long long n;\n    std::cin >> n;\n    \
             std::cout << twice(({number})n) << '\\n';\n}}\n"
        );
        write(project, &format!("home/{name}.test.cpp"), &code);
    }
    let header = "template <class T> T twice(T x) { return x + x; }\n";
    write(project, "home/double.hpp", header);
}

fn samples(project: &Project, dir: &str, prefix: &str) {
    for (i, (input, output)) in (1..).zip(SAMPLES) {
        write(
            project,
            &format!("{dir}/{prefix}{i}.in"),
            &format!("{input}\n"),
        );
        write(
            project,
            &format!("{dir}/{prefix}{i}.out"),
            &format!("{output}\n"),
        );
    }
}

fn page(project: &Project, url: &str, content: &str) {
    let name = url.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    write(project, &format!("pages/{name}"), content);
}

fn pages(project: &Project) {
    let page = |url: &str, content: &str| page(project, url, content);
    page(
        CONTEST,
        "<title>AtCoder Beginner Contest 300 - AtCoder</title>",
    );
    let mut rows = String::new();
    for (label, title) in TITLES {
        let id = format!("abc300_{}", label.to_lowercase());
        let link = format!("<a href='/contests/abc300/tasks/{id}'>");
        write!(
            rows,
            "<tr><td>{link}{label}</a></td><td>{link}{title}</a></td></tr>"
        )
        .unwrap();
        let mut statement = String::new();
        for (i, (input, output)) in (1..).zip(SAMPLES) {
            for (kind, text) in [("Input", input), ("Output", output)] {
                write!(statement, "<h3>Sample {kind} {i}</h3><pre>{text}\n</pre>").unwrap();
            }
        }
        page(
            &format!("{CONTEST}/tasks/{id}"),
            &format!("<div id='task-statement'>{statement}</div>"),
        );
    }
    page(
        &format!("{CONTEST}/tasks"),
        &format!("<div id='main-div'><table><tbody>{rows}</tbody></table></div>"),
    );
    page("https://atcoder.jp/contests/abc001/submit", "");
    page(
        &format!("{CONTEST}/submissions/me"),
        "<table><tbody><tr><td><a href='/contests/abc300/tasks/abc300_a'>A - N-choice question</a></td>\
         <td><a href='/contests/abc300/submissions/me?f.Language=1'>C++23 (GCC 14.2.0)</a></td>\
         <td class='submission-score'>100</td><td><span class='label'>AC</span></td>\
         <td>1 ms</td><td>3520 KB</td></tr></tbody></table>",
    );
    page(
        "https://atcoder.jp/settings/fav",
        "<ul id='user-nav-tabs'><li><a href='/users/me'>Profile</a></li></ul>\
         <script>var favs = [\"alice\", \"bob\"];</script>",
    );
    page(&format!("{CONTEST}/standings/json"), &standings());
    page(
        "https://data.ac-predictor.com/contest-details.json",
        r#"[{"contestScreenName": "abc300", "contestType": "algorithm", "startTime": 1682769600,
            "ratedrange": [-10000, 1999]}]"#,
    );
    page(
        "https://data.ac-predictor.com/aperfs/abc300.json",
        r#"{"alice": 1500, "dave": 1300, "frank": 1100, "me": 900, "bob": 600, "victor": 200}"#,
    );
    page(
        "https://kenkoooo.com/atcoder/atcoder-api/v3/user/submissions",
        &history(),
    );
}

/// Returns standings where the later tasks take longer, and each user is slower than the last.
fn standings() -> String {
    let users = [
        "trudy", "carol", "alice", "dave", "erin", "frank", "grace", "heidi", "ivan", "judy", "me",
        "mallory", "niaj", "bob", "olivia", "peggy", "rupert", "sybil", "trent", "victor",
    ];
    let score = |points: i64, minutes: i64, penalty: i64| {
        serde_json::json!({
            "Score": points * 100, "Elapsed": minutes * 61_000_000_000, "Penalty": penalty,
        })
    };
    let rows = (1..).zip(users).map(|(rank, user)| {
        let mut results = serde_json::Map::new();
        let mut total = (0, 0, 0);
        for (i, (label, _)) in (1..).zip(TITLES) {
            let id = format!("abc300_{}", label.to_lowercase());
            if i == 3 && rank > 12 {
                if rank % 2 == 0 {
                    let failed = serde_json::json!({
                        "Score": 0, "Elapsed": 0, "Penalty": 0, "Failure": 2, "Pending": rank == 14,
                    });
                    results.insert(id, failed);
                }
                continue;
            }
            let minutes = i64::from(rank) * i;
            let penalty = i64::from(i == 2 && rank % 4 == 3);
            results.insert(id, score(100 * i, minutes, penalty));
            total = (total.0 + 100 * i, minutes, total.2 + penalty);
        }
        serde_json::json!({
            "Rank": rank, "UserScreenName": user, "IsRated": true,
            "Rating": (3000 - 200 * rank).max(0), "TaskResults": results,
            "TotalResult": score(total.0, total.1, total.2),
        })
    });
    let tasks = TITLES.map(|(label, _)| {
        let id = format!("abc300_{}", label.to_lowercase());
        serde_json::json!({"Assignment": label, "TaskScreenName": id})
    });
    serde_json::json!({
        "Fixed": false, "TaskInfo": tasks, "StandingsData": rows.collect::<Vec<_>>(),
    })
    .to_string()
}

fn history() -> String {
    let solved = [
        (14, "abc299", "a b c d"),
        (12, "arc160", "a"),
        (7, "abc300", "a b c d e"),
        (5, "abc200", "e f"),
        (1, "agc062", "a"),
        (0, "abc301", "a b c"),
    ];
    let mut submissions = vec![];
    for (days, contest, tasks) in solved {
        for task in tasks.split(' ') {
            submissions.push(serde_json::json!({
                "id": submissions.len(), "epoch_second": NOW - days * DAY,
                "problem_id": format!("{contest}_{task}"), "contest_id": contest, "result": "AC",
            }));
        }
    }
    serde_json::Value::from(submissions).to_string()
}

fn script(project: &Project, path: &str, code: &str) {
    write(project, path, &format!("#!/bin/sh\n{code}\n"));
    fs::set_permissions(project.path(path), fs::Permissions::from_mode(0o755)).unwrap();
}

fn write(project: &Project, path: &str, content: &str) {
    let path: PathBuf = project.path(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}
