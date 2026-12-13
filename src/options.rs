use anyhow::{bail, Context, Result};
use chrono::{Datelike, Local, Weekday};
use clap::{CommandFactory, Parser, ValueEnum};
use serde::Deserialize;
use std::{env, fs, path::PathBuf};

#[derive(Clone, Copy, Debug, ValueEnum, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Text,
    Json,
    Markdown,
    Compact,
}

#[derive(Parser, Default, Deserialize)]
#[command(version, about)]
#[serde(default, deny_unknown_fields)]
pub struct Args {
    /// Repository or workspace to scan
    #[serde(skip)]
    pub root: Option<PathBuf>,
    /// Author regex, or "all" (default: each repository's user.name)
    #[arg(short, long)]
    pub author: Option<String>,
    /// Follow the first parent of this branch or revision
    #[arg(short, long)]
    pub branch: Option<String>,
    /// Workweek, for example Sun-Thu (default Mon-Fri)
    #[arg(short, long)]
    pub week: Option<String>,
    /// Look back this many days
    #[arg(short, long, conflicts_with = "since")]
    pub days: Option<u32>,
    /// End this many days ago
    #[arg(short = 'u', long, conflicts_with = "until")]
    pub until_days: Option<u32>,
    /// Start date in Git syntax
    #[arg(short = 'A', long, visible_alias = "after")]
    pub since: Option<String>,
    /// End date in Git syntax
    #[arg(short = 'B', long, visible_alias = "before")]
    pub until: Option<String>,
    /// Maximum directory depth, root is 0 (default 3)
    #[arg(short = 'm', long)]
    pub depth: Option<usize>,
    /// Scan nested repositories too
    #[arg(short = 'F', long)]
    pub force: bool,
    /// Follow directory symlinks
    #[arg(short = 'L', long)]
    pub follow: bool,
    /// Run git fetch --all in each repository before reading
    #[arg(short, long)]
    #[serde(skip)]
    pub fetch: bool,
    /// Hide repositories without matching commits
    #[arg(short, long)]
    pub silent: bool,
    /// Write git-standup-report.txt in the current directory
    #[arg(short, long, conflicts_with = "output")]
    #[serde(skip)]
    pub report: bool,
    /// Write the report to this path
    #[arg(short, long)]
    #[serde(skip)]
    pub output: Option<PathBuf>,
    /// Show changed files and diff statistics
    #[arg(short = 'c', long)]
    pub stat: bool,
    /// Include Git signature status
    #[arg(short = 'g', long)]
    pub gpg: bool,
    /// Git date format (default relative)
    #[arg(short = 'D', long)]
    pub date: Option<String>,
    /// Display the author date
    #[arg(short = 'R', long)]
    pub author_date: bool,
    /// Maximum simultaneous scans (1 to 64)
    #[arg(short, long)]
    pub jobs: Option<usize>,
    /// Report format
    #[arg(long, value_enum)]
    pub format: Option<Format>,
    /// Disable terminal colors
    #[arg(long)]
    pub no_color: bool,
    /// Read settings from this TOML file
    #[arg(long, conflicts_with = "no_config")]
    #[serde(skip)]
    pub config: Option<PathBuf>,
    /// Ignore user settings
    #[arg(long)]
    #[serde(skip)]
    pub no_config: bool,
    /// Print completion script for the standalone executable
    #[arg(long)]
    #[serde(skip)]
    pub completions: Option<clap_complete::Shell>,
}

fn window(week: &str, today: Weekday) -> Result<String> {
    let (a, b) = week
        .split_once('-')
        .context("expected a workweek like Mon-Fri")?;
    let parse = |s: &str| {
        s.parse::<Weekday>()
            .map_err(|_| anyhow::anyhow!("invalid weekday {s}"))
    };
    let (start, end) = (parse(a)?, parse(b)?);
    Ok(if today == start {
        format!("last {end}")
    } else {
        "yesterday".into()
    })
}

impl Args {
    pub fn load() -> Result<Option<Self>> {
        let mut a = Self::parse();
        if let Some(shell) = a.completions {
            clap_complete::generate(
                shell,
                &mut Self::command(),
                "git-yday",
                &mut std::io::stdout(),
            );
            return Ok(None);
        }
        let default_path = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("HOME")
                    .or_else(|| env::var_os("USERPROFILE"))
                    .map(|h| PathBuf::from(h).join(".config"))
            })
            .map(|p| p.join("git-yday/config.toml"));
        if !a.no_config {
            if let Some(path) = a.config.clone().or(default_path) {
                match fs::read_to_string(&path) {
                    Ok(data) => {
                        let c: Self = toml::from_str(&data)
                            .with_context(|| format!("invalid settings in {}", path.display()))?;
                        if a.days.is_none() && a.since.is_none() {
                            a.days = c.days;
                            a.since = c.since;
                        }
                        if a.until_days.is_none() && a.until.is_none() {
                            a.until_days = c.until_days;
                            a.until = c.until;
                        }
                        macro_rules! fallback {($($k:ident),*)=>{$(a.$k=a.$k.or(c.$k);)*}}
                        fallback!(author, branch, week, depth, date, jobs, format);
                        a.force |= c.force;
                        a.follow |= c.follow;
                        a.stat |= c.stat;
                        a.silent |= c.silent;
                        a.gpg |= c.gpg;
                        a.author_date |= c.author_date;
                        a.no_color |= c.no_color;
                    }
                    Err(e) if a.config.is_none() && e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e).context(path.display().to_string()),
                }
            }
        }
        if !(1..=64).contains(&a.jobs.unwrap_or(1)) {
            bail!("jobs must be 1–64")
        }
        if a.branch
            .as_ref()
            .is_some_and(|s| s.starts_with('-') || s.is_empty())
        {
            bail!("invalid branch")
        }
        if a.depth.unwrap_or(3) > 1024 {
            bail!("depth exceeds 1024")
        }
        if (a.days.is_some() && a.since.is_some()) || (a.until_days.is_some() && a.until.is_some())
        {
            bail!("choose one setting per date boundary")
        }
        let default = window(
            a.week.as_deref().unwrap_or("Mon-Fri"),
            Local::now().weekday(),
        )?;
        a.since = Some(a.since.unwrap_or_else(|| match a.days {
            None | Some(0) => default,
            Some(n) => format!("{n} days ago"),
        }));
        if let Some(n) = a.until_days.filter(|n| *n > 0) {
            a.until = Some(format!("{n} days ago"))
        }
        Ok(Some(a))
    }
}
#[test]
fn workweek() {
    assert_eq!(window("Mon-Fri", Weekday::Mon).unwrap(), "last Fri");
    assert_eq!(window("SUN-thu", Weekday::Sun).unwrap(), "last Thu");
    assert_eq!(window("Mon-Fri", Weekday::Tue).unwrap(), "yesterday");
    assert!(window("bad", Weekday::Tue).is_err());
}
