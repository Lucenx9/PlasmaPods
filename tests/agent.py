"""Run branch policy on temporary repositories and synthetic GitHub events."""
import json
from pathlib import Path
import subprocess
import tempfile

script = Path("scripts/agent").resolve()
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)

    def git(*args):
        return subprocess.check_output(["git", "-c", "user.name=Test", "-c",
                                        "user.email=test@example.org", *args], cwd=root, text=True).strip()

    git("init", "--quiet", "-b", "main")
    git("commit", "--allow-empty", "-qm", "base")
    base = git("rev-parse", "HEAD")
    git("switch", "-qc", "bugfix/issue-12")
    issue = root / ".git/issue.json"
    issue.write_text(json.dumps({"number": 12, "state": "open", "labels": [{"name": "ready-for-agent"}]}))

    def check(ok, branch="bugfix/issue-12"):
        result = subprocess.run([script, "policy", base, branch, str(issue)], cwd=root,
                                capture_output=True, text=True)
        assert result.returncode == (0 if ok else 1), result

    def add(name):
        p = root / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text("test change\n")
        git("add", name)
        git("commit", "-qm", "fixture")

    add("src/battery.rs")
    check(False)
    (root / "tests").mkdir()
    (root / "tests/comment.rs").write_text("// no test here\n")
    git("add", "tests")
    git("commit", "-qm", "comment")
    check(False)
    add("tests/protocol.rs")
    check(True)
    add("CHANGELOG.md")
    check(True)
    check(False, "bugfix/issue-13")
    check(False, "bugfix/issue-typo")
    check(False, "BUGFIX/issue-12")
    check(False, "agents/issue-12")
    approval = issue.read_text()
    issue.write_text(json.dumps({"number": 12, "state": "open", "labels": [
        {"name": "ready-for-agent"}, {"name": "hardware"}]}))
    check(False)
    issue.write_text(json.dumps({"number": 12, "state": "open", "labels": [
        {"name": "ready-for-agent"}, {"name": "area:ci"}]}))
    check(False)
    issue.write_text(approval)
    add(".github/workflows/check.yml")
    check(False)
    git("revert", "--no-edit", "HEAD")
    check(True)
    issue.write_text('{"number":12,"state":"closed","labels":[{"name":"ready-for-agent"}]}')
    check(False)
    issue.write_text('{"number":12,"state":"open","labels":[]}')
    check(False)
    check(True, "maintenance/ci")
    check(True, "bugfix/stale-warning")

    # Run the reviewed local hook against synthetic push destinations.
    hook = script.parent.parent / ".githooks/pre-push"
    if hook.exists():
        installer = script.parent / "agent-hooks"
        local = root / ".git/hooks/pre-commit"
        local.write_text("owner hook")
        assert subprocess.run([installer], cwd=root, capture_output=True).returncode != 0
        assert local.read_text() == "owner hook" and not local.with_name("pre-push").exists()
        local.unlink()
        for _ in range(2):
            subprocess.run([installer], cwd=root, check=True)
        assert local.read_bytes() == hook.with_name("pre-commit").read_bytes()
        hook = root / ".git/hooks/pre-push"
        head = git("rev-parse", "HEAD")
        branch = "refs/heads/bugfix/issue-12"
        def push(target, ok):
            line = f"{branch} {head} refs/heads/{target} {base}\n"
            result = subprocess.run([hook], input=line, cwd=root, text=True, capture_output=True)
            assert result.returncode == (0 if ok else 1), result

        push("bugfix/issue-12", False)
        (root / ".git/plasmapods-verified").write_text("refs/heads/bugfix/issue-13 " + head)
        push("bugfix/issue-12", False)
        (root / ".git/plasmapods-verified").write_text(branch + " " + head)
        push("bugfix/issue-12", True)
        push("main", False)
        push("bugfix/issue-13", False)
        git("switch", "-q", "main")
        legacy = f"refs/heads/agents/issue-12 {head} refs/heads/main {base}\n"
        result = subprocess.run([hook], input=legacy, cwd=root, text=True, capture_output=True)
        assert result.returncode == 1, result
        zero = "0" * 40
        delete = f"(delete) {zero} refs/heads/agents/issue-12 {head}\n"
        result = subprocess.run([hook], input=delete, cwd=root, text=True, capture_output=True)
        assert result.returncode == 0, result
print("Agent scope, issue, regression and branch checks passed")
