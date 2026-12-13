//! Run with cargo bench --bench compare -- /path/to/git-standup [runs] [sizes...]
use std::{
    path::Path,
    process::Command,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
fn command(bin: &str, root: &Path) -> Command {
    let mut c = Command::new(bin);
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            c.env_remove(key);
        }
    }
    c.current_dir(root)
        .env("TZ", "UTC")
        .env("LC_ALL", "C")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env_remove("BASH_ENV");
    c
}
fn run(c: &mut Command) -> String {
    let o = c.output().expect("launch command");
    assert!(
        o.status.success(),
        "{c:?} {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}
fn main() {
    let mut args = std::env::args().skip(1).filter(|s| s != "--bench");
    let Some(path) = args.next() else { return };
    let original = Path::new(&path).canonicalize().unwrap();
    let runs: usize = args.next().map(|n| n.parse().unwrap()).unwrap_or(9);
    assert!(runs > 0 && runs % 2 == 1, "choose a positive odd run count");
    let mut sizes: Vec<usize> = args.map(|s| s.parse().unwrap()).collect();
    if sizes.is_empty() {
        sizes = vec![1, 25, 100]
    }
    println!(
        "{} {} | {}Median of {runs} warm runs, milliseconds",
        std::env::consts::OS,
        std::env::consts::ARCH,
        run(Command::new("git").arg("--version"))
    );
    println!("repos  git-standup  git-yday-1  git-yday-8  speedup");
    for n in sizes {
        assert!(n > 0);
        let tmp = tempfile::tempdir().unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let mut expected = vec![];
        for i in 0..n {
            let repo = tmp.path().join(format!("repo-{i}"));
            std::fs::create_dir(&repo).unwrap();
            let git = || command("git", &repo);
            run(git().args(["init", "-q"]));
            run(git().args(["config", "user.name", "Benchmark Author"]));
            run(git().args(["config", "user.email", "bench@example.invalid"]));
            for j in 0..3 {
                let subject = format!("fixture_{i}_{j}");
                let stamp = format!("@{} +0000", now - if j == 0 { 7 * 86400 } else { 3600 - j });
                run(git()
                    .args(["commit", "-q", "--allow-empty", "-m", &subject])
                    .env("GIT_AUTHOR_DATE", &stamp)
                    .env("GIT_COMMITTER_DATE", &stamp));
                if j > 0 {
                    expected.push(subject);
                }
            }
        }
        expected.sort();
        let cwd = if n == 1 {
            tmp.path().join("repo-0")
        } else {
            tmp.path().to_owned()
        };
        let mut bash = command("bash", &cwd);
        bash.arg(&original)
            .args(["-a", "all", "-d", "2", "-m", "3"]);
        let rust = |jobs: &str| {
            let mut c = command(env!("CARGO_BIN_EXE_git-yday"), &cwd);
            c.args(["--no-config", "-a", "all", "-d", "2", "-m", "3", "-j", jobs]);
            c
        };
        let mut commands = [bash, rust("1"), rust("8")];
        for c in &mut commands {
            let out = run(c);
            let mut actual: Vec<_> = out
                .split_whitespace()
                .filter(|s| s.starts_with("fixture_"))
                .collect();
            actual.sort();
            assert_eq!(actual, expected, "fixture mismatch for {c:?}");
        }
        let mut times = [vec![], vec![], vec![]];
        for r in 0..runs {
            for k in 0..3 {
                let i = (r + k) % 3;
                let start = Instant::now();
                run(&mut commands[i]);
                times[i].push(start.elapsed());
            }
        }
        let [a, b, c] = times.map(|mut v| {
            v.sort();
            v[runs / 2].as_secs_f64() * 1000.
        });
        println!("{n:5} {a:12.2} {b:11.2} {c:11.2} {:7.2}x", a / c);
    }
}
