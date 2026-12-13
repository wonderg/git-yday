use crate::options::Args;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Serialize)]
pub struct Repo {
    pub path: String,
    pub commits: Vec<Commit>,
}
#[derive(Serialize)]
pub struct Commit {
    pub hash: String,
    pub short: String,
    pub author: String,
    pub date: String,
    pub subject: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stat: Option<String>,
}

fn checkout(p: &Path) -> bool {
    let g = p.join(".git");
    g.is_file() || g.is_dir()
}

pub fn discover(a: &Args) -> Result<Vec<PathBuf>> {
    let root = a.root.as_deref().unwrap_or(Path::new(".")).canonicalize()?;
    if !root.is_dir() {
        bail!("expected a directory")
    }
    let mut pending = vec![];
    let list = root.join(".git-standup-whitelist");
    let restricted = list.is_file() && (!checkout(&root) || a.force);
    if restricted {
        for line in fs::read_to_string(list)?
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            let p = root
                .join(line)
                .canonicalize()
                .context("invalid whitelist entry")?;
            if !p.starts_with(&root) {
                bail!("whitelist entry outside workspace")
            }
            pending.push((p, 0))
        }
    } else {
        pending.push((root.clone(), 0))
    }
    let mut seen = std::collections::BTreeMap::new();
    let mut found = BTreeSet::new();
    while let Some((dir, d)) = pending.pop() {
        if seen.get(&dir).is_some_and(|prev| *prev <= d) {
            continue;
        }
        seen.insert(dir.clone(), d);
        if checkout(&dir) {
            found.insert(dir.clone());
            if !a.force {
                continue;
            }
        }
        if d >= a.depth.unwrap_or(3) {
            continue;
        }
        for entry in fs::read_dir(&dir)? {
            let e = entry?;
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let ty = e.file_type()?;
            if ty.is_dir() {
                pending.push((e.path(), d + 1))
            } else if a.follow && ty.is_symlink() && e.path().is_dir() {
                pending.push((e.path().canonicalize()?, d + 1))
            }
        }
    }
    if found.is_empty() && !restricted && a.root.is_none() {
        if let Some(parent) = root.ancestors().skip(1).find(|p| checkout(p)) {
            found.insert(parent.to_owned());
        }
    }
    Ok(found.into_iter().collect())
}

fn git(path: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(path)
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .args(["--no-pager", "-c", "color.ui=false"]);
    cmd
}
fn checked(cmd: &mut Command) -> Result<String> {
    let out = cmd.output()?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim())
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn scan(path: &Path, a: &Args) -> Result<Repo> {
    if a.fetch {
        checked(git(path).args(["fetch", "--all"]))?;
    }
    let mut cmd = git(path);
    cmd.args([
        "log",
        "--no-merges",
        "--no-notes",
        "--no-decorate",
        "--no-show-signature",
        "--no-color",
    ]);
    if let Some(branch) = &a.branch {
        cmd.arg("--first-parent").arg(branch);
    } else {
        cmd.arg("--all");
    }
    if let Some(s) = &a.since {
        cmd.arg(format!("--since={s}"));
    }
    if let Some(s) = &a.until {
        cmd.arg(format!("--until={s}"));
    }
    match a.author.as_deref() {
        Some("all") => {}
        Some(pattern) => {
            cmd.arg(format!("--author={pattern}"));
        }
        None => {
            let out = git(path).args(["config", "--get", "user.name"]).output()?;
            if out.status.success() {
                let name = String::from_utf8_lossy(&out.stdout);
                cmd.arg(format!("--author={}", name.trim_end()));
            } else if out.status.code() != Some(1) {
                bail!("cannot read user.name")
            }
        }
    }
    let date = if a.author_date { "%ad" } else { "%cd" };
    let signature = if a.gpg { "%G?" } else { "" };
    cmd.arg(format!(
        "--date={}",
        a.date.as_deref().unwrap_or("relative")
    ))
    .arg(format!(
        "--format=%x00%H%x00%h%x00%an%x00{date}%x00%s%x00{signature}%x00"
    ))
    .arg(if a.stat { "--stat" } else { "--no-patch" })
    .arg("--");
    let data = checked(&mut cmd)?;
    let mut fields = data.split('\0').skip(1);
    let mut commits = vec![];
    while let Some(hash) = fields.next() {
        let mut next = || fields.next().context("truncated git log");
        let short = next()?.into();
        let author = next()?.into();
        let date = next()?.into();
        let subject = next()?.into();
        let sig = next()?;
        let stats = next()?.trim_matches(['\r', '\n']);
        commits.push(Commit {
            hash: hash.into(),
            short,
            author,
            date,
            subject,
            signature: a.gpg.then(|| sig.into()),
            stat: a.stat.then(|| stats.into()),
        });
    }
    Ok(Repo {
        path: path.to_string_lossy().into_owned(),
        commits,
    })
}
