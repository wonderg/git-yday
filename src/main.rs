mod dashboard;
mod integrations;
mod options;
mod providers;
mod report;
mod scan;
mod store;
use anyhow::{bail, Context, Result};
use options::{Args, Format};
use scan::Repo;
use std::{collections::HashSet, time::Instant};
use std::{
    io::{self, IsTerminal, Write},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

fn clean(s: &str, md: bool) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_control() {
            out.push(' ');
            continue;
        }
        if md && c.is_ascii_punctuation() {
            out.push('\\')
        }
        out.push(c);
    }
    out
}
fn plain(w: &mut impl Write, repos: &[Repo], a: &Args, tty: bool) -> Result<()> {
    let fmt = a.format.unwrap_or(Format::Text);
    if fmt == Format::Json {
        serde_json::to_writer_pretty(&mut *w, repos)?;
        writeln!(w)?;
        return Ok(());
    }
    let md = fmt == Format::Markdown;
    let color = tty && !a.no_color && std::env::var_os("NO_COLOR").is_none() && fmt == Format::Text;
    let paint = |s: &str, code: &str| {
        if color {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_owned()
        }
    };
    for repo in repos {
        let path = if a.copy || md || matches!(fmt, Format::Html | Format::Slack | Format::Discord)
        {
            clean(&scan::label(repo), md)
        } else {
            clean(&repo.path, false)
        };
        if md {
            writeln!(w, "## {path}\n")?
        } else {
            writeln!(w, "{}", paint(&path, "1;33"))?
        }
        if repo.commits.is_empty() {
            writeln!(w, "  No commits found during this period.")?
        }
        for c in &repo.commits {
            let author = clean(&c.author, md);
            let date = clean(&c.date, md);
            let subject = clean(&c.subject, md);
            match fmt {
                Format::Compact => write!(w, "  {} {subject}", c.short)?,
                Format::Markdown => write!(w, "- `{}` {subject} — {author} ({date})", c.short)?,
                _ => write!(
                    w,
                    "  {} - {subject} ({}) <{}>",
                    paint(&c.short, "31"),
                    paint(&date, "32"),
                    paint(&author, "1;34")
                )?,
            }
            if let Some(sig) = &c.signature {
                write!(w, " gpg: {}", clean(sig, md))?
            }
            writeln!(w)?;
            if let Some(stats) = &c.stat {
                if md {
                    writeln!(w)?
                }
                for line in stats.lines() {
                    writeln!(w, "      {}", clean(line, false))?
                }
                if md {
                    writeln!(w)?
                }
            }
        }
        if md {
            writeln!(w)?
        }
    }
    Ok(())
}
fn run(a: &Args) -> Result<bool> {
    let started = Instant::now();
    if a.stream
        && (a.mode != "log"
            || a.mark
            || a.github
            || a.copy
            || a.output.is_some()
            || a.report
            || a.template.is_some()
            || !matches!(a.format, None | Some(Format::Text | Format::Compact)))
    {
        bail!("--stream requires plain or compact terminal output")
    }
    if a.format == Some(Format::Json) && (a.copy || a.template.is_some()) {
        bail!("use --output for raw JSON, which includes full paths")
    }
    let paths = scan::discover(a)?;
    let discovery = started.elapsed();
    let cache = store::Store::new(a, &paths)?;
    let jobs = a
        .jobs
        .unwrap_or_else(|| {
            let cpus = thread::available_parallelism().map_or(1, usize::from);
            let limit = if a.github || a.fetch {
                4
            } else if paths.len() >= 24 {
                16
            } else {
                8
            };
            (cpus + cpus / 2).min(limit)
        })
        .min(paths.len());
    let next = AtomicUsize::new(0);
    let mut results = vec![];
    let tty = io::stdout().is_terminal();
    let mut first = None;
    let (mut hits, mut native) = (0, 0);
    let mut failed = false;
    thread::scope(|s| -> Result<()> {
        let (tx, rx) = std::sync::mpsc::channel();
        for _ in 0..jobs {
            let tx = tx.clone();
            let (next, paths, cache) = (&next, &paths, &cache);
            s.spawn(move || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(path) = paths.get(i) else { break };
                let row = (|| -> Result<_> {
                    let (mut r, method) = cache.read(path, a)?;
                    if let Some(mark) = &a.previous {
                        r.commits.retain(|c| {
                            c.committed_at != mark.time || !mark.hashes.contains(&c.hash)
                        });
                    }
                    if matches!(a.mode.as_str(), "standup" | "resume") {
                        r.state = Some(scan::state(path, a.mode == "resume")?)
                    }
                    if a.github {
                        r.github = integrations::activity(path)?
                    }
                    if matches!(a.mode.as_str(), "standup" | "dashboard") {
                        r.metrics = Some(dashboard::metrics(&r)?)
                    }
                    Ok((r, method))
                })();
                if tx.send((i, row)).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        for (i, result) in rx {
            first.get_or_insert(started.elapsed());
            match result {
                Err(e) => {
                    failed = true;
                    eprintln!(
                        "git-yday: {}: {}",
                        clean(&paths[i].to_string_lossy(), false),
                        clean(&format!("{e:#}"), false)
                    );
                }
                Ok((r, method)) => {
                    if method == "hit" {
                        hits += 1
                    }
                    if method == "native" {
                        native += 1
                    }
                    if r.commits.is_empty()
                        && r.github.is_empty()
                        && r.state.is_none()
                        && (a.silent || a.format == Some(Format::Compact))
                    {
                        continue;
                    }
                    if a.stream {
                        plain(&mut io::stdout().lock(), &[r], a, tty)?
                    } else {
                        results.push((i, r))
                    }
                }
            }
        }
        Ok(())
    })?;
    if paths.is_empty() {
        eprintln!("git-yday: no repositories found")
    }
    results.sort_unstable_by_key(|row| row.0);
    let mut repos: Vec<_> = results.into_iter().map(|(_, r)| r).collect();
    if matches!(a.mode.as_str(), "standup" | "dashboard" | "summarize") {
        let mut ids = HashSet::new();
        for r in &mut repos {
            let before = r.commits.len();
            r.commits.retain(|c| ids.insert(c.hash.clone()));
            if r.metrics.is_some() && before != r.commits.len() {
                r.metrics = Some(dashboard::metrics(r)?)
            }
        }
    }
    if a.mode == "resume" {
        repos.sort_by_key(|r| {
            std::cmp::Reverse(
                r.state
                    .as_ref()
                    .map(|s| (s.conflicts > 0, s.changes + s.ahead + s.stashes > 0, s.time)),
            )
        });
    }
    if a.profile || a.mode == "index" {
        eprintln!("{} repos · {jobs} workers · {hits} cache hits · {native} native · discovery {:.1?} · first {:.1?} · scan {:.1?}",paths.len(),discovery,first.unwrap_or_default(),started.elapsed());
    }
    if a.stream || a.mode == "index" {
        return Ok(failed);
    }
    if failed
        && (a.output.is_some() || a.report || a.copy || a.mode == "summarize" || a.open.is_some())
    {
        return Ok(true);
    }
    let dest = a
        .output
        .clone()
        .or_else(|| a.report.then(|| "git-standup-report.txt".into()));
    if let Some(n) = a.open {
        let r = repos
            .get(n.wrapping_sub(1))
            .context("invalid result number")?;
        dashboard::open(r)?;
    } else if matches!(a.mode.as_str(), "resume" | "dashboard")
        && tty
        && io::stdin().is_terminal()
        && dest.is_none()
        && !a.copy
        && !a.github
        && a.template.is_none()
        && a.format.is_none()
        && !repos.is_empty()
    {
        dashboard::interactive(&repos, a.mode == "resume")?;
    } else {
        let mut bytes = vec![];
        report::render(&mut bytes, &repos, a, tty && dest.is_none() && !a.copy)?;
        if let Some(path) = dest {
            store::save(&path, &bytes)?
        } else if a.copy {
            integrations::clipboard(&bytes)?
        } else {
            let mut out = io::stdout().lock();
            out.write_all(&bytes)?;
            out.flush()?
        }
    }
    if a.mark && !failed && !paths.is_empty() {
        let mut hashes: Vec<_> = repos
            .iter()
            .flat_map(|r| &r.commits)
            .filter(|c| c.committed_at == a.start)
            .map(|c| c.hash.clone())
            .collect();
        if let Some(prev) = a.previous.as_ref().filter(|m| m.time == a.start) {
            hashes.extend(prev.hashes.iter().cloned())
        }
        store::save(
            &store::checkpoint(a)?,
            &serde_json::to_vec(&store::Mark {
                time: a.start,
                hashes,
            })?,
        )?;
    }
    Ok(failed)
}
fn launch() -> Result<bool> {
    let Some(mut a) = Args::load().unwrap_or_else(|e| {
        eprintln!("git-yday: {e:#}");
        std::process::exit(2)
    }) else {
        return Ok(false);
    };
    if a.mode == "providers" {
        providers::status();
        return Ok(false);
    }
    a.start = chrono::Utc::now().timestamp();
    if a.since_last {
        let m: store::Mark = serde_json::from_slice(
            &std::fs::read(store::checkpoint(&a)?)
                .context("run with --mark first for this workspace and author")?,
        )?;
        a.since = Some(format!("@{} +0000", m.time));
        a.previous = Some(m);
    }
    loop {
        let failed = run(&a)?;
        let Some(seconds) = a.watch else {
            return Ok(failed);
        };
        if failed {
            return Ok(true);
        }
        thread::sleep(std::time::Duration::from_secs(seconds));
    }
}
fn main() {
    match launch() {
        Ok(false) => {}
        Ok(true) => std::process::exit(1),
        Err(e)
            if e.downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) => {}
        Err(e) => {
            eprintln!("git-yday: {e:#}");
            std::process::exit(1)
        }
    }
}
