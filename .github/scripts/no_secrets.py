#!/usr/bin/env python3
"""Refuse a change that adds a key, token, password or private key file.

Every line a change adds is checked, in every commit of it, not only the
final diff: a key added in one commit and deleted in the next still sits in
the history of the PR. Removed lines are never checked, so cleaning up an old
mistake is always allowed.

Two kinds of rule:
  * provider patterns: the shapes of real tokens (GitHub, AWS, Anthropic,
    OpenAI, Google, Slack, Stripe, Discord, npm, Oracle Cloud, private keys);
  * an assignment rule: a name such as API_TOKEN, secret, password or
    account_id given a long literal value mixing letters and digits.
    A value read from the environment (`$X`, `${{ secrets.X }}`) is fine.
    A line that really holds no secret can say so with `not-a-secret`;
    that marker never silences a provider pattern.

A file whose name is a key or an environment file (.env, .dev.vars, *.pem,
id_ed25519, credentials.json, ...) may not be added at all.

CI runs this from the base branch's checkout (trusted-base.yml), so a PR is
judged by the rules it would change, never by its own copy.

Usage: no_secrets.py BASE_REV HEAD_REV   (each commit in BASE..HEAD)
       no_secrets.py --staged            (the index, for tools/hooks/pre-commit)
Exit 1 and a list of FILE:LINE  RULE on a find; the value itself is never printed.
"""
import math
import re
import subprocess
import sys
from pathlib import PurePosixPath

PROVIDERS = [
    ("private key", re.compile(r"-----BEGIN (?:[A-Z]+ )*PRIVATE KEY( BLOCK)?-----")),
    ("GitHub token", re.compile(r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{36}\b")),
    ("GitHub token", re.compile(r"\bgithub_pat_[A-Za-z0-9_]{60,}")),
    ("AWS access key", re.compile(r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b")),
    ("Anthropic key", re.compile(r"\bsk-ant-[A-Za-z0-9_-]{20,}")),
    ("OpenAI key", re.compile(r"\bsk-(?:proj-|svcacct-)?[A-Za-z0-9_-]{40,}")),
    ("Google API key", re.compile(r"\bAIza[0-9A-Za-z_-]{35}\b")),
    ("Slack token", re.compile(r"\bxox[abprs]-[A-Za-z0-9-]{10,}")),
    ("Stripe key", re.compile(r"\b(?:sk|rk)_live_[A-Za-z0-9]{20,}")),
    ("npm token", re.compile(r"\bnpm_[A-Za-z0-9]{36}\b")),
    ("npm token", re.compile(r"_authToken\s*=\s*[^\s$]{10,}")),
    ("Oracle Cloud user id", re.compile(r"\bocid1\.(?:user|tenancy|credential)\.oc1\.[a-z0-9-]*\.[a-z0-9]{40,}")),
    ("Discord token", re.compile(r"\b[MNO][A-Za-z0-9_-]{23,25}\.[A-Za-z0-9_-]{6}\.[A-Za-z0-9_-]{27,38}\b")),
]

NAME = (r"(?:api[_-]?key|api[_-]?token|auth[_-]?token|auth[_-]?key|access[_-]?key|access[_-]?token|"
        r"secret|password|passwd|private[_-]?key|client[_-]?secret|account[_-]?id|bearer)")
ASSIGN = re.compile(r"(?i)[A-Za-z0-9_.-]*" + NAME + r"[A-Za-z0-9_]*[\"']?\s*(?::=|=|:)\s*[\"']?([A-Za-z0-9_\-+/=.]{20,})")
PLACEHOLDER = re.compile(r"(?i)example|placeholder|changeme|your|dummy|redacted|xxxx|0000|1234|abcd")
ALLOW = "not-a-secret"

KEY_FILES = {".dev.vars", ".netrc", ".pypirc", "credentials.json", "service-account.json",
             "id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"}
KEY_SUFFIXES = (".pem", ".key", ".p12", ".pfx", ".jks", ".keystore", ".ppk", ".tfvars", ".asc")
ENV_OK = (".example", ".sample", ".template")


def entropy(s):
    return -sum(c / len(s) * math.log2(c / len(s)) for c in (s.count(ch) for ch in set(s)))


def discord_shaped(m):
    """The Discord shape also fits dotted names (Foo.LieHom.to_bar): a real token has digits."""
    a, _, c = m.group(0).split(".")
    return any(ch.isdigit() for ch in a) and any(ch.isdigit() for ch in c)


def line_finds(text):
    """The rule names a single added line breaks."""
    found = []
    for name, pat in PROVIDERS:
        for m in pat.finditer(text):
            if name == "Discord token" and not discord_shaped(m):
                continue
            found.append(name)
            break
    if ALLOW not in text:
        for m in ASSIGN.finditer(text):
            v = m.group(1)
            if (any(c.isdigit() for c in v) and any(c.isalpha() for c in v)
                    and not PLACEHOLDER.search(v) and entropy(v) >= 3.5):
                found.append("secret assigned a literal")
                break
    return found


def file_find(path):
    """Why a newly added path may not be added, or None."""
    p = PurePosixPath(path)
    name = p.name.lower()
    if ".oci" in p.parts or ".wrangler" in p.parts or ".ssh" in p.parts:
        return "key folder"
    if name in KEY_FILES:
        return "key file"
    if name.startswith(".env") and not name.endswith(ENV_OK):
        return "environment file"
    if name.endswith(KEY_SUFFIXES):
        return "key file"
    return None


def scan_patch(patch):
    """[(commit, path, line, rule)] for a `git log -p`/`git diff` text with -U0."""
    out = []
    commit, path, new, lineno = "", None, False, 0
    for raw in patch.splitlines():
        if raw.startswith("commit:"):
            commit = raw[7:15]
        elif raw.startswith("diff --git "):
            path, new = None, False
        elif raw.startswith("new file mode"):
            new = True
        elif raw.startswith("+++ "):
            path = raw[6:] if raw.startswith("+++ b/") else None
            if path and new and (why := file_find(path)):
                out.append((commit, path, 0, why))
        elif raw.startswith("@@") and path:
            m = re.search(r"\+(\d+)", raw)
            lineno = int(m.group(1)) if m else 0
        elif raw.startswith("+") and path:
            for rule in line_finds(raw[1:]):
                out.append((commit, path, lineno, rule))
            lineno += 1
    return out


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True,
                          encoding="utf-8", errors="replace").stdout


def main(argv):
    base = ["--no-color", "--no-ext-diff", "--no-textconv", "--no-renames", "-U0", "--diff-filter=AM"]
    if argv == ["--staged"]:
        patch = git("diff", "--cached", *base)
    elif len(argv) == 2:
        patch = git("log", "-p", "--reverse", "--format=commit:%H", *base, f"{argv[0]}..{argv[1]}")
    else:
        print(__doc__, file=sys.stderr)
        return 2
    finds = scan_patch(patch)
    for commit, path, line, rule in finds:
        where = f"{path}:{line}" if line else path
        print(f"{commit + ' ' if commit else ''}{where}  {rule}")
    if finds:
        print("no_secrets: this change adds what looks like a key. Take it out of every commit, "
              "rotate the key if it was ever pushed, and read it from the environment instead. "
              "If a line truly holds no secret, mark it `not-a-secret`.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
