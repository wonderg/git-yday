# git-yday

[![CI](https://github.com/wonderg/git-yday/actions/workflows/ci.yml/badge.svg)](https://github.com/wonderg/git-yday/actions/workflows/ci.yml)

Run `git yday` in a checkout or point it at a folder of projects. It groups recent non-merge commits by repository and scans up to eight checkouts at once.

```sh
git yday ~/Code                           # My work since yesterday, or Friday on Mondays
git yday ~/Code -a all -d 7 -s             # Everyone’s week, active projects only
git yday ~/Code -b main -c                # First-parent history with file statistics
git yday ~/Code --format markdown -o standup.md
git yday ~/Code --format json -s | jq '.[].commits[].subject'
```

[![Scanning two sample repositories and filtering by author](docs/demo.gif)](https://github.com/wonderg/git-yday/releases/download/v0.1.0/git-yday.webm)

The demo shows v0.1. To reproduce its first command on v0.4, use `git yday -a all -d 1 --format compact`. For the second, replace `all` with `Mia`.

## Install

Download a [release](https://github.com/wonderg/git-yday/releases/latest) for your platform and verify it against SHA256SUMS. Rename the executable to `git-yday` (Windows uses `git-yday.exe`) and put it on PATH. On macOS and Linux, make it executable with `chmod +x git-yday`. Git must be installed. Run `git yday -h` to check the installation.

Homebrew supports Apple silicon and x86-64 Linux. Review the [formula](Formula/git-yday.rb) before trusting it. Skip the trust command on older versions without tap trust.

```sh
brew tap wonderg/git-yday https://github.com/wonderg/git-yday
# On Homebrew versions that require trust, review Formula/git-yday.rb first.
brew trust --formula wonderg/git-yday/git-yday
brew install wonderg/git-yday/git-yday
```

Or build from the checkout with stable Rust.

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
| Control output | `--format text\|compact\|markdown\|json`. Compact hides inactive projects. JSON contains an array of paths and commit lists. Text uses terminal color unless `--no-color` or `NO_COLOR` is set. |
| Tune concurrency | `-j` / `--jobs` accepts 1–64. Results stay in path order. |

### Differences from git-standup

The [upstream script](https://github.com/nilbuild/git-standup/blob/a8031b89636791936fa00c3e64799748572a9e11/git-standup) and git-yday share the short options. Output formatting and discovery differ. git-yday defaults to three levels, skips hidden subdirectories, recognizes linked worktrees and stops at each checkout unless forced. Linked worktrees can show the same commits. Bare repos are skipped. With no explicit root and no discovered checkout, the command looks up the parent repository.

A workspace can contain a `.git-standup-whitelist` with one directory per line. Entries must resolve inside that workspace. Blank lines and lines starting with # are ignored. A checkout root takes priority unless `-F` is given.

Only use fetch in trusted workspaces. Failed Git calls produce diagnostics and exit code 1. Successful results still print to stdout, but file output is withheld on failure. Invalid options or configuration return 2.

## Settings and completions

Save defaults in `~/.config/git-yday/config.toml` or `$XDG_CONFIG_HOME/git-yday/config.toml`. Use `--config PATH` to select a file or `--no-config` to bypass it. Command-line values override matching settings. Boolean switches enable features. Fetch and output paths are command-line only.

```toml
author = "all"
week = "Mon-Fri"
depth = 3
jobs = 8
format = "text"
silent = true
```

Generate completion scripts for the standalone `git-yday` command with `git-yday --completions zsh`. Other supported shells are bash, fish, elvish and powershell.

## Benchmark results

On 25 temporary repositories, the eight-worker run took **116 ms** compared with **1.19 seconds** for git-standup. [Raw v0.4 results](benchmarks/v0.4.0.txt) are medians of nine warm runs on Apple silicon with Git 2.50.1.

| Repositories | git-standup | git-yday · 1 worker | git-yday · up to 8 | Speedup vs. git-standup |
|---:|---:|---:|---:|---:|
| 1 | 78.39 ms | 31.29 ms | 34.67 ms | 2.26× |
| 25 | 1,193.10 ms | 529.91 ms | 115.81 ms | 10.30× |
| 100 | 2,522.18 ms | 1,089.94 ms | 208.50 ms | 12.10× |

Each temporary repository has two recent commits and one stale commit. The Rust benchmark checks the expected subjects and counts for all three commands before timing and rotates their order. All runs select every author over two days. The default per-repository author lookup, network fetch, signature verification and diff statistics are outside this measurement. A single repository always uses one worker. Startup costs and machine load vary, so compare within rows. These fixtures do not predict performance on large histories.

To reproduce from the source checkout, use the [pinned git-standup script](https://raw.githubusercontent.com/nilbuild/git-standup/a8031b89636791936fa00c3e64799748572a9e11/git-standup) and Bash.

```sh
cargo test --locked
cargo bench --locked --bench compare -- /path/to/git-standup 9 1 25 100
```

[Initial](benchmarks/initial.txt) and [repeat](benchmarks/repeat.txt) measurements from the v0.1 prototype are retained for reference.
