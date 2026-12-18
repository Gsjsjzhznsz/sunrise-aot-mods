"""Policy scan: rejects the banned server name (any spelling or look-alike), secrets, tokens and absolute home paths.

Scans every commit's added lines and file paths, its message and its author and committer, plus local branch and tag
names and tag messages. The banned words come only from the POLICY_BANNED_WORDS environment variable (comma separated),
so the name is never written into the repository. Matches are reported by location with the text redacted.

  python3 tools/policy/policy_scan.py commits main..HEAD     # any git rev-list arguments
  python3 tools/policy/policy_scan.py refs                   # local branch and tag names, tag messages
  python3 tools/policy/policy_scan.py text FILE [--label L]  # a file or '-' for stdin, e.g. a commit message
  python3 tools/policy/policy_scan.py pre-push               # git pre-push hook: reads its ref lines on stdin
"""
import argparse
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fold  # noqa: E402

ENV_VAR = "POLICY_BANNED_WORDS"
ZERO_SHA = re.compile(r"^0+$")
RULES = [
    ("no-api-keys", re.compile(r"(sk-[A-Za-z0-9_-]{20,}|AKIA[0-9A-Z]{16}|xox[baprs]-[A-Za-z0-9-]{10,})")),
    ("no-github-tokens", re.compile(r"(ghp_|gho_|ghu_|ghs_|ghr_|github_pat_)[A-Za-z0-9_]{20,}")),
    ("no-home-paths", re.compile(r"/home(?=/)")),
    ("no-private-keys", re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----")),
]


class Scanner:
    def __init__(self, banned_words):
        self.patterns = [fold.word_pattern(w) for w in banned_words]
        self.findings = []

    def check(self, text, where, secrets=True):
        if fold.find(self.patterns, text):
            self.findings.append(f"no-server-name: {where}")
        if secrets:
            self.findings.extend(f"{rule}: {where}" for rule, pattern in RULES if pattern.search(text))

    def shown(self, name):
        """A path or ref name for a report line, hidden when it holds a banned word."""
        return "<name redacted>" if fold.find(self.patterns, name) else name


def banned_words_from_env():
    raw = os.environ.get(ENV_VAR, "")
    words = [w.strip() for w in raw.split(",") if w.strip()]
    if not words:
        sys.exit(f"policy: {ENV_VAR} is not set; it holds the banned words (comma separated) from the Plan policy")
    return words


def git(*args, stdin=None):
    out = subprocess.run(["git", *args], input=stdin, capture_output=True, check=True)
    return out.stdout.decode("utf-8", errors="replace")


HUNK = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@")
COMMIT_FORMAT = "%x1e%H%x1f%an%x1f%ae%x1f%cn%x1f%ce%x1f%B%x1f"


def scan_patch(scanner, sha, patch):
    path, line_no, in_header = None, 0, False
    for line in patch.splitlines():
        if line.startswith("diff --git "):
            path, in_header = None, True
        elif in_header and line.startswith("+++ "):
            path = None if line[4:] == "/dev/null" else line[4:].removeprefix("b/")
            if path:
                scanner.check(path, f"{sha[:12]} file path {scanner.shown(path)}", secrets=False)
        elif m := HUNK.match(line):
            line_no, in_header = int(m.group(1)), False
        elif not in_header and line.startswith("+") and path:
            scanner.check(line[1:], f"{sha[:12]} {scanner.shown(path)}:{line_no}")
            line_no += 1


def scan_commits(scanner, rev_args):
    log = git("-c", "core.quotePath=false", "log", f"--format={COMMIT_FORMAT}", "-p", "-U0", "--no-color", "--no-ext-diff", "--no-renames",
              "--diff-merges=first-parent", *rev_args, "--")
    for record in log.split("\x1e")[1:]:
        sha, an, ae, cn, ce, message, patch = record.split("\x1f", 6)
        scanner.check(message, f"{sha[:12]} commit message")
        scanner.check(f"{an} <{ae}>", f"{sha[:12]} author", secrets=False)
        scanner.check(f"{cn} <{ce}>", f"{sha[:12]} committer", secrets=False)
        scan_patch(scanner, sha, patch)


def scan_refs(scanner):
    refs = git("for-each-ref", "--format=%(refname)%1f%(contents)%1e", "refs/heads", "refs/tags")
    for record in refs.split("\x1e"):
        if not record.strip():
            continue
        name, contents = record.lstrip("\n").split("\x1f", 1)
        scanner.check(name, f"ref {scanner.shown(name)}")
        if name.startswith("refs/tags/") and contents.strip():
            scanner.check(contents, f"ref {scanner.shown(name)} message")


def scan_pre_push(scanner, lines):
    for line in lines:
        parts = line.split()
        if len(parts) != 4:
            continue
        local_ref, local_sha, remote_ref, remote_sha = parts
        scanner.check(remote_ref, f"push to {scanner.shown(remote_ref)}", secrets=False)
        if ZERO_SHA.match(local_sha):
            continue
        scanner.check(local_ref, f"push of {scanner.shown(local_ref)}", secrets=False)
        if ZERO_SHA.match(remote_sha):
            scan_commits(scanner, [local_sha, "--not", "--remotes"])
        else:
            scan_commits(scanner, [f"{remote_sha}..{local_sha}"])
        if local_ref.startswith("refs/tags/") and git("cat-file", "-t", local_ref).strip() == "tag":
            scanner.check(git("cat-file", "tag", local_ref), f"tag {scanner.shown(local_ref)} message")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="mode", required=True)
    commits = sub.add_parser("commits", help="scan commits selected by git rev-list arguments")
    commits.add_argument("rev_args", nargs="+")
    sub.add_parser("refs", help="scan local branch and tag names and tag messages")
    text = sub.add_parser("text", help="scan a file, or '-' for stdin")
    text.add_argument("file")
    text.add_argument("--label", default=None)
    sub.add_parser("pre-push", help="git pre-push hook: reads '<local ref> <sha> <remote ref> <sha>' lines on stdin")
    args = parser.parse_args(argv)

    scanner = Scanner(banned_words_from_env())
    if args.mode == "commits":
        scan_commits(scanner, args.rev_args)
    elif args.mode == "refs":
        scan_refs(scanner)
    elif args.mode == "text":
        if args.file == "-":
            content = sys.stdin.read()
        else:
            with open(args.file, encoding="utf-8", errors="replace") as f:
                content = f.read()
        scanner.check(content, args.label or args.file)
    else:
        scan_pre_push(scanner, sys.stdin.read().splitlines())

    for finding in dict.fromkeys(scanner.findings):
        print(f"policy: {finding}", file=sys.stderr)
    return 1 if scanner.findings else 0


if __name__ == "__main__":
    sys.exit(main())
