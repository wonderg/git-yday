//! Real CLI launches, with isolated configuration and synthetic Git identities.
use git2::{Repository, Signature, Time};
use std::{path::Path, process::Command, time::Instant};

fn fixture(p: &Path, n: usize) {
    let now = chrono::Utc::now().timestamp();
    for i in 0..n {
        let r = Repository::init(p.join(format!("project-{i}"))).unwrap();
        let name = if i % 2 == 0 { "Mia" } else { "Sam" };
        r.config().unwrap().set_str("user.name", name).unwrap();
        let tree = r
            .find_tree(r.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let commit = |who: &str, age: i64, subject: &str| {
            let sig =
                Signature::new(who, "sample@example.invalid", &Time::new(now - age, 0)).unwrap();
            let head = r.head().ok().and_then(|h| h.peel_to_commit().ok());
            let parents: Vec<_> = head.iter().collect();
            r.commit(
                Some("HEAD"),
                &sig,
                &sig,
                &format!("{i}: {subject}"),
                &tree,
                &parents,
            )
            .unwrap()
        };
        commit(name, 604800, "old");
        if i % 5 < 2 {
            commit("Pat", 5000, "other");
        }
        if i % 5 == 0 {
            commit(name, 3600, "recent");
            r.branch("topic", &r.head().unwrap().peel_to_commit().unwrap(), false)
                .unwrap();
            r.set_head("refs/heads/topic").unwrap();
            commit(name, 3500, "topic");
        }
    }
}
fn run(c: &mut Command) -> (Vec<String>, f64) {
    let start = Instant::now();
    let out = c.output().expect("launch CLI");
    let ms = start.elapsed().as_secs_f64() * 1000.;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut ids = vec![];
    for repo in rows.as_array().unwrap() {
        for c in repo["commits"].as_array().unwrap() {
            ids.push(format!("{} {} {}", repo["path"], c["hash"], c["subject"]));
        }
    }
    ids.sort();
    (ids, ms)
}
fn main() {
    let sizes: Vec<usize> = std::env::args()
        .skip(1)
        .filter(|s| s != "--bench")
        .map(|s| s.parse().unwrap())
        .collect();
    println!(
        "{} {} · {}9-run median wall time in ms · two days · per-repo identity · JSON",
        std::env::consts::OS,
        std::env::consts::ARCH,
        String::from_utf8(
            Command::new("git")
                .arg("--version")
                .output()
                .unwrap()
                .stdout
        )
        .unwrap()
    );
    println!("repos   Git log    native   cache hit   cache fill (single)");
    for n in if sizes.is_empty() {
        vec![1, 25, 100, 500]
    } else {
        sizes
    } {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("workspace");
        fixture(&root, n);
        let mut cmds = [vec![], vec!["--native"], vec!["--cache"]].map(|options| {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_git-yday"));
            for (key, _) in std::env::vars_os() {
                if key.to_string_lossy().starts_with("GIT_") {
                    cmd.env_remove(key);
                }
            }
            cmd.current_dir(&root)
                .env("XDG_CACHE_HOME", temp.path().join("cache"))
                .env(
                    "GIT_CONFIG_GLOBAL",
                    if cfg!(windows) { "NUL" } else { "/dev/null" },
                )
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .args(["--no-config", "-D", "unix", "-d", "2", "--format", "json"])
                .args(options);
            cmd
        });
        let (expected, _) = run(&mut cmds[0]);
        assert_eq!(expected.len(), 2 * n.div_ceil(5));
        assert!(expected
            .iter()
            .all(|s| s.contains("recent") || s.contains("topic")));
        assert_eq!(run(&mut cmds[1]).0, expected);
        let (ids, fill) = run(&mut cmds[2]);
        assert_eq!(ids, expected);
        let mut times = [vec![], vec![], vec![]];
        for i in 0..9 {
            for k in 0..3 {
                let j = (i + k) % 3;
                let (ids, ms) = run(&mut cmds[j]);
                assert_eq!(ids, expected);
                times[j].push(ms);
            }
        }
        let [a, b, c] = times.map(|mut t| {
            t.sort_by(f64::total_cmp);
            t[4]
        });
        println!("{n:5} {a:9.2} {b:9.2} {c:11.2} {fill:16.2}");
    }
}
