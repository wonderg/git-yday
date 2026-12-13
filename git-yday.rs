use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{self, Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

const HELP: &str = "git-yday [ROOT] [--since DATE] [--author REGEX] [--depth N] [--jobs N]
Defaults: ROOT=., since=24 hours ago, depth=3, jobs=up to 8, all authors.
Pass the repository root or a folder of repositories. Local refs only, no fetch.";

struct Options {
    root: PathBuf,
    since: String,
    author: Option<String>,
    depth: usize,
    jobs: usize,
}

fn options() -> Result<Option<Options>, String> {
    let mut args = env::args_os().skip(1);
    let mut root = None;
    let mut o = Options {
        root: ".".into(),
        since: "24 hours ago".into(),
        author: None,
        depth: 3,
        jobs: thread::available_parallelism().map_or(1, |n| n.get().min(8)),
    };
    while let Some(arg) = args.next() {
        let flag = arg.to_string_lossy().into_owned();
        let mut value = || -> Result<String, String> {
            args.next()
                .and_then(|s| s.into_string().ok())
                .ok_or_else(|| format!("{flag} requires a value"))
        };
        match flag.as_str() {
            "-h" | "--help" => return Ok(None),
            "--since" => o.since = value()?,
            "--author" => o.author = Some(value()?),
            "--depth" => {
                o.depth = value()?
                    .parse()
                    .map_err(|_| "--depth must be a nonnegative integer")?;
            }
            "--jobs" => {
                o.jobs = value()?
                    .parse()
                    .map_err(|_| "--jobs must be an integer from 1 to 64")?;
                if !(1..=64).contains(&o.jobs) {
                    return Err("--jobs must be an integer from 1 to 64".into());
                }
            }
            _ if flag.starts_with('-') => return Err(format!("unknown option: {flag}")),
            _ if root.is_none() => root = Some(PathBuf::from(arg)),
            _ => return Err("only one search root is supported".into()),
        }
    }
    if let Some(root) = root {
        o.root = root;
    }
    Ok(Some(o))
}

fn discover(dir: &Path, remaining: usize, repos: &mut Vec<PathBuf>) -> io::Result<()> {
    // A linked worktree has a .git file rather than a .git directory.
    match fs::symlink_metadata(dir.join(".git")) {
        Ok(meta) if meta.is_dir() || meta.is_file() => {
            repos.push(dir.to_owned());
            return Ok(());
        }
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    if remaining > 0 {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if !entry.file_name().to_string_lossy().starts_with('.') && entry.file_type()?.is_dir()
            {
                discover(&entry.path(), remaining - 1, repos)?;
            }
        }
    }
    Ok(())
}

fn git_log(path: &Path, o: &Options) -> io::Result<Output> {
    let mut git = Command::new("git");
    git.current_dir(path)
        .env("GIT_NO_LAZY_FETCH", "1")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .args([
            "--no-pager",
            "log",
            "--all",
            "--no-merges",
            "--no-patch",
            "--no-color",
            "--no-decorate",
            "--no-notes",
            "--no-show-signature",
            "--format=%h %s",
        ])
        .arg(format!("--since={}", o.since));
    if let Some(author) = &o.author {
        git.arg(format!("--author={author}"));
    }
    git.output()
}

fn run(o: &Options) -> Result<bool, Box<dyn std::error::Error>> {
    let root = fs::canonicalize(&o.root)?;
    if !root.is_dir() {
        return Err("search root is not a directory".into());
    }
    let mut repos = Vec::new();
    discover(&root, o.depth, &mut repos)?;
    repos.sort_unstable();
    if repos.is_empty() {
        eprintln!("git-yday: no repositories under {}", root.display());
        return Ok(false);
    }

    let results = if o.jobs == 1 || repos.len() == 1 {
        repos
            .iter()
            .enumerate()
            .map(|(i, p)| (i, git_log(p, o)))
            .collect::<Vec<_>>()
    } else {
        let next = AtomicUsize::new(0);
        thread::scope(|scope| {
            let workers: Vec<_> = (0..o.jobs.min(repos.len()))
                .map(|_| {
                    scope.spawn(|| {
                        let mut done = Vec::new();
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(p) = repos.get(i) else { break };
                            done.push((i, git_log(p, o)));
                        }
                        done
                    })
                })
                .collect();
            let mut done: Vec<_> = workers
                .into_iter()
                .flat_map(|w| w.join().unwrap())
                .collect();
            done.sort_unstable_by_key(|(i, _)| *i);
            done
        })
    };

    let mut failed = false;
    let mut stdout = io::stdout().lock();
    for (i, result) in results {
        let path = &repos[i];
        match result {
            Ok(output) if output.status.success() && !output.stdout.is_empty() => {
                writeln!(stdout, "{}", path.display())?;
                for line in String::from_utf8_lossy(&output.stdout).lines() {
                    let clean: String = line
                        .chars()
                        .map(|c| {
                            if c.is_control() && c != '\t' {
                                '\u{fffd}'
                            } else {
                                c
                            }
                        })
                        .collect();
                    writeln!(stdout, "  {clean}")?;
                }
            }
            Ok(output) if output.status.success() => {}
            Ok(output) => {
                failed = true;
                eprintln!(
                    "git-yday: {}: {}",
                    path.display(),
                    String::from_utf8_lossy(&output.stderr).trim_end()
                );
            }
            Err(e) => {
                failed = true;
                eprintln!("git-yday: {}: {e}", path.display());
            }
        }
    }
    stdout.flush()?;
    Ok(failed)
}

fn main() {
    match options() {
        Ok(None) => println!("{HELP}"),
        Ok(Some(o)) => match run(&o) {
            Ok(false) => {}
            Ok(true) => process::exit(1),
            Err(e)
                if e.downcast_ref::<io::Error>()
                    .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) => {}
            Err(e) => {
                eprintln!("git-yday: {e}");
                process::exit(1);
            }
        },
        Err(e) => {
            eprintln!("git-yday: {e}\n{HELP}");
            process::exit(2);
        }
    }
}
