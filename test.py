"""Integration checks using temporary repositories and the local release binary."""
from pathlib import Path
import os
import subprocess
import tempfile

binary = Path(__file__).resolve().with_name("git-yday")
env = {k:v for k,v in os.environ.items() if not k.startswith("GIT_")}
env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
           GIT_AUTHOR_NAME="Ada", GIT_AUTHOR_EMAIL="ada@example.org",
           GIT_COMMITTER_NAME="Ada", GIT_COMMITTER_EMAIL="ada@example.org")

def run(*args, status=0):
    p = subprocess.run(args, capture_output=True, text=True, env=env)
    assert p.returncode == status, (args, p.stderr, p.returncode)
    return p.stdout

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp).resolve()
    for name in ("team/my repo", ".hidden", "empty", "another", "another/nested"):
        path = root / name
        run("git", "init", "-q", path)
        if name != "empty":
            run("git", "-C", path, "commit", "-qm", name, "--allow-empty")
    (root / "link").symlink_to(root / "team/my repo")
    run("git", "-C", root / "another", "worktree", "add", "-q", "--detach", root / "linked")
    result = run(binary, root)
    assert result == run(binary, root, "--jobs", "1")
    assert result.splitlines()[::2] == [str(root / name) for name in ("another", "linked", "team/my repo")]
    assert "my repo" not in run(binary, root, "--depth", "1")
    assert run(binary, root, "--author", "Ada") == result
    assert not run(binary, root, "--author", "Bob")
    assert not run(binary, root, "--since", "2099-01-01")
    for option in ("0", "65", "abc"):
        run(binary, "--jobs", option, status=2)
    run(binary, root / "missing", status=1)
    (root / "bad").mkdir()
    (root / "bad/.git").write_text("invalid")
    assert run(binary, root, status=1) == result
print("Integration checks passed")
