# git-yday

Show recent non-merge commits grouped by repository. Run from a repository root or point at a directory containing multiple projects.

[![git yday lists three commits across two sample repositories, then filters the list to Mia’s two commits](docs/demo.gif)](https://github.com/wonderg/git-yday/releases/download/v0.1.0/git-yday.webm)

[Download the 10-second demo (WebM, 1440 × 810)](https://github.com/wonderg/git-yday/releases/download/v0.1.0/git-yday.webm)

```sh
git yday
git yday ~/Code --since "2 days ago"
git yday . --author "Ada" --depth 2 --jobs 4
git yday -h
```

By default, the command includes all authors over the last 24 hours. Git applies the date filter to commit timestamps and interprets the author filter as a regular expression. It searches all locally available refs, including remote-tracking refs. It does not update them. Unlike git-standup, there is no special Monday window.

Discovery starts at depth zero and descends up to three levels. Hidden subdirectories and directory symlinks are skipped. Discovery stops at each checkout, including linked worktrees. Each worktree is listed separately and can share commits with another checkout. Bare repositories are skipped.

One Git log runs per checkout, with up to eight workers by default. Set --jobs to 1–64. Results appear in path order. Repositories without matches are omitted. Exit codes are 0 on success, 1 on scan or Git errors, and 2 for invalid arguments. A failed Git command allows other results to print.

## Benchmark results

On 25 temporary repositories, eight workers finished **9.31× to 10.38× faster** than [git-standup](https://github.com/nilbuild/git-standup/blob/a8031b89636791936fa00c3e64799748572a9e11/git-standup). All three commands returned the expected commits before timing.

| Run | Repositories | git-standup | git-yday · 1 worker | git-yday · up to 8 | Speedup vs. git-standup |
|---|---:|---:|---:|---:|---:|
| Initial | 1 | 196.51 ms | 112.21 ms | 99.37 ms | 1.98× |
| Initial | 25 | 2,475.15 ms | 1,218.03 ms | 238.42 ms | 10.38× |
| Initial | 100 | 2,114.68 ms | 1,346.25 ms | 245.79 ms | 8.60× |
| Repeat | 1 | 20.26 ms | 9.31 ms | 9.27 ms | 2.18× |
| Repeat | 25 | 437.19 ms | 174.82 ms | 46.96 ms | 9.31× |

Each cell shows the median of nine warm runs on Apple silicon with Darwin 25.2.0 and Git 2.50.1 (Apple Git-155). The initial 25- and 100-repository timings were unexpectedly close, so we repeated the smaller cases. Absolute times varied considerably. Compare commands within each row. See the [initial output](benchmarks/initial.txt) and [repeat output](benchmarks/repeat.txt).

## Build on macOS

The [release executable](https://github.com/wonderg/git-yday/releases/latest) targets Apple silicon. To rebuild with Rust 1.70+ from this directory, run the following commands. Only Git is needed at runtime.

```sh
rustc --edition=2021 -O git-yday.rs -o git-yday
./git-yday --help
mkdir -p "$HOME/.local/bin"
install -m 755 git-yday "$HOME/.local/bin/git-yday"
```

Git discovers the command when ~/.local/bin is on PATH. Remove that copy to uninstall.

## Verify and benchmark

Run from this directory with Python 3 and Git. The benchmark also needs the [original git-standup script](https://github.com/nilbuild/git-standup/blob/a8031b89636791936fa00c3e64799748572a9e11/git-standup).

```sh
python3 test.py
python3 bench.py --original "$(command -v git-standup)"
```

For a quick comparison add `--repos 25 --runs 3`. The benchmark creates temporary repositories with two recent commits and one stale commit each. It checks matching commit subjects and counts before timing each size, then randomizes command order. All commands use a two-day window and all authors. The parallel setting uses a single worker when there is only one repository. These warm-cache results include process startup and formatting. They do not predict performance on large histories.
