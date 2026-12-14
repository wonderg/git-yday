use crate::{
    clean,
    scan::{self, Repo},
};
use anyhow::{bail, Context, Result};
use crossterm::{
    cursor,
    event::{read, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, terminal,
};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
};
use unicode_width::UnicodeWidthChar;

fn language(file: &str) -> String {
    let ext = Path::new(file)
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    match ext.as_str() {
        "rs" => "Rust",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "ts" | "tsx" => "TypeScript",
        "py" => "Python",
        "rb" => "Ruby",
        "cs" => "C#",
        "c" | "h" => "C",
        "cpp" | "cc" | "hpp" => "C++",
        "go" => "Go",
        "swift" => "Swift",
        "kt" => "Kotlin",
        "java" => "Java",
        "sh" | "zsh" => "Shell",
        "md" => "Markdown",
        "html" => "HTML",
        "css" => "CSS",
        "json" => "JSON",
        "toml" => "TOML",
        "yml" | "yaml" => "YAML",
        _ => "Other",
    }
    .into()
}
#[derive(serde::Serialize, serde::Deserialize, Default)]
pub struct Metrics {
    pub additions: u64,
    pub deletions: u64,
    pub lines_touched: BTreeMap<String, u64>,
}
pub fn metrics(r: &Repo) -> Result<Metrics> {
    let mut m = Metrics::default();
    if r.commits.is_empty() {
        return Ok(m);
    }
    let mut input = String::new();
    for c in &r.commits {
        if !matches!(c.hash.len(), 40 | 64) || !c.hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("invalid commit ID")
        }
        input.push_str(&c.hash);
        input.push('\n')
    }
    let mut child = scan::git(Path::new(&r.path))
        .args([
            "show",
            "--no-walk=unsorted",
            "--format=",
            "--numstat",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "-z",
            "--stdin",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().unwrap();
    let out = std::thread::scope(|s| -> Result<_> {
        let writer = s.spawn(move || stdin.write_all(input.as_bytes()));
        let out = child.wait_with_output()?;
        writer.join().unwrap()?;
        Ok(out)
    })?;
    if !out.status.success() {
        bail!("cannot compute file statistics")
    }
    for row in String::from_utf8_lossy(&out.stdout).split('\0') {
        let mut cols = row.trim_start_matches('\n').splitn(3, '\t');
        if let (Some(a), Some(d), Some(f)) = (cols.next(), cols.next(), cols.next()) {
            let (Ok(a), Ok(d)) = (a.parse::<u64>(), d.parse::<u64>()) else {
                continue;
            };
            m.additions += a;
            m.deletions += d;
            *m.lines_touched.entry(language(f)).or_default() += a + d;
        }
    }
    Ok(m)
}
pub fn overview(repos: &[Repo]) -> String {
    let mut weeks = [0u32; 4];
    let mut days = [0u32; 28];
    let mut langs = BTreeMap::new();
    let today = chrono::Local::now().date_naive();
    let mut active = vec![];
    let (mut adds, mut dels, mut count) = (0, 0, 0);
    for r in repos {
        if !r.commits.is_empty() {
            active.push((r.commits.len(), scan::label(r)))
        }
        count += r.commits.len();
        if let Some(stats) = &r.metrics {
            adds += stats.additions;
            dels += stats.deletions;
            for (k, v) in &stats.lines_touched {
                *langs.entry(k).or_insert(0u64) += v
            }
        }
        for c in &r.commits {
            if let Some(time) = chrono::DateTime::from_timestamp(c.committed_at, 0) {
                let age = (today - time.with_timezone(&chrono::Local).date_naive()).num_days();
                if (0..28).contains(&age) {
                    let i = 27 - age as usize;
                    days[i] += 1;
                    weeks[i / 7] += 1
                }
            }
        }
    }
    let heat: String = days
        .into_iter()
        .map(|n| match n {
            0 => '·',
            1 => '░',
            2..=3 => '▒',
            4..=6 => '▓',
            _ => '█',
        })
        .collect();
    active.sort_by(|a, b| b.cmp(a));
    let mut langs: Vec<_> = langs.into_iter().map(|(k, v)| (v, k)).collect();
    langs.sort_by(|a, b| b.cmp(a));
    let languages = langs
        .iter()
        .take(6)
        .map(|(n, l)| format!("{l} {n}"))
        .collect::<Vec<_>>()
        .join("  ");
    let top = active
        .iter()
        .take(5)
        .map(|(n, r)| format!("{r} {n}"))
        .collect::<Vec<_>>()
        .join("  ");
    format!("{count} commits   {} active projects   +{adds} −{dels}\nLast 28 days   {heat}   weekly {} → {} → {} → {}\nProjects   {top}\nLines touched   {languages}",active.len(),weeks[0],weeks[1],weeks[2],weeks[3])
}

pub fn open(repo: &Repo) -> Result<()> {
    let editor = ["YDAY_EDITOR", "VISUAL", "EDITOR"]
        .iter()
        .find_map(std::env::var_os)
        .unwrap_or_else(|| "code".into());
    if !Command::new(editor)
        .arg(&repo.path)
        .status()
        .context("set YDAY_EDITOR to an editor executable")?
        .success()
    {
        bail!("editor failed")
    }
    Ok(())
}
struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), cursor::Show, terminal::LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}
fn clip(s: &str, n: usize) -> String {
    let mut width = 0;
    s.chars()
        .take_while(|c| {
            width += c.width().unwrap_or(0);
            width <= n
        })
        .collect()
}
fn preview(r: &Repo, hash: &str) -> Result<String> {
    if !matches!(hash.len(), 40 | 64) || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("invalid commit ID")
    }
    scan::checked(scan::git(Path::new(&r.path)).args([
        "show",
        "--no-textconv",
        "--no-ext-diff",
        "--no-color",
        "--format=short",
        hash,
        "--",
    ]))
}
pub fn interactive(repos: &[Repo], resume: bool) -> Result<()> {
    let mut rows = vec![];
    for (idx, r) in repos.iter().enumerate() {
        if resume {
            rows.push((idx, None, crate::report::resume_row(r, idx)))
        } else {
            for c in &r.commits {
                rows.push((
                    idx,
                    Some(&c.hash),
                    format!(
                        "{}  {}  {}  {}",
                        scan::label(r),
                        c.short,
                        c.author,
                        c.subject
                    ),
                ))
            }
        }
    }
    let head = if resume {
        "Resume work   ·   Select a checkout to open in your editor".into()
    } else {
        overview(repos)
    };
    let mut stdout = io::stdout();
    terminal::enable_raw_mode()?;
    let screen = Screen;
    execute!(stdout, terminal::EnterAlternateScreen, cursor::Hide)?;
    let (mut selected, mut offset) = (0usize, 0usize);
    let mut detail: Option<Vec<String>> = None;
    let mut search = false;
    let mut q = String::new();
    loop {
        let (w, h) = terminal::size()?;
        let h = usize::from(h);
        let w = usize::from(w).saturating_sub(1);
        let filter = q.to_lowercase();
        let hits: Vec<_> = rows
            .iter()
            .filter(|(_, _, s)| s.to_lowercase().contains(&filter))
            .collect();
        selected = selected.min(hits.len().saturating_sub(1));
        let mut lines: Vec<String> = head.lines().map(|s| format!("  {s}")).collect();
        let action = if resume { "open" } else { "diff" };
        lines.push(format!(
            "  ↑↓ move   / find   Enter {action}   Esc back   q quit     {} results   /{q}",
            hits.len()
        ));
        let start = lines.len();
        let page = h.saturating_sub(start).max(1);
        let skip = selected.saturating_sub(page - 1);
        if let Some(d) = &detail {
            lines.extend(d.iter().skip(offset).take(page).cloned())
        } else {
            for (i, (_, _, text)) in hits.iter().enumerate().skip(skip).take(page) {
                lines.push(format!("{} {text}", if i == selected { "›" } else { " " }))
            }
        }
        let mut frame = String::from("\x1b[H\x1b[2J");
        for (i, s) in lines.iter().take(h).enumerate() {
            let color = if i == 0 {
                "1;36"
            } else if i + 1 == start {
                "33"
            } else if detail.is_none() && i == start + selected - skip {
                "7"
            } else {
                "0"
            };
            frame.push_str(&format!(
                "\x1b[{};1H\x1b[{color}m{}\x1b[0m",
                i + 1,
                clip(&clean(s, false), w)
            ));
        }
        stdout.write_all(frame.as_bytes())?;
        stdout.flush()?;
        let Event::Key(k) = read()? else { continue };
        if k.kind == KeyEventKind::Release {
            continue;
        }
        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
            break;
        }
        if search {
            match k.code {
                KeyCode::Esc => {
                    search = false;
                    q.clear()
                }
                KeyCode::Enter => search = false,
                KeyCode::Backspace => {
                    q.pop();
                }
                KeyCode::Char(c) => q.push(c),
                _ => {}
            }
            selected = 0;
            continue;
        }
        match k.code {
            KeyCode::Char('q') => break,
            KeyCode::Esc => {
                if detail.take().is_none() {
                    if q.is_empty() {
                        break;
                    }
                    q.clear()
                }
            }
            KeyCode::Char('/') if detail.is_none() => {
                search = true;
                q.clear()
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Some(d) = &detail {
                    offset = (offset + 1).min(d.len().saturating_sub(page))
                } else {
                    selected += 1
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if detail.is_some() {
                    offset = offset.saturating_sub(1)
                } else {
                    selected = selected.saturating_sub(1)
                }
            }
            KeyCode::Enter => {
                if let Some((i, hash, _)) = hits.get(selected) {
                    if resume {
                        drop(screen);
                        return open(&repos[*i]);
                    }
                    if let Some(hash) = hash {
                        detail = Some(
                            preview(&repos[*i], hash)?
                                .lines()
                                .map(str::to_string)
                                .collect(),
                        );
                        offset = 0
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}
