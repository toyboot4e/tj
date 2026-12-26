//! Tests that need more than a C++ compiler and Rust. Run them with `just test-system`.

use crate::project::Project;

/// Doubles a number in each language that is run by default and installed on the machines of CI.
#[test]
#[ignore = "needs compilers and interpreters"]
fn languages() {
    let sources = [
        (
            "py",
            "# {}\nfrom lib.double import double\nprint(double(int(input())))\n",
        ),
        ("rb", "# {}\nputs gets.to_i * 2\n"),
        (
            "go",
            "// {}\npackage main\n\nimport \"fmt\"\n\n\
             func main() {\n\tvar x int\n\tfmt.Scan(&x)\n\tfmt.Println(x * 2)\n}\n",
        ),
        (
            "java",
            "// {}\nclass Main {\n    public static void main(String[] args) {\n        \
             System.out.println(new java.util.Scanner(System.in).nextInt() * 2);\n    }\n}\n",
        ),
    ];
    for (extension, source) in sources {
        let project = Project::new(&[("lib/double.py", "def double(x):\n    return x * 2\n")]);
        let attribute = format!("verification-helper: PROBLEM {}", project.cache_problem());
        let name = format!("double.test.{extension}");
        project.write(&name, &source.replace("{}", &attribute));
        project.succeed(&["verify", &name]);
    }
}

#[test]
#[ignore = "needs a compiler"]
fn java_packages() {
    let project = Project::new(&[(
        "lib/Double.java",
        "package lib;\n\npublic class Double {\n    public static int of(int x) {\n        \
         return x * 2;\n    }\n}\n",
    )]);
    let url = project.cache_problem();
    project.write(
        "test/Double_test.java",
        &format!(
            "// verification-helper: PROBLEM {url}\npackage test;\n\nclass Double_test {{\n    \
             public static void main(String[] args) {{\n        int x = new \
             java.util.Scanner(System.in).nextInt();\n        \
             System.out.println(lib.Double.of(x));\n    }}\n}}\n"
        ),
    );
    project.succeed(&["verify"]);
    assert!(!project.work().join("lib/Double.class").exists());
}

#[test]
#[ignore = "clones the repository of Library Checker"]
fn library_checker() {
    let project = Project::new(&[]);
    let url = "https://judge.yosupo.jp/problem/aplusb";
    project.succeed(&["download", "--system", url]);
    project.succeed(&["test", "-c", "stub add"]);
    // The checker is used without being asked for.
    project.fail(&["test", "-c", "stub print 0"]);
}

/// Copies code to the real clipboard, which Linux lacks without a desktop.
#[cfg(any(windows, target_os = "macos"))]
#[test]
#[ignore = "overwrites the clipboard"]
fn clipboard() {
    let code = "// こんにちは \"quoted\"\nint main() {}\n";
    let project = Project::new(&[("main.cpp", code)]);
    let url = "https://judge.yosupo.jp/problem/aplusb";
    let output = project
        .command_in(&project.work(), &["submit", "main.cpp", "-u", url])
        .env("BROWSER", "")
        .output()
        .unwrap();
    assert!(output.status.success());

    let paste = if cfg!(windows) {
        let script = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; Get-Clipboard -Raw";
        std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", script])
            .output()
    } else {
        std::process::Command::new("pbpaste")
            .env("LANG", "en_US.UTF-8")
            .output()
    };
    let pasted = String::from_utf8(paste.unwrap().stdout).unwrap();
    assert_eq!(
        pasted.trim_start_matches('\u{feff}').trim_end(),
        code.trim_end()
    );
}
