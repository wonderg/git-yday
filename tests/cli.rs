use std::{fs, path::Path, process::Command};
fn call(dir: &Path, bin: &str, args: &[&str], code: i32) -> String {
    let out = Command::new(bin)
        .current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("XDG_CONFIG_HOME", dir.join(".settings"))
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(code),
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
fn git(p: &Path, args: &[&str]) {
    call(p, "git", args, 0);
}
fn cli(p: &Path, args: &[&str]) -> String {
    call(p, env!("CARGO_BIN_EXE_git-yday"), args, 0)
}
fn repo(p: &Path) {
    fs::create_dir_all(p).unwrap();
    git(p, &["init", "-q", "-b", "main"]);
    git(p, &["config", "user.name", "Mia"]);
    git(p, &["config", "user.email", "mia@example.org"]);
    fs::write(p.join("notes"), "first").unwrap();
    git(p, &["add", "notes"]);
    git(p, &["commit", "-qm", "first"]);
    git(
        p,
        &[
            "commit",
            "-qm",
            "second",
            "--allow-empty",
            "--author=Sam <sam@example.org>",
        ],
    );
}
#[test]
fn filters() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    repo(p);
    let s = cli(p, &[]);
    assert!(s.contains("first") && !s.contains(" - second ("));
    git(p, &["checkout", "-qb", "side"]);
    git(p, &["commit", "-qm", "third", "--allow-empty"]);
    assert!(cli(p, &["-a", "all"]).contains("third"));
    let s = cli(
        p,
        &[
            "-b", "main", "-a", "Sam", "-D", "iso", "-R", "-d", "2", "-u", "0", "-g",
        ],
    );
    assert!(s.contains(" - second (") && s.contains("gpg: N") && !s.contains("third"));
    assert!(cli(p, &["-s", "-A", "2099-01-01"]).is_empty());
    assert!(cli(p, &["-s", "-B", "2000-01-01"]).is_empty());
    assert!(cli(p, &["-c", "-f"]).contains("notes"));
    fs::create_dir(p.join("sub")).unwrap();
    assert!(cli(&p.join("sub"), &[]).contains("first"));
}
#[test]
fn discovery() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    repo(&p.join("team/my repo"));
    repo(&p.join("another"));
    repo(&p.join("another/nested"));
    repo(&p.join(".hidden"));
    git(
        &p.join("another"),
        &["worktree", "add", "-q", "--detach", "../linked"],
    );
    let s = cli(p, &["--format", "compact"]);
    assert_eq!(s, cli(p, &["-j", "1", "--format", "compact"]));
    assert_eq!(s.matches("first").count(), 3);
    assert!(!cli(p, &["-m", "1"]).contains("my repo"));
    assert!(cli(p, &["-F"]).contains("nested"));
    fs::write(p.join(".git-standup-whitelist"), "team/my repo\n").unwrap();
    assert_eq!(cli(p, &[]).matches("first").count(), 1);
}
#[cfg(unix)]
#[test]
fn symlink_loop() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    repo(&p.join(".other"));
    symlink(p.join(".other"), p.join("alias")).unwrap();
    symlink(p, p.join("loop")).unwrap();
    assert!(cli(p, &[]).is_empty());
    assert_eq!(cli(p, &["-L"]).matches("first").count(), 1);
}
#[test]
fn reports() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    repo(p);
    fs::write(
        p.join("settings.toml"),
        "author='all'\nformat='json'\nstat=true",
    )
    .unwrap();
    let s = cli(p, &["--config", "settings.toml"]);
    let j: serde_json::Value = serde_json::from_str(&s).unwrap();
    let commits = j[0]["commits"].as_array().unwrap();
    assert_eq!(commits.len(), 2);
    assert!(commits[1]["stat"].as_str().unwrap().contains("notes"));
    cli(
        p,
        &[
            "--config",
            "settings.toml",
            "--format",
            "markdown",
            "-o",
            "report.md",
        ],
    );
    assert!(fs::read_to_string(p.join("report.md"))
        .unwrap()
        .starts_with("## "));
    cli(p, &["-r"]);
    assert!(fs::read_to_string(p.join("git-standup-report.txt"))
        .unwrap()
        .contains("first"));
    assert!(cli(p, &["--completions", "bash"]).contains("git-yday"));
    for n in ["0", "65", "abc"] {
        call(p, env!("CARGO_BIN_EXE_git-yday"), &["-j", n], 2);
    }
}
#[test]
fn partial_failures() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    repo(&p.join("ok"));
    fs::create_dir(p.join("bad")).unwrap();
    fs::write(p.join("bad/.git"), "invalid").unwrap();
    let bin = env!("CARGO_BIN_EXE_git-yday");
    assert!(call(p, bin, &[], 1).contains("first"));
    fs::write(p.join("report"), "keep").unwrap();
    call(p, bin, &["-o", "report"], 1);
    assert_eq!(fs::read_to_string(p.join("report")).unwrap(), "keep");
}
