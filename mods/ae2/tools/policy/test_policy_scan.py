"""Tests for the policy scan. "quokka" stands in for the banned word; secrets and home paths are assembled at run time.

Run: python3 -m unittest discover -s tools/policy
"""
import io
import os
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fold  # noqa: E402
import policy_scan  # noqa: E402

STAND_IN = "quokka"
HOME = "/" + "home" + "/"
GITHUB_TOKEN = "gh" + "p_" + "A1b2C3d4" * 4
API_KEY = "s" + "k-" + "Zz9" * 9
AWS_KEY = "AK" + "IA" + "ABCDEFGHIJ234567"
PRIVATE_KEY = "-----BEGIN " + "RSA PRIVATE" + " KEY-----"


class FoldTest(unittest.TestCase):
    def setUp(self):
        self.patterns = [fold.word_pattern(STAND_IN)]

    def assertBanned(self, text):
        self.assertIsNotNone(fold.find(self.patterns, text), repr(text))

    def assertClean(self, text):
        self.assertIsNone(fold.find(self.patterns, text), repr(text))

    def test_plain_and_case(self):
        self.assertBanned("the quokka server")
        self.assertBanned("QuOkKa")

    def test_separators_at_every_split_point(self):
        for i in range(1, len(STAND_IN)):
            for sep in ("-", "_", " ", ".", "/", "--__..", "\t", "1", "\u2014"):
                self.assertBanned(STAND_IN[:i] + sep + STAND_IN[i:])
        self.assertBanned("q.u.o.k.k.a")
        self.assertBanned("q u o k k a")

    def test_zero_width_and_invisible_characters(self):
        for zw in ("\u200b", "\u200c", "\u200d", "\u2060", "\ufeff", "\u00ad", "\u180e"):
            self.assertBanned(zw.join(STAND_IN))

    def test_nfkc_forms(self):
        self.assertBanned("\uff51\uff55\uff4f\uff4b\uff4b\uff41")
        self.assertBanned("\U0001d42a\U0001d42e\U0001d428\U0001d424\U0001d424\U0001d41a")
        self.assertBanned("\u24e0\u24e4\u24de\u24da\u24da\u24d0")

    def test_confusable_letters(self):
        self.assertBanned("qu\u043ekk\u0430")
        self.assertBanned("qu\u03bfkk\u03b1")
        self.assertBanned("QU\u041eKK\u0410")
        self.assertBanned("q\u057dokka")
        self.assertBanned("quo\u043a\u03baa")

    def test_combining_marks(self):
        self.assertBanned("q\u0303u\u0308\u00f6kk\u00e1")

    def test_digit_lookalikes(self):
        self.assertBanned("qu0kka")

    def test_everything_at_once(self):
        self.assertBanned("Q\u200b-\uff35_\u043e\u0301 . \U0001d424\u2060k\u0410")

    def test_other_words_are_clean(self):
        self.assertClean("quokkx")
        self.assertClean("qukka")
        self.assertClean("a quick kangaroo")
        self.assertClean("qu\u0447kka")

    def test_word_needs_letters(self):
        with self.assertRaises(ValueError):
            fold.word_pattern("--")


def git(repo, *args, env=None):
    return subprocess.run(["git", "-C", repo, *args], check=True, capture_output=True, text=True, env=env).stdout


class ScanTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = self.tmp.name
        git(self.repo, "init", "-q", "-b", "main")
        git(self.repo, "config", "user.name", "Test")
        git(self.repo, "config", "user.email", "test@example.invalid")
        git(self.repo, "config", "commit.gpgsign", "false")
        git(self.repo, "config", "tag.gpgsign", "false")
        self.commit("README", "hello\n", "Initial")
        self.cwd = os.getcwd()
        os.chdir(self.repo)
        self.env = mock.patch.dict(os.environ, {policy_scan.ENV_VAR: f" other , {STAND_IN} "})
        self.env.start()

    def tearDown(self):
        self.env.stop()
        os.chdir(self.cwd)
        self.tmp.cleanup()

    def commit(self, path, content, message, author="Test"):
        full = os.path.join(self.repo, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w", encoding="utf-8") as f:
            f.write(content)
        git(self.repo, "add", "-A")
        env = dict(os.environ, GIT_AUTHOR_NAME=author)
        git(self.repo, "commit", "-q", "-m", message, env=env)

    def scan(self, *argv, stdin=""):
        err = io.StringIO()
        with redirect_stderr(err), mock.patch("sys.stdin", io.StringIO(stdin)):
            code = policy_scan.main(list(argv))
        return code, err.getvalue()

    def test_clean_range(self):
        self.commit("src/a.rs", "fn main() {}\n", "Add main")
        self.assertEqual(self.scan("commits", "main~1..main"), (0, ""))

    def test_added_line_with_banned_word_reports_location_redacted(self):
        self.commit("src/a.rs", "one\ntwo\n// runs on Q-u-0-k-k-a\n", "Add a")
        code, err = self.scan("commits", "main~1..main")
        self.assertEqual(code, 1)
        self.assertIn("no-server-name", err)
        self.assertIn("src/a.rs:3", err)
        self.assertNotIn("Q-u-0", err)

    def test_removed_line_is_not_flagged(self):
        self.commit("b.txt", f"{STAND_IN}\n", "Add b")
        self.commit("b.txt", "clean\n", "Clean b")
        self.assertEqual(self.scan("commits", "main~1..main")[0], 0)
        self.assertEqual(self.scan("commits", "main~2..main")[0], 1)

    def test_added_line_starting_with_plus_signs(self):
        self.commit("c.txt", "++ " + HOME + "x\n", "Add c")
        code, err = self.scan("commits", "main~1..main")
        self.assertEqual(code, 1)
        self.assertIn("no-home-paths: ", err)
        self.assertIn("c.txt:1", err)

    def test_secrets_and_home_paths(self):
        body = f"{GITHUB_TOKEN}\n{API_KEY}\n{AWS_KEY}\n{PRIVATE_KEY}\npath = '{HOME}someone/x'\n"
        self.commit("d.txt", body, "Add d")
        code, err = self.scan("commits", "main~1..main")
        self.assertEqual(code, 1)
        for rule in ("no-github-tokens", "no-api-keys", "no-private-keys", "no-home-paths"):
            self.assertIn(rule, err)
        self.assertNotIn(GITHUB_TOKEN, err)

    def test_commit_message_and_author(self):
        self.commit("e.txt", "x\n", "Deploy to the qu\u043ekka box", author="Q U O K K A bot")
        code, err = self.scan("commits", "main~1..main")
        self.assertEqual(code, 1)
        self.assertIn("commit message", err)
        self.assertIn("author", err)

    def test_message_split_across_lines(self):
        self.commit("f.txt", "x\n", "Notes\n\nquo-\nkka")
        self.assertEqual(self.scan("commits", "main~1..main")[0], 1)

    def test_file_path(self):
        self.commit("docs/qu_okka.md", "x\n", "Add doc")
        code, err = self.scan("commits", "main~1..main")
        self.assertEqual(code, 1)
        self.assertIn("file path <name redacted>", err)
        self.assertNotIn("qu_okka", err)

    def test_branch_and_tag_names(self):
        self.assertEqual(self.scan("refs")[0], 0)
        git(self.repo, "branch", "feature/QUOKKA-fix")
        code, err = self.scan("refs")
        self.assertEqual(code, 1)
        self.assertIn("ref <name redacted>", err)
        git(self.repo, "branch", "-D", "feature/QUOKKA-fix")
        git(self.repo, "tag", "-a", "v1", "-m", f"Release for {STAND_IN}")
        code, err = self.scan("refs")
        self.assertEqual(code, 1)
        self.assertIn("ref refs/tags/v1 message", err)

    def test_text_mode(self):
        path = os.path.join(self.repo, "MSG")
        with open(path, "w", encoding="utf-8") as f:
            f.write("q\u200buokka\n")
        self.assertEqual(self.scan("text", path, "--label", "commit message")[0], 1)
        self.assertEqual(self.scan("text", "-", stdin="all fine\n"), (0, ""))

    def test_pre_push(self):
        base = git(self.repo, "rev-parse", "HEAD").strip()
        self.commit("g.txt", f"{STAND_IN}\n", "Add g")
        head = git(self.repo, "rev-parse", "HEAD").strip()
        zero = "0" * 40
        self.assertEqual(self.scan("pre-push", stdin=f"refs/heads/main {head} refs/heads/main {base}\n")[0], 1)
        self.assertEqual(self.scan("pre-push", stdin=f"refs/heads/main {base} refs/heads/main {zero}\n")[0], 0)
        self.assertEqual(self.scan("pre-push", stdin=f"refs/heads/main {head} refs/heads/main {zero}\n")[0], 1)
        code, err = self.scan("pre-push", stdin=f"{zero} {zero} refs/heads/{STAND_IN} {base}\n")
        self.assertEqual(code, 1)
        self.assertIn("push to <name redacted>", err)

    def test_missing_env_fails_loudly(self):
        with mock.patch.dict(os.environ, {policy_scan.ENV_VAR: " , "}):
            with self.assertRaises(SystemExit) as raised:
                policy_scan.main(["refs"])
        self.assertIn(policy_scan.ENV_VAR, str(raised.exception.code))


if __name__ == "__main__":
    unittest.main()
