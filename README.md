# git-yday

[![CI](https://github.com/wonderg/git-yday/actions/workflows/ci.yml/badge.svg)](https://github.com/wonderg/git-yday/actions/workflows/ci.yml) [![Release](https://img.shields.io/github/v/release/wonderg/git-yday)](https://github.com/wonderg/git-yday/releases/latest)

See yesterday’s commits, pick up unfinished work and find a change across your Git projects. One executable, local by default. You only need Git for the core commands.

```sh
git yday standup ~/Code      # Recent work, local changes and conflicts
git yday resume ~/Code       # Select a checkout to reopen
git yday dashboard ~/Code    # Search commits and inspect diffs
```

[![A standup across two sample projects, followed by a dashboard search and the matching CSS diff](docs/demo.gif)](https://github.com/wonderg/git-yday/releases/download/v1.0.0/git-yday-v1.webm)

[Watch the 17-second demo](https://github.com/wonderg/git-yday/releases/download/v1.0.0/git-yday-v1.webm) · [Install](#install) · [Options](#standup-options) · [Performance](#benchmark-results)

## A morning with git-yday

Run these commands from a checkout or a folder of projects. You can also pass a directory after each command. Prefix a directory named like a command with `./`.

| Command | What it shows |
|---|---|
| `git yday` | Recent non-merge commits by your configured Git name, grouped by checkout. On Monday the default window starts on Friday. |
| `git yday standup` | A short project report with lines added and deleted, current branches with local work, stashes, conflicts and behind counts. It collapses duplicate subjects and fixups and shows up to four titles per project. |
| `git yday resume` | Checkouts ranked by conflicts, unfinished work and latest HEAD time. See tracked changes, ahead and behind counts, stashes and last commits. Use `--format text` to list other local branches that are ahead or have no working upstream. |
| `git yday dashboard` | Four weeks of activity with daily density, seven-day totals, top projects and lines touched by language. Language estimates use file extensions and exclude binary line counts. |
| `git yday today`, `yesterday`, `last-week` | Local calendar periods. The previous week runs Monday through Sunday. |
| `git yday since Friday ~/Code` | Changes since a Git date. Quote multiword expressions. |
| `git yday standup --mark` | Save the start time of this successful scan for the current root, author selector and branch. |
| `git yday standup --since-last --mark` | Report commits since that checkpoint, then advance it. Uses commit timestamps, so older commits fetched later can fall outside this window. |

In an interactive terminal, use **↑ ↓** or **j k** to move, **/** to search, **Enter** to finish the search and **Enter** again to show a diff or open a checkout. **Esc** goes back and **q** quits. Pipe the output or pass `--format text` for a static report. Explicit formats in TOML also select static output.

For resume, set `YDAY_EDITOR` to an executable name or path without arguments. The fallback order is `VISUAL`, `EDITOR`, then `code`. Use `git yday resume --open 2` to open the second result directly. Ahead and behind counts compare against locally stored upstream refs. Use `-f` only when you want to fetch.

## Faster repeat scans

```sh
git yday ~/Code --cache --profile
git yday ~/Code --cache --profile
git yday ~/Code --native --profile
git yday index ~/Code --watch 60
```

- **Cache** is opt-in. The first run writes a snapshot per eligible checkout. Later runs verify refs, HEAD, configuration and time boundaries. Changing an author or moving a branch can trigger a rescan. Live working-tree status and GitHub data are queried separately. Use `--no-cache` to bypass stored history.
- **Index** warms the same cache. Use the same author, date and engine settings on later reads. With `--watch` the process repeats until stopped with Ctrl+C. Run it as a background job in your shell if desired. It installs no service.
- **Native** is an opt-in libgit2 reader for simple histories. It falls back to Git for complex queries, large pack indexes, more than 64 refs or more than 256 visited commits. Tie order, short hash lengths, author matching and relative date wording can differ. Use the default Git reader for exact Git semantics.
- **Profile** shows worker count, cache hits, native scans and discovery, first-result and scan times on stderr. **Stream** prints text or compact results in completion order.

Caching supports rolling history with relative or Unix dates. Branch, end-date, fetch, diff-stat and signature requests use Git directly. Linked worktrees, Git config includes and unusually large loose ref sets can bypass caching. The explicit index command reports unsupported repositories. Cache files include local paths, authors and subjects under `$XDG_CACHE_HOME/git-yday/v1` (default `~/.cache/git-yday/v1`). Checkpoints use `$XDG_STATE_HOME/git-yday/v1` (default `~/.local/state/git-yday/v1`). Removing those folders resets the respective feature.

## Reports and integrations

```sh
git yday standup --format markdown -o standup.md
git yday standup --format slack --copy
git yday standup --format discord
git yday dashboard --format html -o activity.html
git yday -a all -d 7 -s --format json | jq '.[].commits[].subject'
git yday standup --github
git yday summarize --local --model gemma3:1b
```

- `--template FILE` wraps a non-JSON report with a trusted text template. Include `{{report}}` and optionally `{{date}}`. Share formats and `--copy` omit generated absolute checkout headings. Review the content before sharing, since subjects, branch names, diffs and URLs may contain private details. JSON retains full paths. Copy uses pbcopy, clip.exe, wl-copy, xclip or xsel. Nothing is posted to chat.
- `--github` uses an authenticated GitHub CLI to read github.com origin activity. It looks at up to 20 recently updated PRs by you, showing open and merged entries, latest check status and up to 25 review threads per open PR. It also lists up to 20 pending review requests and 20 assigned open issues per repository. This is a live snapshot independent of the Git date window.
- `summarize` uses Ollama on 127.0.0.1 port 11434. Start Ollama and install the model with `ollama pull gemma3:1b` or select an installed model. AI summaries are drafts. Check them against the underlying commits.
- For optional remote summarization, configure a trusted HTTPS chat completions endpoint in `YDAY_CLOUD_URL` and supply its bearer key through `YDAY_CLOUD_KEY`. Only `git yday summarize --cloud --model MODEL` selects that endpoint. The prompt includes up to 100 commit subjects truncated to 240 characters each. It omits generated paths, diffs, usernames and GitHub results. Sensitive text in a subject can still be sent. Provider charges may apply.

## Install

On Apple silicon macOS or x86-64 Linux, use the [Homebrew tap](https://github.com/wonderg/homebrew-tap).

```sh
brew install wonderg/tap/git-yday
git yday --version
```

To update, run `brew upgrade wonderg/tap/git-yday`. The [formula](https://github.com/wonderg/homebrew-tap/blob/main/Formula/git-yday.rb) installs a prebuilt binary and Bash, Zsh and Fish completions. If a previous manual install takes precedence, check `type -a git-yday`.

### Manual install

Download a [release](https://github.com/wonderg/git-yday/releases/latest) for your platform and verify it against SHA256SUMS. Rename the executable to `git-yday` (Windows uses `git-yday.exe`) and put it on PATH. On macOS and Linux, make it executable with `chmod +x git-yday`. Git must be installed. Run `git yday -h` to check the installation.

Or build from the checkout with stable Rust, a C toolchain, CMake and Git. The native reader bundles libgit2.

```sh
cargo install --locked --path .
```

## Standup options

| Task | Options and defaults |
|---|---|
| Select authors | `-a`, `--author` accepts a Git author regex or `all`. By default each checkout uses its Git `user.name`. An unset name includes everyone. |
| Select revisions | By default all local refs, including remote-tracking refs. `-b`, `--branch` follows the first parent of a branch or revision. `-f`, `--fetch` explicitly runs `git fetch --all` first. |
| Set workdays | `-w Sun-Thu` changes the workweek. On its first day the search starts on the previous final workday. Otherwise it starts yesterday. The default is Mon-Fri. |
| Set a time range | `-d 7 -u 2` covers seven days ago through two days ago. Use `-A` / `--since` and `-B` / `--until` for Git dates. Dates filter commit timestamps. |
| Discover projects | `-m` / `--depth` counts the root as zero. `-F` scans inside checkouts. `-L` follows directory symlinks with cycle detection. |
| Show details | `-c` adds diff statistics. `-g` shows Git signature status. `-D iso` changes the default relative date. `-R` displays author dates. |
| Write a report | `-s` hides inactive projects. `-r` writes git-standup-report.txt in the current directory. `-o PATH` chooses another file. Successful reports replace the destination. |
| Control output | `--format text\|compact\|markdown\|json\|html\|slack\|discord`. Compact hides inactive projects. JSON contains an array of paths and commit lists. Text uses terminal color unless `--no-color` or `NO_COLOR` is set. |
| Tune concurrency | `-j` / `--jobs` accepts 1–64. By default workers scale with CPU count and repository count, up to 16 for large local scans or 4 for network operations. |

### Differences from git-standup

The [upstream script](https://github.com/nilbuild/git-standup/blob/a8031b89636791936fa00c3e64799748572a9e11/git-standup) and git-yday share the short options. Output formatting and discovery differ. git-yday defaults to three levels, skips hidden subdirectories, recognizes linked worktrees and stops at each checkout unless forced. Linked worktrees can show the same commits in the original log view. Standup, dashboard and summary views deduplicate by full commit ID. Bare repos are skipped. With no explicit root and no discovered checkout, the command looks up the parent repository.

A workspace can contain a `.git-standup-whitelist` with one directory per line. Entries must resolve inside that workspace. Blank lines and lines starting with # are ignored. A checkout root takes priority unless `-F` is given.

Only use fetch in trusted workspaces. Failed Git calls produce diagnostics and exit code 1. Successful results still print to stdout, but file output is withheld on failure. Invalid options or configuration return 2.

## Settings and completions

Run `git yday init` to create a [sample configuration](config.example.toml) without overwriting an existing file. Save defaults in `~/.config/git-yday/config.toml` or `$XDG_CONFIG_HOME/git-yday/config.toml`. Use `--config PATH` to select a file or `--no-config` to bypass it. Command-line values override matching settings. Boolean switches enable features. Fetch and output paths are command-line only.

```toml
week = "Mon-Fri"
depth = 3

[workspaces.work]
root = "~/Code"
author = "dev@example.org"
cache = true
```

Use `git yday standup --workspace work` for the workspace above. Generate completion scripts for the standalone `git-yday` command with `git-yday --completions zsh`. Other supported shells are bash, fish, elvish and powershell.

## Benchmark results

On 25 small repositories, the personal report took **120 ms** with Git, **16 ms** with the native scanner and **12 ms** with a warm cache. Filling the cache took **135 ms** on the first scan.

| Repositories | Standard Git reader | Native reader | Repeat with cache | Initial cache fill |
|---:|---:|---:|---:|---:|
| 1 | 58.11 ms | 11.12 ms | 9.01 ms | 56.79 ms |
| 25 | 119.84 ms | 15.79 ms | 11.89 ms | 134.63 ms |
| 100 | 414.79 ms | 32.17 ms | 18.00 ms | 504.16 ms |
| 500 | 1,766.50 ms | 154.82 ms | 52.50 ms | 2,111.31 ms |

[Raw workspace results](benchmarks/v1.0.0-workspace.txt) measure separate CLI launches on Apple silicon with Git 2.50.1. Numbers are medians of nine warm runs, except for the single cache fill. Each project has old work. Two in five include recent work from someone else, and one in five includes personal commits on two branches. The harness rotates command order and checks project paths, full commit IDs and subjects on every run. It measures two days of JSON history with per-project Git identities. It excludes status, diff statistics, network requests and AI.

### Comparison with git-standup

This second test uses **all authors**, three commits per checkout, a two-day window and the standard Git reader. Both tools must return the expected recent subjects before timing. Use the ratios within this table only. Process startup, system load and repository history affect results.

| Repositories | git-standup | git-yday · 1 worker | git-yday · up to 8 | Speedup vs. git-standup |
|---:|---:|---:|---:|---:|
| 1 | 20.34 ms | 10.50 ms | 10.63 ms | 1.91× |
| 25 | 469.25 ms | 187.63 ms | 47.00 ms | 9.99× |
| 100 | 1,829.67 ms | 1,073.66 ms | 240.77 ms | 7.60× |

[Raw comparison results](benchmarks/v1.0.0-compare.txt) · [v0.4 results](benchmarks/v0.4.0.txt) · [Pinned git-standup script](https://raw.githubusercontent.com/nilbuild/git-standup/a8031b89636791936fa00c3e64799748572a9e11/git-standup)

```sh
cargo test --locked --release
cargo bench --locked --bench workspace -- 1 25 100 500
cargo bench --locked --bench compare -- /path/to/git-standup 9 1 25 100
```

CI runs tests and Clippy on macOS, Linux and Windows. The Linux job also checks 1 and 25 repository fixtures. These benchmarks describe the tested machine and workloads. They are not latency guarantees.
