use std::{
    io::{BufRead as _, BufReader, Write as _},
    net::TcpStream,
    path::PathBuf,
    process::Stdio,
};

use crate::project::{Project, stderr};

const PROJECT: &str = r#"{"contest": {"id": "abc300", "title": "ABC 300", "url": "u"}, "tasks": [
    {"id": "abc300_a", "label": "A", "title": "Choice", "url": "ua", "directory": {"path": "a"}},
    {"id": "abc300_b", "label": "B", "title": "Map", "url": "ub"}]}"#;

#[test]
fn shows_current_contest() {
    let project = Project::new(&[("contest.acc.json", PROJECT), ("a/tests/x.in", "")]);
    assert_eq!(project.succeed(&["contest"]), "abc300\tABC 300\tu\n");
    assert_eq!(project.succeed(&["tasks"]).lines().count(), 2);
    let output = project
        .command_in(&project.work().join("a/tests"), &["task"])
        .output()
        .unwrap();
    assert_eq!(output.stdout, b"abc300_a\tA\tChoice\tua\n");
    project.fail(&["task"]);
    let output = project
        .command_in(&project.work().join("a/tests"), &["contest"])
        .output()
        .unwrap();
    assert_eq!(output.stdout, b"abc300\tABC 300\tu\n");
}

/// Adds tasks of Codeforces, which needs no network.
#[test]
fn adds_tasks() {
    let contest = r#"{"contest": {"id": "1900", "title": "Round",
        "url": "https://codeforces.com/contest/1900"}, "tasks": [
        {"id": "1900A", "label": "A", "title": "One",
         "url": "https://codeforces.com/contest/1900/problem/A"}]}"#;
    let create = || Project::new(&[("contest.acc.json", contest)]);
    let add = |project: &Project, args: &[&str]| {
        let output = project.run(&[&["add", "--choice", "all"], args].concat());
        assert!(output.status.success(), "{}", stderr(&output));
        stderr(&output)
    };

    let project = create();
    let message = add(&project, &[]);
    assert!(message.contains("run `tj listen`"), "{message}");
    assert!(!message.contains("warning"), "{message}");
    assert!(project.work().join("a").is_dir());
    let saved = project.read("contest.acc.json");
    assert!(saved.contains(r#""testdir": "tests""#), "{saved}");

    let project = create();
    let message = add(&project, &["--no-tests"]);
    assert!(!message.contains("run `tj listen`"), "{message}");
    assert!(!project.read("contest.acc.json").contains(r#""tests""#));

    let project = create();
    project.write("a/x", "");
    let message = project.fail(&["add", "--choice", "all"]);
    assert!(message.contains("already exists"), "{message}");
    add(&project, &["--force"]);

    Project::new(&[]).fail(&["add"]);
}

#[test]
fn chooses_tasks() {
    let task = |id: &str, directory: &str| {
        format!(
            r#"{{"id": "1900{id}", "label": "{id}", "title": "{id}",
                "url": "https://codeforces.com/contest/1900/problem/{id}"{directory}}}"#
        )
    };
    let tasks = [
        task("A", r#", "directory": {"path": "a"}"#),
        task("B", ""),
        task("C", ""),
    ];
    let contest = format!(
        r#"{{"contest": {{"id": "1900", "title": "Round",
            "url": "https://codeforces.com/contest/1900"}}, "tasks": [{}]}}"#,
        tasks.join(", ")
    );
    for (args, expected) in [
        (&["all"][..], &["b", "c"][..]),
        (&["all", "--force"], &["a", "b", "c"]),
        (&["rest", "--force"], &["b", "c"]),
        (&["next"], &["b"]),
        (&["none", "--force"], &[]),
    ] {
        let project = Project::new(&[("contest.acc.json", &contest)]);
        project.succeed(&[&["add", "--choice"], args].concat());
        let is_added = |name: &&str| project.work().join(name).is_dir();
        let added: Vec<_> = ["a", "b", "c"].into_iter().filter(is_added).collect();
        assert_eq!(added, expected, "{args:?}");
    }
}

#[test]
fn finds_tasks_by_id_or_label() {
    let project = Project::new(&[]);
    let standings = r#"{"status": "OK", "result": {"contest": {"id": 1900, "name": "Round"},
        "problems": [{"index": "A", "name": "One"}, {"index": "B", "name": "Two"}],
        "rows": []}}"#;
    let page = ("https://codeforces.com/api/contest.standings", standings);
    let find = |id: &str| {
        let mut command = project.offline(&["task", "1900", id], &[page]);
        command.output().unwrap()
    };
    let expected = "1900B\tB\tTwo\thttps://codeforces.com/contest/1900/problem/B\n";
    for id in ["B", "1900B"] {
        assert_eq!(String::from_utf8(find(id).stdout).unwrap(), expected);
    }
    let output = find("C");
    assert!(!output.status.success());
    assert!(stderr(&output).contains("task C not found"), "{output:?}");
}

#[test]
fn adds_tasks_without_samples() {
    let contest = r#"{"contest": {"id": "abc300", "title": "ABC 300",
        "url": "https://atcoder.jp/contests/abc300"}, "tasks": [
        {"id": "abc300_a", "label": "A", "title": "One",
         "url": "https://atcoder.jp/contests/abc300/tasks/abc300_a"}]}"#;
    let project = Project::new(&[("contest.acc.json", contest)]);
    let mut add = project.offline(&["add", "--choice", "all"], &[]);
    let output = add.output().unwrap();
    let message = stderr(&output);
    assert!(output.status.success(), "{message}");
    assert!(message.contains("warning: abc300_a: "), "{message}");
    assert!(project.work().join("a").is_dir());
}

#[test]
fn chooses_template() {
    let project = Project::new(&[("contest.acc.json", PROJECT)]);
    let add = ["add", "--choice", "none"];
    project.succeed(&add);
    project.fail(&[&add[..], &["--template", "missing"]].concat());
    project.write("../home/.config/tj/config.toml", "template = 'missing'\n");
    project.fail(&add);
    project.succeed(&[&add[..], &["--no-template"]].concat());
    project.succeed(&[&add[..], &["--template", ""]].concat());
}

#[test]
fn reports_broken_files_of_user() {
    let project = Project::new(&[("contest.acc.json", PROJECT)]);
    project.write("../home/.config/tj/config.toml", "unknown = 1\n");
    let message = project.fail(&["add", "--choice", "none"]);
    assert!(message.contains("failed to parse"), "{message}");
    project.write("../home/.local/share/tj/session.json", "{");
    let message = project.fail(&["contest"]);
    assert!(message.contains("failed to parse"), "{message}");
}

#[test]
fn shows_urls_offline() {
    let project = Project::new(&[]);
    assert_eq!(
        project.succeed(&["url", "abc300", "abc300_a"]),
        "https://atcoder.jp/contests/abc300/tasks/abc300_a\n"
    );
    assert_eq!(
        project.succeed(&["url", "abc300"]),
        "https://atcoder.jp/contests/abc300\n"
    );
    assert_eq!(
        project.succeed(&["url", "1900", "A"]),
        "https://codeforces.com/contest/1900/problem/A\n"
    );
    project.fail(&["url", "../x"]);
    project.fail(&["url", "abc300", "../x"]);
    project.fail(&["format", "{ContestID}", "../x"]);
}

#[test]
fn lists_templates() {
    let project = Project::new(&[]);
    assert_eq!(project.succeed(&["templates"]), "");
    let dir = project.succeed(&["config-dir"]);
    let template = std::path::Path::new(dir.trim()).join("templates/cpp");
    std::fs::create_dir_all(&template).unwrap();
    std::fs::write(template.join("template.json"), "{}").unwrap();
    assert_eq!(project.succeed(&["templates"]), "cpp\n");
}

#[test]
fn rejects_malformed_credentials() {
    let project = Project::new(&[]);
    let stderr = project.fail(&["login"]);
    assert!(stderr.contains("nothing is given"), "{stderr}");
    assert!(!project.path("home/.local").exists());
}

#[test]
fn saves_only_working_credentials() {
    let project = Project::new(&[("key", "secret\n")]);
    let login = |pages: &[(&str, &str)]| {
        let key = std::fs::File::open(project.work().join("key")).unwrap();
        let mut command = project.offline(&["login", "yukicoder"], pages);
        command.stdin(key).output().unwrap()
    };
    let session = project.path("home/.local/share/tj/session.json");
    let output = login(&[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("rejected"), "{}", stderr(&output));
    assert!(!session.exists());

    let page = [("https://yukicoder.me/api/v1/authUser", "")];
    for status in ["💡 yukicoder: not logged in\n", "✅ yukicoder: logged in\n"] {
        let output = login(&page);
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(stderr(&output).starts_with(status), "{}", stderr(&output));
    }
    let saved = std::fs::read_to_string(&session).unwrap();
    assert!(saved.contains("secret"), "{saved}");

    // A login that fails keeps the last one.
    std::fs::remove_dir_all(project.path("pages")).unwrap();
    project.write("key", "wrong\n");
    let output = login(&[]);
    assert!(!output.status.success());
    let status = "💡 yukicoder: not logged in\n";
    assert!(stderr(&output).starts_with(status), "{}", stderr(&output));
    assert_eq!(std::fs::read_to_string(&session).unwrap(), saved);
}

const SHAREOJ_ME: (&str, &str) = ("https://api.share-oj.net/auth/me", "{}");
const SHAREOJ_TOKENS: &str = r#"{"access_token": "new", "expires_in": 3600"#;

#[test]
fn shareoj_saves_tokens_instead_of_the_password() {
    let project = Project::new(&[("account", "me@example.com\n pass word\n")]);
    let login = |pages: &[(&str, &str)]| {
        let account = std::fs::File::open(project.work().join("account")).unwrap();
        let mut command = project.offline(&["login", "shareoj"], pages);
        command.stdin(account).output().unwrap()
    };
    let session = project.path("home/.local/share/tj/session.json");
    let tokens = format!(r#"{SHAREOJ_TOKENS}, "refresh_token": "refresh"}}"#);
    let page = ("https://api.share-oj.net/auth/login", &*tokens);
    let output = login(&[page]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("rejected"), "{}", stderr(&output));
    assert!(!session.exists());

    let output = login(&[page, SHAREOJ_ME]);
    assert!(output.status.success(), "{}", stderr(&output));
    let saved = std::fs::read_to_string(&session).unwrap();
    assert!(saved.contains(r#""access": "new""#), "{saved}");
    assert!(saved.contains(r#""refresh": "refresh""#), "{saved}");
    assert!(!saved.contains("pass") && !saved.contains("me@"), "{saved}");
}

#[test]
fn shareoj_logs_in_with_google() {
    let project = Project::new(&[]);
    let tokens = format!(r#"{SHAREOJ_TOKENS}, "refresh_token": "refresh"}}"#);
    let exchange = "https://www.share-oj.net/api/auth/cli/exchange";
    let mut login = project
        .offline(
            &["login", "shareoj", "--google"],
            &[(exchange, &*tokens), SHAREOJ_ME],
        )
        .env("BROWSER", "")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(login.stderr.take().unwrap()).lines();
    let url = lines
        .find_map(|line| Some(line.unwrap().split_once("/auth/google?")?.1.to_owned()))
        .unwrap();
    let parameter = |name: &str| {
        let mut pairs = url.split('&').filter_map(|pair| pair.split_once('='));
        pairs.find(|(key, _)| *key == name).unwrap().1
    };
    let mut stream = TcpStream::connect(format!("127.0.0.1:{}", parameter("cli_port"))).unwrap();
    let state = parameter("cli_state");
    write!(
        stream,
        "GET /callback?state={state}&ticket=t HTTP/1.1\r\n\r\n"
    )
    .unwrap();
    let rest: Vec<_> = lines.map(Result::unwrap).collect();
    assert!(login.wait().unwrap().success(), "{rest:?}");
    let saved = project.path("home/.local/share/tj/session.json");
    let saved = std::fs::read_to_string(saved).unwrap();
    assert!(saved.contains(r#""access": "new""#), "{saved}");

    let message = project.fail(&["login", "--google"]);
    assert!(message.contains("only for shareoj"), "{message}");
}

#[test]
fn shareoj_renews_expired_tokens() {
    let project = Project::new(&[]);
    let path = project.path("home/.local/share/tj/session.json");
    let saved = r#"{"atcoder": null, "yukicoder": "y",
        "shareoj": {"access": "old", "refresh": "r", "expires_at": 0}}"#;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, saved).unwrap();
    let tokens = format!("{SHAREOJ_TOKENS}}}");
    let pages = [
        ("https://api.share-oj.net/auth/refresh", &*tokens),
        SHAREOJ_ME,
        // The other judges are asked too.
        ("https://atcoder.jp/contests/abc001/submit", ""),
    ];
    let output = project.offline(&["session"], &pages).output().unwrap();
    let stdout = String::from_utf8(output.stdout.clone()).unwrap();
    assert!(stdout.contains("✅ shareoj: logged in\n"), "{output:?}");
    let saved = std::fs::read_to_string(&path).unwrap();
    for field in [
        r#""access": "new""#,
        r#""refresh": "r""#,
        r#""yukicoder": "y""#,
    ] {
        assert!(saved.contains(field), "{saved}");
    }
}

#[test]
fn login_sends_no_request_without_credentials() {
    let project = Project::new(&[]);
    // The judge would seem to know the user.
    let pages = [("https://atcoder.jp/contests/abc001/submit", "")];
    let output = project.offline(&["login"], &pages).output().unwrap();
    let stderr = stderr(&output);
    assert!(
        stderr.starts_with("💡 atcoder: not logged in\n"),
        "{stderr}"
    );
    assert!(stderr.contains("nothing is given"), "{stderr}");
}

#[test]
fn logs_out_of_each_service() {
    let project = Project::new(&[]);
    let path = project.path("home/.local/share/tj/session.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, r#"{"atcoder": "a", "yukicoder": "y"}"#).unwrap();
    let read = || std::fs::read_to_string(&path).unwrap();
    project.succeed(&["logout", "atcoder"]);
    assert!(read().contains(r#""atcoder": null"#) && read().contains(r#""yukicoder": "y""#));
    project.succeed(&["logout"]);
    assert!(read().contains(r#""yukicoder": null"#));
}

#[test]
fn config_dir_follows_absolute_xdg_paths() {
    let project = Project::new(&[]);
    let config_dir = |value: &str| {
        let output = project
            .command_in(&project.work(), &["config-dir"])
            .env("XDG_CONFIG_HOME", value)
            .output()
            .unwrap();
        PathBuf::from(String::from_utf8(output.stdout).unwrap().trim_end())
    };
    let xdg = project.path("xdg");
    assert_eq!(config_dir(xdg.to_str().unwrap()), xdg.join("tj"));
    assert!(config_dir("relative").ends_with("home/.config/tj"));
}

#[test]
fn results_tell_the_task() {
    let project = Project::new(&[("contest.acc.json", PROJECT), ("a/tests/x.in", "")]);
    let test = |dir: &str| {
        let args = ["test", "-d", "tests", "-c", "stub print 1"];
        let dir = project.work().join(dir);
        stderr(&project.command_in(&dir, &args).output().unwrap())
    };
    let output = test("a");
    assert!(output.contains(" MB · abc300 A"), "{output}");
    project.write("other/tests/x.in", "");
    let output = test("other");
    assert!(output.contains(" MB · stub print 1"), "{output}");
}
