# Policy scan

One copy for the whole fork: every addon module is checked by this scan.

`policy_scan.py` rejects:

- the banned server name, in any case, with any non-letter separators between its letters, through Unicode
  look-alikes (NFKC plus a confusables map), combining marks and zero-width or other invisible characters;
- API keys, AWS key ids, Slack tokens, GitHub tokens and private key blocks;
- absolute paths under the home directory root.

It scans each commit's added lines, added file paths, message, author and committer, and local branch and tag names
and tag messages. Findings name the rule and the location, never the matched text.

The banned words are read only from `POLICY_BANNED_WORDS` (comma separated), set from the Plan policy or a CI secret.
They are never stored in this repository, and the scan stops with an error when the variable is empty.

```sh
python3 tools/policy/policy_scan.py commits origin/main..HEAD
python3 tools/policy/policy_scan.py refs
python3 tools/policy/policy_scan.py text MESSAGE_FILE --label "commit message"
```

Git hooks: copy or link `hooks/commit-msg` and `hooks/pre-push` into `.git/hooks/`.

Tests use a stand-in word: `python3 -m unittest discover -s tools/policy`.
