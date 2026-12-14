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
    Slack,
    Discord,
    Html,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub cache: Option<bool>,
    pub native: Option<bool>,
    pub root: PathBuf,
    pub author: Option<String>,
}

#[derive(Parser, Default, Deserialize)]
#[command(
    version,
    about,
    after_help = "Commands: standup, resume, dashboard, summarize, providers, index, init, today, yesterday, last-week, since DATE.
Examples: git yday standup ~/Code  |  git yday since Friday  |  git yday dashboard -d 30
AI: git yday providers  |  git yday summarize --preview  |  git yday summarize --provider gemma"
)]
#[serde(default, deny_unknown_fields)]
pub struct Args {
    #[arg(skip)]
    #[serde(skip)]
    pub previous: Option<crate::store::Mark>,
    #[arg(skip)]
    #[serde(skip)]
    pub start: i64,

    /// Command or repository directory
    #[arg(value_name = "COMMAND_OR_ROOT")]
    #[serde(skip)]
    pub root: Option<PathBuf>,
    #[serde(skip)]
    #[arg(
        value_name = "ROOT_OR_DATE",
        help = "Workspace directory, or the Git date for since"
    )]
    pub operand: Option<PathBuf>,
    #[serde(skip)]
    #[arg(
        value_name = "SINCE_ROOT",
        help = "Optional workspace after since DATE"
    )]
    pub since_root: Option<PathBuf>,
    #[arg(skip)]
    #[serde(skip)]
    pub mode: String,
    #[arg(skip)]
    pub workspaces: std::collections::BTreeMap<String, Workspace>,
    /// Use a named TOML workspace
    #[arg(long)]
    #[serde(skip)]
    pub workspace: Option<String>,
    /// Reuse unchanged local history
    #[arg(long)]
    pub cache: bool,
    /// Disable history caching
    #[arg(long, conflicts_with = "cache")]
    #[serde(skip)]
    pub no_cache: bool,
    /// Try a bounded native scan of simple repositories
    #[arg(long)]
    pub native: bool,
    /// Save a checkpoint after a successful report
    #[arg(long)]
    #[serde(skip)]
    pub mark: bool,
    /// Start at the last successful --mark
    #[arg(long,conflicts_with_all=["days","since"])]
    #[serde(skip)]
    pub since_last: bool,
    /// Print timings, cache hits and worker count to stderr
    #[arg(long)]
    #[serde(skip)]
    pub profile: bool,
    /// Print plain reports as repositories finish
    #[arg(long)]
    #[serde(skip)]
    pub stream: bool,
    /// Repeat index scans every N seconds (minimum 5)
    #[arg(long)]
    #[serde(skip)]
    pub watch: Option<u64>,
    /// Read GitHub activity for matching origins via gh
    #[arg(long)]
    #[serde(skip)]
    pub github: bool,
    /// Copy the rendered report instead of printing it
    #[arg(long,conflicts_with_all=["report","output"])]
    #[serde(skip)]
    pub copy: bool,
    /// Open one resume result by its 1-based position
    #[arg(long)]
    #[serde(skip)]
    pub open: Option<usize>,
    /// Local Ollama, the default for summarize
    #[arg(long, conflicts_with = "cloud")]
    #[serde(skip)]
    pub local: bool,
    /// Use the configured HTTPS chat completions endpoint for summarize
    #[arg(long, requires = "model")]
    #[serde(skip)]
    pub cloud: bool,
    /// Summarize with local Gemma or send titles to a signed-in CLI (may use quota)
    #[arg(long, value_enum, conflicts_with_all = ["local", "cloud"])]
    #[serde(skip)]
    pub provider: Option<crate::providers::Provider>,
    /// Print the JSON list of commit titles without contacting a summary provider
    #[arg(long, conflicts_with_all = ["mark", "github", "fetch", "template", "copy", "report", "output"])]
    #[serde(skip)]
    pub preview: bool,
    /// Override the selected provider's default model
    #[arg(long)]
    #[serde(skip)]
    pub model: Option<String>,
    /// Wrap the report using a file containing {{report}} and optional {{date}}
    #[arg(long)]
    #[serde(skip)]
    pub template: Option<PathBuf>,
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
        a.mode = "log".into();
        let command = a
            .root
            .as_deref()
            .and_then(|p| p.to_str())
            .unwrap_or_default()
            .to_owned();
        if matches!(
            command.as_str(),
            "standup"
                | "resume"
                | "dashboard"
                | "summarize"
                | "providers"
                | "index"
                | "init"
                | "today"
                | "yesterday"
                | "last-week"
                | "since"
        ) {
            a.root = a.operand.take();
            if matches!(
                command.as_str(),
                "today" | "yesterday" | "last-week" | "since"
            ) {
                if a.since_last || a.days.is_some() || a.since.is_some() {
                    bail!("choose a single start date")
                }
                if command == "since" {
                    a.since = Some(
                        a.root
                            .take()
                            .context("since needs a date")?
                            .to_string_lossy()
                            .into_owned(),
                    );
                    a.root = a.since_root.take();
                } else {
                    if command != "today" && (a.until.is_some() || a.until_days.is_some()) {
                        bail!("calendar command already specifies end date")
                    }
                    let (lo, hi) = calendar(&command, Local::now().date_naive());
                    a.since = Some(lo);
                    if hi.is_some() {
                        a.until = hi
                    }
                }
            } else {
                a.mode = command
            }
        }
        if a.operand.is_some() || a.since_root.is_some() {
            bail!("unexpected extra arguments")
        }
        if a.mode == "dashboard" && a.since.is_none() && a.days.is_none() && !a.since_last {
            a.days = Some(28)
        }
        if a.mode == "index" {
            a.cache = true
        }
        if a.watch.is_some_and(|n| n < 5 || a.mode != "index") {
            bail!("use index --watch SECONDS (minimum 5)")
        }
        if a.open.is_some() && a.mode != "resume" {
            bail!("--open requires resume")
        }
        if (a.local || a.cloud || a.provider.is_some() || a.model.is_some() || a.preview)
            && a.mode != "summarize"
        {
            bail!("AI options require summarize")
        }
        if a.mode == "providers" {
            if a.root.is_some()
                || a.workspace.is_some()
                || a.mark
                || a.fetch
                || a.github
                || a.copy
                || a.report
                || a.output.is_some()
            {
                bail!("run git yday providers without a workspace or report options")
            }
            return Ok(Some(a));
        }
        if a.model.as_ref().is_some_and(|s| {
            s.is_empty()
                || s.starts_with('-')
                || s.len() > 256
                || s.chars().any(|c| c.is_whitespace() || c.is_control())
        }) {
            bail!("invalid model name")
        }
        if a.mode == "index"
            && (a.fetch
                || a.github
                || a.mark
                || a.copy
                || a.report
                || a.output.is_some()
                || a.no_cache)
        {
            bail!("index only warms the local cache")
        }
        if a.workspace.is_some() && a.root.is_some() {
            bail!("choose a workspace or a path")
        }
        let default_path = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("HOME")
                    .or_else(|| env::var_os("USERPROFILE"))
                    .map(|h| PathBuf::from(h).join(".config"))
            })
            .map(|p| p.join("git-yday/config.toml"));
        if a.mode == "init" && a.root.is_some() {
            bail!("use init --config PATH to choose a file")
        }
        if a.mode == "init" {
            let path = a
                .config
                .or(default_path)
                .context("no configuration directory")?;
            if let Some(p) = path.parent() {
                fs::create_dir_all(p)?;
            }
            use std::io::Write;
            fs::File::create_new(&path)
                .with_context(|| format!("cannot create {}", path.display()))?
                .write_all(include_bytes!("../config.example.toml"))?;
            println!("Created {}", path.display());
            return Ok(None);
        }
        if !a.no_config {
            if let Some(path) = a.config.clone().or(default_path) {
                match fs::read_to_string(&path) {
                    Ok(data) => {
                        let c: Self = toml::from_str(&data)
                            .with_context(|| format!("invalid settings in {}", path.display()))?;
                        a.cache |= c.cache;
                        a.native |= c.native;
                        if let Some(id) = &a.workspace {
                            let w = c.workspaces.get(id).context("unknown workspace")?;
                            a.root = Some(w.root.clone());
                            a.cache |= w.cache.unwrap_or(false);
                            a.native |= w.native.unwrap_or(false);
                            a.author = a.author.or_else(|| w.author.clone());
                        }
                        if !a.since_last && a.days.is_none() && a.since.is_none() {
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
        if a.workspace.is_some() && a.root.is_none() {
            bail!("workspace requires a configuration file")
        }
        if let Some(r) = &a.root {
            if let Ok(rest) = r.strip_prefix("~") {
                a.root = Some(std::env::home_dir().context("missing home")?.join(rest))
            }
        }
        if a.no_cache {
            a.cache = false
        }
        if a.mode == "index"
            && (a.stat
                || a.gpg
                || a.until.is_some()
                || a.until_days.is_some()
                || a.branch.is_some()
                || a.date.is_some())
        {
            bail!("index supports standard history with no end date, stats, signatures, branch or custom date format")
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
        if a.mark && a.until.is_some() {
            bail!("--mark requires a report through the present")
        }
        if a.open.is_some() && (a.output.is_some() || a.copy || a.report || a.mark) {
            bail!("--open cannot save a report or checkpoint")
        }
        if a.mode == "summarize" && a.github && a.format == Some(Format::Json) {
            bail!("choose a text format for summaries with GitHub activity")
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

fn calendar(command: &str, today: chrono::NaiveDate) -> (String, Option<String>) {
    use chrono::Days;
    let (start, end) = match command {
        "last-week" => {
            let mon = today - Days::new(today.weekday().num_days_from_monday() as u64);
            (mon - Days::new(7), Some(mon - Days::new(1)))
        }
        "yesterday" => {
            let day = today - Days::new(1);
            (day, Some(day))
        }
        _ => (today, None),
    };
    (
        format!("{start} 00:00:00"),
        end.map(|d| format!("{d} 23:59:59")),
    )
}
