//! Per-checkout snapshots. A hit requires an unchanged ref/config fingerprint
//! and a time window that did not cross a returned commit.
use crate::{
    options::Args,
    scan::{self, Repo},
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};
fn id(s: &[u8]) -> String {
    blake3::hash(s).to_hex().to_string()
}
fn dir(state: bool) -> Result<PathBuf> {
    let (key, suffix) = if state {
        ("XDG_STATE_HOME", ".local/state")
    } else {
        ("XDG_CACHE_HOME", ".cache")
    };
    let root = env::var_os(key)
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|p| p.join(suffix)))
        .context("no home directory")?
        .join("git-yday/v1");
    fs::create_dir_all(&root)?;
    Ok(root)
}
pub fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    tmp.write_all(bytes)?;
    tmp.persist(path)?;
    Ok(())
}
#[derive(Serialize, Deserialize)]
pub struct Mark {
    pub time: i64,
    pub hashes: Vec<String>,
}
pub fn checkpoint(a: &Args) -> Result<PathBuf> {
    let root = a.root.as_deref().unwrap_or(Path::new(".")).canonicalize()?;
    Ok(dir(true)?.join(id(
        format!("{:?}|{:?}|{:?}", root, a.author, a.branch).as_bytes()
    )))
}
fn read_into(h: &mut blake3::Hasher, path: &Path, config: bool) -> Option<()> {
    h.update(path.as_os_str().as_encoded_bytes());
    match fs::read(path) {
        Ok(b) => {
            if config
                && String::from_utf8_lossy(&b)
                    .to_ascii_lowercase()
                    .contains("include")
            {
                return None;
            }
            h.update(&(b.len() as u64).to_le_bytes());
            h.update(&b);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            h.update(b"absent");
        }
        Err(_) => return None,
    }
    Some(())
}
fn fingerprint(base: &blake3::Hasher, path: &Path) -> Option<String> {
    let mut h = base.clone();
    let g = path.join(".git");
    if !g.is_dir()
        || [
            "worktrees",
            "reftable",
            "commondir",
            "objects/info/alternates",
        ]
        .iter()
        .any(|p| g.join(p).exists())
    {
        return None;
    }
    for p in [
        "config",
        "config.worktree",
        "HEAD",
        "packed-refs",
        "shallow",
        "info/grafts",
    ] {
        read_into(&mut h, &g.join(p), p.starts_with("config"))?;
    }
    let mut pending = vec![g.join("refs")];
    let mut files = vec![];
    while let Some(dir) = pending.pop() {
        for e in fs::read_dir(dir).ok()? {
            let e = e.ok()?;
            let ty = e.file_type().ok()?;
            if ty.is_dir() {
                pending.push(e.path())
            } else if ty.is_file() {
                files.push(e.path())
            } else {
                return None;
            }
            if files.len() > 1024 {
                return None;
            }
        }
    }
    files.sort();
    for p in files {
        read_into(&mut h, &p, false)?
    }
    Some(h.finalize().to_hex().to_string())
}
fn global(a: &Args) -> Option<blake3::Hasher> {
    let mut h = blake3::Hasher::new();
    h.update(
        format!(
            "{}|{:?}|{}|{}|{:?}",
            env!("CARGO_PKG_VERSION"),
            a.author,
            a.author_date,
            a.native,
            a.date
        )
        .as_bytes(),
    );
    let mut vars: Vec<_> = env::vars_os()
        .filter(|(k, _)| k.to_string_lossy().starts_with("GIT_"))
        .collect();
    vars.sort();
    h.update(format!("{vars:?}").as_bytes());
    if vars.iter().any(|(k, v)| {
        (k.to_string_lossy().starts_with("GIT_CONFIG_KEY_") || k == "GIT_CONFIG_PARAMETERS")
            && v.to_string_lossy().to_ascii_lowercase().contains("include")
    }) {
        return None;
    }
    if env::var_os("GIT_CONFIG_NOSYSTEM").is_none() {
        if let Some(p) = env::var_os("GIT_CONFIG_SYSTEM") {
            read_into(&mut h, Path::new(&p), true)?
        } else {
            for p in [
                "/etc/gitconfig",
                "/opt/homebrew/etc/gitconfig",
                "/usr/local/etc/gitconfig",
            ] {
                read_into(&mut h, Path::new(p), true)?
            }
        }
    }
    if let Some(p) = env::var_os("GIT_CONFIG_GLOBAL") {
        if p != "NUL" && p != "/dev/null" {
            read_into(&mut h, Path::new(&p), true)?
        }
    } else {
        let home = env::home_dir()?;
        let xdg = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        read_into(&mut h, &home.join(".gitconfig"), true)?;
        read_into(&mut h, &xdg.join("git/config"), true)?;
    }
    Some(h)
}
#[derive(Serialize, Deserialize)]
struct Entry {
    stamp: String,
    cutoff: i64,
    repo: Repo,
}
pub struct Store {
    dir: Option<PathBuf>,
    base: Option<blake3::Hasher>,
    cutoff: Option<i64>,
}
impl Store {
    pub fn new(a: &Args, paths: &[PathBuf]) -> Result<Self> {
        let mut s = Self {
            dir: None,
            base: None,
            cutoff: None,
        };
        if paths.is_empty()
            || !(a.cache || a.native)
            || a.fetch
            || a.branch.is_some()
            || a.stat
            || a.gpg
            || a.until.is_some()
            || !matches!(a.date.as_deref(), None | Some("relative" | "unix"))
        {
            return Ok(s);
        }
        let since = a.since.as_deref().unwrap_or("yesterday");
        s.cutoff = local_cutoff(since);
        if s.cutoff.is_none() {
            let Ok(parsed) = scan::checked(
                scan::git(&paths[0])
                    .arg("rev-parse")
                    .arg(format!("--since={since}")),
            ) else {
                return Ok(s);
            };
            s.cutoff = parsed
                .trim()
                .strip_prefix("--max-age=")
                .and_then(|v| v.parse().ok());
        }
        if a.cache {
            s.base = global(a);
            s.dir = Some(dir(false)?);
        }
        Ok(s)
    }
    pub fn read(&self, p: &Path, a: &Args) -> Result<(Repo, &'static str)> {
        let Some(cutoff) = self.cutoff else {
            return Ok((scan::scan(p, a, None)?, "git"));
        };
        let key = self.base.as_ref().and_then(|h| fingerprint(h, p));
        let file = self
            .dir
            .as_ref()
            .map(|d| d.join(id(p.as_os_str().as_encoded_bytes())));
        if let (Some(stamp), Some(f)) = (&key, &file) {
            if let Some(e) = fs::read(f)
                .ok()
                .and_then(|b| serde_json::from_slice::<Entry>(&b).ok())
            {
                if &e.stamp == stamp
                    && e.cutoff <= cutoff
                    && e.repo.commits.iter().all(|c| c.committed_at >= cutoff)
                {
                    let mut repo = e.repo;
                    repo.path = p.to_string_lossy().into_owned();
                    refresh(&mut repo, a);
                    return Ok((repo, "hit"));
                }
            }
        }
        let (repo, method) = if let Some(mut r) = a.native.then(|| native(p, a, cutoff)).flatten() {
            refresh(&mut r, a);
            (r, "native")
        } else {
            (scan::scan(p, a, Some(cutoff))?, "git")
        };
        if let (Some(stamp), Some(f), Some(h)) = (key, file, &self.base) {
            if fingerprint(h, p).as_ref() == Some(&stamp) {
                let e = Entry {
                    stamp,
                    cutoff,
                    repo,
                };
                save(&f, &serde_json::to_vec(&e)?)?;
                return Ok((e.repo, method));
            }
        }
        if a.mode == "index" {
            bail!("unsupported cache layout or Git config includes")
        }
        Ok((repo, method))
    }
}
// Common rolling windows need no subprocess. Git handles arbitrary dates.
fn local_cutoff(s: &str) -> Option<i64> {
    use chrono::{Datelike, Days, Local, Weekday};
    let now = Local::now();
    let days = if s == "yesterday" {
        1
    } else if let Some(day) = s.strip_prefix("last ") {
        let target = day.parse::<Weekday>().ok()?.num_days_from_monday();
        ((now.weekday().num_days_from_monday() + 6 - target) % 7 + 1) as u64
    } else {
        s.strip_suffix(" days ago")?.parse::<u32>().ok()? as u64
    };
    Some(now.checked_sub_days(Days::new(days))?.timestamp())
}
fn refresh(repo: &mut Repo, a: &Args) {
    let now = chrono::Utc::now().timestamp();
    for c in &mut repo.commits {
        let t = if a.author_date {
            c.authored_at
        } else {
            c.committed_at
        };
        c.date = if a.date.as_deref() == Some("unix") {
            t.to_string()
        } else {
            relative(now - t)
        };
    }
}
fn relative(s: i64) -> String {
    if s < 0 {
        return "in the future".into();
    }
    let (v, u) = if s < 90 {
        (s, "second")
    } else if s < 5400 {
        ((s + 30) / 60, "minute")
    } else if s < 129600 {
        ((s + 1800) / 3600, "hour")
    } else if s < 14 * 86400 {
        ((s + 43200) / 86400, "day")
    } else if s < 70 * 86400 {
        ((s + 302400) / 604800, "week")
    } else if s < 365 * 86400 {
        ((s + 1296000) / 2592000, "month")
    } else {
        ((s + 15768000) / 31536000, "year")
    };
    format!("{v} {u}{} ago", if v == 1 { "" } else { "s" })
}

// Bound both refs and visited commits. Never assume one old parent means
// every other branch is old. Fall back to Git for complex histories.
fn native(p: &Path, a: &Args, cutoff: i64) -> Option<Repo> {
    let g = p.join(".git");
    if !g.is_dir()
        || ["worktrees", "shallow", "refs/replace", "info/grafts"]
            .iter()
            .any(|s| g.join(s).exists())
    {
        return None;
    }
    // Large packs can make even starting a native walker expensive.
    if fs::read_dir(g.join("objects/pack"))
        .ok()?
        .flatten()
        .any(|e| {
            e.path().extension().is_some_and(|s| s == "idx")
                && e.metadata().is_ok_and(|m| m.len() > 65536)
        })
    {
        return None;
    }
    if env::vars_os().any(|(k, v)| {
        (k.to_string_lossy().starts_with("GIT_CONFIG_KEY_") || k == "GIT_CONFIG_PARAMETERS")
            && v.to_string_lossy()
                .to_ascii_lowercase()
                .contains("user.name")
    }) {
        return None;
    }
    let r = git2::Repository::open(p).ok()?;
    let config = r.config().ok()?;
    let who = match a.author.as_deref() {
        Some("all") => None,
        Some(_) => return None,
        None => {
            let name = config.get_string("user.name").ok()?;
            if !name
                .chars()
                .all(|c| c.is_alphanumeric() || c == ' ' || c == '-')
            {
                return None;
            }
            Some(name)
        }
    };
    let mut walk = r.revwalk().ok()?;
    walk.set_sorting(git2::Sort::TIME).ok()?;
    walk.push_head().ok()?;
    for (i, reference) in r.references().ok()?.enumerate() {
        let reference = reference.ok()?;
        if i >= 64 || reference.name()?.starts_with("refs/replace/") {
            return None;
        }
        walk.push(reference.peel_to_commit().ok()?.id()).ok()?;
    }
    let mut commits = vec![];
    for (i, oid) in walk.enumerate() {
        if i >= 256 {
            return None;
        }
        let c = r.find_commit(oid.ok()?).ok()?;
        if c.time().seconds() < cutoff || c.parent_count() > 1 {
            continue;
        }
        let author = c.author();
        if let Some(w) = &who {
            if !format!("{} <{}>", author.name()?, author.email()?).contains(w) {
                continue;
            }
        }
        commits.push(scan::Commit {
            hash: c.id().to_string(),
            short: c.as_object().short_id().ok()?.as_str()?.into(),
            author: author.name()?.into(),
            committed_at: c.time().seconds(),
            authored_at: author.when().seconds(),
            subject: c.summary().unwrap_or("").into(),
            ..Default::default()
        });
    }
    Some(Repo {
        path: p.to_string_lossy().into_owned(),
        commits,
        state: None,
        metrics: None,
        github: vec![],
    })
}
