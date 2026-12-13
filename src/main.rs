mod options;
mod scan;
use anyhow::Result;
use options::{Args, Format};
use scan::Repo;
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
fn render(w: &mut impl Write, repos: &[Repo], a: &Args, tty: bool) -> Result<()> {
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
        let path = clean(&repo.path, md);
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
fn run(a: Args) -> Result<bool> {
    let paths = scan::discover(&a)?;
    let jobs = a
        .jobs
        .unwrap_or_else(|| thread::available_parallelism().map_or(1, |n| n.get().min(8)));
    let next = AtomicUsize::new(0);
    let mut results = thread::scope(|s| {
        let workers: Vec<_> = (0..jobs.min(paths.len()))
            .map(|_| {
                s.spawn(|| {
                    let mut rows = vec![];
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = paths.get(i) else { break };
                        rows.push((i, scan::scan(path, &a)));
                    }
                    rows
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect::<Vec<_>>()
    });
    results.sort_unstable_by_key(|row| row.0);
    let mut failed = false;
    let mut repos = vec![];
    if paths.is_empty() {
        eprintln!("git-yday: no repositories found")
    }
    for (i, result) in results {
        match result {
            Ok(r) if r.commits.is_empty() && (a.silent || a.format == Some(Format::Compact)) => {}
            Ok(r) => repos.push(r),
            Err(e) => {
                failed = true;
                eprintln!(
                    "git-yday: {}: {}",
                    clean(&paths[i].to_string_lossy(), false),
                    clean(&e.to_string(), false)
                );
            }
        }
    }
    if let Some(path) = a
        .output
        .clone()
        .or_else(|| a.report.then(|| "git-standup-report.txt".into()))
    {
        if !failed {
            let mut tmp = tempfile::NamedTempFile::new_in(
                path.parent().unwrap_or(std::path::Path::new(".")),
            )?;
            render(&mut tmp, &repos, &a, false)?;
            tmp.persist(path)?;
        }
    } else {
        let mut out = io::stdout().lock();
        let tty = out.is_terminal();
        render(&mut out, &repos, &a, tty)?;
        out.flush()?;
    }
    Ok(failed)
}
fn main() {
    let args = match Args::load() {
        Ok(Some(a)) => a,
        Ok(None) => return,
        Err(e) => {
            eprintln!("git-yday: {e:#}");
            std::process::exit(2)
        }
    };
    match run(args) {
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
