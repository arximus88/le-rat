#!/usr/bin/env python3
# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0
"""Writes the grammar's side of heads.txt as AnTT, and checks that it is current.

    stack/http/heads.py          # fails if Cases.antt is not what heads.txt says
    stack/http/heads.py --write  # writes it

`antt check` on the grammar then proves, for each head, what the first column
says: that `request` reads it with these parts, or refuses it.
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
CASES = os.path.join(HERE, "../../rattle/examples/http/grammar/src/Cases.antt")

HEADER = """\
-- SPDX-License-Identifier: Apache-2.0

-- What `request` does with the request heads in `stack/http/heads.txt`, where the parser of the `http` crate is held to the
-- same list. Written by `stack/http/heads.py --write`, so do not edit it.

from RattleHttp.Requests use computes, request
from std.List use [], ◌++◌, ◌∷◌
from std.Option use none, some
from std.Path use refl, ◌≡◌
from text.TextBytes use bytes
"""


def unescape(text):
    return re.sub(
        r"\\(x..|.)",
        lambda m: {"r": "\r", "n": "\n", "t": "\t", "0": "\0"}.get(m[1]) or chr(int(m[1][1:], 16)),
        text,
    ).encode("latin-1")


def antt_bytes(data):
    """A text of bytes: ASCII in a string, any other byte as its number."""
    parts, text, other = [], "", []
    for b in data:
        if 32 <= b < 127 and b not in b'"\\' or b in (9, 10, 13, 0):
            if other:
                parts.append("[ " + ", ".join(map(str, other)) + " ]")
                other = []
            text += chr(b) if b >= 32 else {9: "\\t", 10: "\\n", 13: "\\r", 0: "\\0"}[b]
        else:
            if text:
                parts.append(f'bytes "{text}"')
                text = ""
            other.append(b)
    if text or not parts and not other:
        parts.append(f'bytes "{text}"')
    if other:
        parts.append("[ " + ", ".join(map(str, other)) + " ]")
    return " ++ ".join(parts)


def render():
    out = [HEADER]
    for n, line in enumerate(open(os.path.join(HERE, "heads.txt"), encoding="utf-8").read().split("\n"), 1):
        if not line or line.startswith("#"):
            continue
        grammar, _, head, *parts = line.split("\t")
        if grammar == "ok":
            method, target, version, *fields = parts
            major, minor = version.split(".")
            names = [f.split("=", 1) for f in fields]
            fields = ",\n".join(
                f"            record {{ name = {antt_bytes(unescape(k))}; value = {antt_bytes(unescape(v))} }}"
                for k, v in names
            )
            fields = f"[\n{fields},\n          ]" if fields else "[]"
            claim = (
                "some\n        (record {\n"
                f"          method = {antt_bytes(unescape(method))};\n"
                f"          target = {antt_bytes(unescape(target))};\n"
                f"          major = {major};\n          minor = {minor};\n"
                f"          fields = {fields};\n        }},\n          [])"
            )
        else:
            assert grammar == "no", line
            claim = "none"
        out.append(
            f"\n-- line {n} of heads.txt\ncase_{n} : request ({antt_bytes(unescape(head))}) ≡ {claim}\n"
            f"unfolding computes\ncase_{n} = refl\n"
        )
    return "".join(out)


if __name__ == "__main__":
    text = render()
    if "--write" in sys.argv:
        with open(CASES, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
    elif not os.path.exists(CASES) or open(CASES, encoding="utf-8").read() != text:
        sys.exit("Cases.antt is not what heads.txt says: run stack/http/heads.py --write")
