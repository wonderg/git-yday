import argparse
import collections
import os
import pathlib
import platform
import random
import re
import shutil
import statistics
import subprocess
import tempfile
import time

TOKENS = re.compile(rb"\bfixture_(?:recent|stale)_\d+_\d+\b")

def run(command, cwd, env):
    p = subprocess.run(command, cwd=cwd, env=env, capture_output=True)
    if p.returncode:
        raise RuntimeError(f"{command} exited {p.returncode}\n{p.stderr.decode(errors='replace')}")
    return p.stdout

def create_fixture(root, n, env):
    expected = collections.Counter()
    now = int(time.time())
    for i in range(n):
        repo = root / f"repo-{i:03d}"
        repo.mkdir()
        run(["git", "init", "-q"], repo, env)
        run(["git", "config", "user.name", "Benchmark Author"], repo, env)
        run(["git", "config", "user.email", "bench@example.invalid"], repo, env)
        for j in range(3):
            kind = "stale" if j == 0 else "recent"
            subject = f"fixture_{kind}_{i:03d}_{j}"
            stamp = now - (7 * 86400 if j == 0 else 3600 - j)
            date = f"@{stamp} +0000"
            commit_env = {**env, "GIT_AUTHOR_DATE": date, "GIT_COMMITTER_DATE": date}
            run(["git", "commit", "-q", "--allow-empty", "-m", subject], repo, commit_env)
            if j:
                expected[subject.encode()] += 1
    return expected

def main():
    parser = argparse.ArgumentParser(description="Benchmark git-yday against nilbuild/git-standup")
    parser.add_argument("--original", default=shutil.which("git-standup"))
    parser.add_argument("--candidate", default="./git-yday")
    parser.add_argument("--repos", type=int, nargs="+", default=[1, 25, 100])
    parser.add_argument("--runs", type=int, default=9)
    parser.add_argument("--jobs", type=int, default=8)
    args = parser.parse_args()
    if not args.original:
        parser.error("pass --original /path/to/nilbuild/git-standup")
    if min(args.repos) < 1 or args.runs < 1 or not 2 <= args.jobs <= 64:
        parser.error("use positive repo counts and runs, and 2–64 jobs")
    original = str(pathlib.Path(args.original).resolve(strict=True))
    candidate = str(pathlib.Path(args.candidate).resolve(strict=True))

    env = {
        k: v for k, v in os.environ.items()
        if not k.startswith(("GIT_", "BASH_FUNC_")) and k != "BASH_ENV"
    }
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, LC_ALL="C", TZ="UTC")
    rng = random.Random(42)
    print(f"{platform.platform()} | {run(['git', '--version'], None, env).decode().strip()}")
    print(f"Median wall-clock time, {args.runs} warm runs per command and size.")
    print("repos  bash(ms)  rust-1(ms)  rust-par(ms)  bash/rust-par")
    for n in args.repos:
        with tempfile.TemporaryDirectory(prefix="git-yday-bench-") as tmp:
            root = pathlib.Path(tmp)
            expected = create_fixture(root, n, env)
            cwd = root / "repo-000" if n == 1 else root
            base = [candidate, str(cwd), "--since", "2 days ago", "--author", ".*", "--depth", "2"]
            commands = {
                "bash": ["bash", original, "-a", "all", "-d", "2", "-m", "3"],
                "rust-1": [*base, "--jobs", "1"],
                "rust-par": [*base, "--jobs", str(args.jobs)],
            }
            samples = {name: [] for name in commands}
            # Verify duplicates, missing commits and stale commits before collecting timings.
            for name, command in commands.items():
                actual = collections.Counter(TOKENS.findall(run(command, cwd, env)))
                if actual != expected:
                    raise RuntimeError(f"{name} returned a different commit set for {n} repos; no timings")
            for _ in range(args.runs):
                order = list(commands)
                rng.shuffle(order)
                for name in order:
                    t0 = time.perf_counter()
                    run(commands[name], cwd, env)
                    samples[name].append((time.perf_counter() - t0) * 1000)
            a, b, c = (statistics.median(samples[name]) for name in commands)
            print(f"{n:5} {a:9.2f} {b:11.2f} {c:13.2f} {a/c:14.2f}x", flush=True)

if __name__ == "__main__":
    main()

