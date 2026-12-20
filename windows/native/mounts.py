# Copyright 2026 Anthropic PBC
# SPDX-License-Identifier: Apache-2.0
# Modified: ported from Bash and awk to Python for native Windows.

"""Native port of the mount and model preparation steps of the Rattle bootstrap.

Ports reference/mounts/generate.sh --check, bootstrap/mounts/generate.sh (with types.awk) and
write_call_table, model_header and model_body of bootstrap/steps.sh.

    python -B mounts.py [--out PATH] [--check]

Writes PATH/x86-model, PATH/call-table and PATH/mounts; PATH is repo/rattle/build by default.
Every input is validated before anything is written. --check writes nothing: it validates the
inputs and compares whichever of the three trees already exist.

The mounts' antt-project.json files are byte for byte upstream's, so their "../../../" library
paths resolve only when PATH is at the default place. Another PATH is for comparison.
"""
from __future__ import annotations

import argparse
import ast
from functools import cache
from hashlib import sha256
import os
from pathlib import Path
import re
import shutil
import sys

from sources import BUILD, ROOT, put

BOOTSTRAP = ROOT / "bootstrap/mounts"
REFERENCE = ROOT / "reference/mounts"
CALL_LOCK = ROOT / "logic/linux/table/model.lock"
MODEL_LOCK = ROOT / "compiler/backend/refinement/model/source/model.lock"
TREES = ("x86-model", "call-table", "mounts")

# A tree maps a relative path to a file's bytes, or to the source file that a symlink there leads to.
Tree = dict[str, "bytes | Path"]


class Invalid(Exception):
    pass


def text_of(path: Path) -> str:
    # Unlike sources.read, this keeps carriage returns as they are.
    return path.read_bytes().decode("utf-8")


def lines_of(text: str) -> list[str]:
    """The lines as awk and sed see them."""
    lines = text.split("\n")
    return lines[:-1] if lines[-1] == "" else lines


def fields(line: str) -> list[str]:
    return re.findall(r"[^ \t\n]+", line)


# ---- reference/mounts/generate.sh --check


def reference_constants(path: Path, prefix: str, names: list[str]) -> str:
    result = "from Prim.Native.Nat use ℕ\n"
    lines = lines_of(text_of(path))
    for name in names:
        pattern = rf"^pub.* const {name}: \w+ = ([0-9<* ()-]+);$"
        found = [m[1] for line in lines
                 if (m := re.match(pattern, line.replace("u32::MAX", "(1 << 32) - 1", 1), re.ASCII))]
        if len(found) != 1:
            raise Invalid(f"{path}: expected one constant {name}, found {len(found)}")
        result += f"\nabbrev pub {prefix}{name} : ℕ\n{prefix}{name} = {arithmetic(found[0], {})}\n"
    return result


def reference_types(path: Path, prefix: str, names: str) -> str:
    def type_of(it):
        if re.match(r"u([0-9]|size)", it):
            return "ℕ"
        return "ℤ" if re.match(r"i[0-9]", it) else prefix + it

    result, name = [], ""
    for line in lines_of(text_of(path)):
        if line.startswith("}"):
            name = ""
        line = re.sub(r"^pub(\(crate\))? ", "", line)
        words = fields(line)
        if re.match(r"(enum|struct) ", line) and len(words) > 1 and re.search(f"^({names})$", words[1]):
            name = prefix + words[1]
            result.append(f"\npub {'data' if words[0] == 'enum' else 'record'} {name} : Type 0 where")
            continue
        if not name or re.match(r" *(//|#|$)", line):
            continue
        words = fields(re.sub(r"[(),:]|= [0-9]+", " ", line))
        first, second, third, *_ = words + ["", "", ""]
        if first == "pub":
            result.append(f"  pub {second} : {type_of(third)}")
        else:
            result.append(f"  {first} :" + "".join(f" {type_of(w)} →" for w in words[1:]) + f" {name}")
    return "".join(line + "\n" for line in result)


def check_module(path: Path, body: str) -> None:
    """The file has, after any license header, exactly what the generator prints."""
    data = path.read_bytes()
    start = re.search(rb"^-- Written by", data, re.M)
    expected = ("-- Written by generate.sh.\n\n" + body).rstrip("\n") + "\n"
    if not start or data[start.start():] != expected.encode("utf-8"):
        raise Invalid(f"{path} is out of date (upstream: run reference/mounts/generate.sh)")


def check_reference() -> None:
    limits = ROOT / "compiler/limits/src/lib.rt"
    syntax = ROOT / "compiler/syntax/src"
    instruction = ROOT / "compiler/backend/x86/assembler/src/instruction.rt"
    check_module(REFERENCE / "assembler_types/src/Lib.antt",
                 "from Prim.Native.Nat use ℕ\nfrom RattleIntegers.Integer use ℤ\n"
                 + reference_types(instruction, "instruction-", ".*"))
    check_module(REFERENCE / "syntax_types/src/Lib.antt",
                 "from Prim.Native.Nat use ℕ\n"
                 + reference_types(syntax / "antt_text.rt", "antt_text-", "Mode")
                 + reference_types(syntax / "parser/item_text.rt", "parser-item_text-", "Part")
                 + reference_types(syntax / "token.rt", "token-", "TokenKind"))
    check_module(REFERENCE / "syntax/src/TheConstants.antt",
                 reference_constants(syntax / "operator.rt", "operator-",
                                     ["ASSIGNMENT", "RANGE", "COMPARISON", "CAST", "PREFIX"]))
    check_module(REFERENCE / "limits/src/TheConstants.antt",
                 reference_constants(limits, "", ["MAX_FILE_BYTES", "MAX_IDS", "TUPLE_WIDTH", "DEFAULT_TYPE_DEPTH",
                                                  "DEFAULT_SEARCH_DEPTH", "DEFAULT_MACRO_DEPTH"]))


# ---- The model of x86, and its table of system calls


def model_split(data: bytes) -> tuple[bytes, bytes]:
    """model_header and model_body of bootstrap/steps.sh."""
    lines = re.findall(rb"[^\n]*\n|[^\n]+\Z", data)
    for number, line in enumerate(lines, 1):
        line = line.removesuffix(b"\n")
        if (number == 1 and not line.startswith(b"-- Copyright ")) or not re.fullmatch(rb"--( [^\r]*)?", line):
            break
        if re.match(rb"-- (SPDX-License-Identifier: |Modified by )", line):
            header = b"".join(l.removesuffix(b"\n") + b"\n" for l in lines[:number])
            return header, b"".join(lines[number:])
    return b"", data


def locked_files(lock: Path, model: Path):
    """Yields (path parts, license header, body) for each file of a lock, once its sum is right."""
    entries = lines_of(text_of(lock))
    if not entries:
        raise Invalid(f"{lock} lists nothing")
    for entry in entries:
        match = re.fullmatch(r"([0-9a-f]{64})  ([\w./-]+)", entry, re.ASCII)
        parts = match[2].split("/") if match else []
        if len(parts) < 4 or any(part in ("", ".", "..") for part in parts):
            raise Invalid(f"{lock}: bad line {entry!r}")
        header, body = model_split((model / match[2]).read_bytes())
        if sha256(body).hexdigest() != match[1]:
            raise Invalid(f"{match[2]} in the model of x86 differs from {lock}")
        yield parts, header, body


def x86_model(model: Path) -> Tree:
    tree: Tree = {}
    headers = []
    for parts, header, body in locked_files(MODEL_LOCK, model):
        name = "/".join([parts[0], *parts[3:]])
        if name in tree:
            raise Invalid(f"{MODEL_LOCK}: {name} is listed twice")
        headers.append(name.encode() + b":\n" + header + b"\n")
        tree[name] = body
    tree["HEADERS"] = b"".join(headers)
    return tree


def call_table(model: Path) -> Tree:
    tree: Tree = {}
    headers, modules = [], []
    for parts, header, body in locked_files(CALL_LOCK, model):
        module = "/".join(parts[3:])
        modules.append(module)
        headers.append(module.encode() + b":\n" + header + b"\n")
        tree["src/" + module] = re.sub(rb"\bX86(?:User)?\.([A-Z])", rb"RattleCallTable.\1", body)
    for module in modules:
        parent = "src"
        for part in module.removesuffix(".antt").split("/"):
            if parent + ".antt" not in tree:
                line = f"pub mod {part}".encode()
                current = tree.get(parent + "/Lib.antt", b"")
                if line not in current.split(b"\n"):
                    tree[parent + "/Lib.antt"] = current + line + b"\n"
            parent += "/" + part
    tree["HEADERS"] = b"".join(headers)
    return tree


# ---- Types and constants (bootstrap/mounts)


def arithmetic(expression: str, names: dict[str, int]) -> int:
    """Bash's $(( )), for the operators that the sources use: 64-bit, and / truncates."""
    def value(node):
        match node:
            case ast.Constant(value=int(number)):
                result = number
            case ast.Name(id=name) if name in names:
                result = names[name]
            case ast.UnaryOp(op=ast.USub(), operand=operand):
                result = -value(operand)
            case ast.UnaryOp(op=ast.UAdd(), operand=operand):
                result = value(operand)
            case ast.BinOp(left=left, op=op, right=right):
                a, b = value(left), value(right)
                match op:
                    case ast.Add():
                        result = a + b
                    case ast.Sub():
                        result = a - b
                    case ast.Mult():
                        result = a * b
                    case ast.Div() if b:
                        result = abs(a) // abs(b) * (1 if (a < 0) == (b < 0) else -1)
                    case ast.LShift() if 0 <= b < 64:
                        result = a << b
                    case _:
                        raise Invalid(f"can't compute {expression!r}")
            case _:
                raise Invalid(f"can't compute {expression!r}")
        return (result + 2**63) % 2**64 - 2**63

    try:
        return value(ast.parse(expression.strip(), mode="eval").body)
    except SyntaxError as error:
        raise Invalid(f"can't compute {expression!r}") from error


def constants(prefix: str, path: Path, names: dict[str, int]) -> str:
    """The unsigned constants of a file. Each is added to names, for later ones to use."""
    result = ""
    for line in lines_of(text_of(path)):
        line = re.sub(r" as [a-z0-9]+", "", line)
        for theirs, ours in (("u32::MAX", "((1<<32)-1)"), ("i32::MAX", "((1<<31)-1)"),
                             ("i64::MAX", "((1<<62)-1+(1<<62))")):
            line = line.replace(theirs, ours, 1)
        count = 1
        while count:
            line, count = re.subn(r"\b((0x)?[0-9a-f]+)_([0-9a-f])", r"\1\3", line, count=1, flags=re.ASCII)
        match = re.fullmatch(r"(pub )?const ([A-Z0-9_]+): u[a-z0-9]+ = (.*);", line)
        if not match:
            continue
        name, expression = match[2], match[3].strip(" \t")
        if not re.fullmatch(r"[A-Za-z0-9_ ()<*/+-]+", expression):
            raise Invalid(f"{path}: can't compute {name}")
        names[name] = arithmetic(expression, names)
        if names[name] < 0:
            raise Invalid(f"{path}: {name} needs over 63 bits")
        result += f"\nabbrev pub {prefix}{name} : ℕ\n{prefix}{name} = {names[name]}\n"
    return result


def file_prefix(path: str) -> str:
    path = path.removeprefix("src/")
    return "" if path == "lib.rt" else (path.removesuffix(".rt") + "-").replace("/", "-")


def translate_types(lines: list[str]) -> str:
    """bootstrap/mounts/types.awk: enums and structs as antt's types, each after those that it uses."""
    body, kind, named, parameter, variant = {}, {}, {}, {}, set()
    order, uses_of = [], {}
    prefix = wanted = name = held = ""
    for line in lines:
        if line.startswith("#file "):
            words = fields(line)
            prefix, wanted = words[1][:-1], f"^({words[2]})$"
            continue
        line = re.sub(r"pub(\(crate\))? ", "", re.sub(r" *//.*", "", line, count=1))
        if line.startswith("}"):
            name = ""
        if re.match(r"(enum|struct) ", line):
            head = re.split(r"[<>]", fields(line)[1]) + [""]
            if not re.search(wanted, head[0]):
                continue
            name = head[0]
            order.append(name)
            kind[name] = fields(line)[0]
            named[name] = prefix + name
            if head[1]:
                parameter[name] = f" ({head[1]} : Type 0)"
            continue
        if not name or re.match(r" *(#|$)", line):
            continue
        held += " " + line
        if kind[name] == "enum" and re.search(r"\{[^}]*$", held):
            continue
        held = re.sub(r"[(){},]|= [0-9]+", " ", held)
        if kind[name] == "struct":
            held = held.replace(":", "", 1)
        words = fields(held)
        if kind[name] == "enum":
            variant.add(words[0] if words else "")
        for word in words[1:]:
            uses_of[name, re.sub(r"Vec<|>", "", word)] = True
        body[name] = body.get(name, "") + held + "\n"
        held = ""

    uses: dict[str, set[str]] = {}
    for user, used in uses_of:
        if used in kind:
            uses.setdefault(used, set()).add(user)
    for name in order:
        if named[name] in variant:
            named[name] += "-Type"

    def antt_type(it):
        if re.match(r"u([0-9]|size)", it) or it == "ItemId":
            return "ℕ"
        if re.match(r"i[0-9]", it):
            return "ℤ"
        if it == "bool":
            return "Bool"
        if re.fullmatch(r"Vec<.*>", it):
            return "List " + antt_type(it[4:-1])
        return named[it] if it in named else "the-" + it if it in variant else it

    result, emitted = [], set()

    def emit(name):
        if name in emitted:
            return
        emitted.add(name)
        for word in re.split(r"[^A-Za-z0-9_]+", body.get(name, "")):
            if name in uses.get(word, ()):
                emit(word)
        data = kind[name] == "enum"
        result.append(f"\npub {'data' if data else 'record'} {named[name]}{parameter.get(name, '')} : Type 0 where")
        for line in body.get(name, "").split("\n")[:-1]:
            words = fields(line)
            if not data:
                words += ["", ""]
                result.append(f"  pub {words[0]} : {antt_type(words[1])}")
                continue
            text = f"  {words[0] if words else ''} :"
            rest = iter(words[1:])
            for word in rest:
                if word.endswith(":"):
                    text += f" ({word[:-1]} : {antt_type(next(rest, ''))}) →"
                else:
                    text += f" {antt_type(word)} →"
            result.append(f"{text} {named[name]}")

    for name in order:
        emit(name)
    return "".join(line + "\n" for line in result)


def sources_entries() -> list[tuple[str, str, str, str]]:
    """(crate, kind, path, names) of each line of bootstrap/mounts/sources."""
    entries = []
    for line in lines_of(text_of(BOOTSTRAP / "sources")):
        words = line.split(None, 3)
        if words:
            entries.append(tuple(words + [""] * (4 - len(words))))
    return entries


def write_types(crate: str, folder: Path, entries, names: dict[str, int]) -> str:
    result = ("from Prim.Native.Nat use ℕ\nfrom RattleIntegers.Integer use ℤ\n"
              "from std.Bool use Bool\nfrom std.List use List\n")
    stand_in = BOOTSTRAP / "stand-ins" / crate / "types.antt"
    hand = lines_of(text_of(stand_in)) if stand_in.is_file() else []
    imports = [line for line in hand if re.match(r"(from|use) ", line)]
    result += "".join(line + "\n" for line in imports)
    stream = "".join(f"#file {file_prefix(file)}. {wanted}\n" + text_of(folder / file)
                     for owner, kind, file, wanted in entries if (owner, kind) == (crate, "types"))
    result += translate_types(lines_of(stream))
    result += "".join(line + "\n" for line in hand if line not in imports)
    for owner, kind, file, _ in entries:
        if (owner, kind) == (crate, "constants"):
            result += constants(file_prefix(file), folder / file, names)
    return result


# ---- Modules


@cache
def listing_of(directory: Path) -> frozenset[str]:
    return frozenset(os.listdir(directory)) if directory.is_dir() else frozenset()


def is_file(path: Path) -> bool:
    """Like [ -f ] on Linux: the case of each name below the rattle folder has to match."""
    parent = ROOT
    for part in path.relative_to(ROOT).parts:
        if part not in listing_of(parent):
            return False
        parent /= part
    return path.is_file()


def libraries() -> dict[str, str]:
    """The folder of each library that a mount may name."""
    for folder in ("antt/lib", "antt/port"):
        if not (ROOT / folder).is_dir():
            raise Invalid(f"{ROOT / folder} is not a folder; is the repository checked out without symlinks?")
    found: dict[str, str] = {}
    for top in ("logic", "compiler", "antt/lib", "antt/port"):
        for parent, _, names in os.walk(ROOT / top, followlinks=True):
            if "antt-project.json" not in names:
                continue
            folder = Path(parent).relative_to(ROOT).as_posix()
            if "/tests/" in f"{folder}/antt-project.json":
                continue
            match = re.search(r'"name": *"([^"\n]*)', text_of(Path(parent) / "antt-project.json"))
            if not match or not match[1]:
                raise Invalid(f"{folder}/antt-project.json has no name")
            if match[1] in found:
                raise Invalid(f"{folder} and {found[match[1]]} are both named {match[1]}")
            found[match[1]] = folder
    return found


def mounts() -> Tree:
    entries = sources_entries()
    folder = {crate: ROOT / path for crate, kind, path, _ in entries if kind == "folder"}
    library = libraries()
    seen: dict[tuple[str, str], Path] = {}

    def locate(crate, path):
        lemma = path.removeprefix("Lemmas/")
        for file, only_lemmas in ((BOOTSTRAP / f"stand-ins/{crate}/specs/{path}.antt", False),
                                  (folder[crate] / f"specs/{path}.antt", False),
                                  (folder[crate] / f"lemmas/{lemma}.antt", True)):
            if is_file(file) and (not only_lemmas or path.startswith("Lemmas/")):
                return file

    def add(crate, parts):
        if crate not in folder:
            raise Invalid(f"{crate} has no folder in {BOOTSTRAP / 'sources'}")
        path, file = "", None
        for part in parts:
            found = locate(crate, f"{path}/{part}" if path else part)
            if not found:
                break
            path, file = f"{path}/{part}" if path else part, found
        if file and (crate, path) not in seen:
            seen[crate, path] = file
            follow(crate, path, file)

    def follow(crate, path, file):
        lines = lines_of(text_of(file))
        used = {it for line in lines
                for it in re.findall(r"\bRattle\.[a-z0-9_]+\.specs[.A-Za-z0-9]*", line, re.ASCII)}
        for it in sorted(used):
            it = it.removeprefix("Rattle.")
            add(it.split(".")[0], [p for p in it.split(".specs", 1)[1].split(".") if p])
        for line in lines:
            if match := re.fullmatch(r"(pub )?mod (\w+)( +--.*)?", line, re.ASCII):
                add(crate, [*path.split("/"), match[2]])

    for line in lines_of(text_of(BOOTSTRAP / "modules")):
        if not line.startswith("#"):
            for module in fields(line):
                crate, _, rest = module.partition(".")
                add(crate, rest.split("."))

    tree: Tree = {}
    # A module that is only on the way to another just declares it.
    declared: dict[str, set[str]] = {}
    for (crate, module), file in seen.items():
        path = "specs/" + module
        tree[f"{crate}/src/{path}.antt"] = file
        while "/" in path:
            parent, child = path.rsplit("/", 1)
            if (crate, parent.removeprefix("specs/")) not in seen:
                declared.setdefault(f"{crate}/src/{parent}.antt", set()).add(f"pub mod {child}\n")
            path = parent
    for file, lines in declared.items():
        tree[file] = "".join(sorted(lines)).encode("utf-8")

    limit_names: dict[str, int] = {}
    constants("", ROOT / "compiler/limits/src/lib.rt", limit_names)
    for crate, crate_folder in folder.items():
        src = f"{crate}/src/"
        if any(owner == crate and kind in ("types", "constants") for owner, kind, _, _ in entries):
            tree[src + "types.antt"] = write_types(crate, crate_folder, entries, dict(limit_names)).encode("utf-8")
        modules = sorted(name[len(src):-len(".antt")] for name in tree
                         if name.startswith(src) and name.endswith(".antt") and "/" not in name[len(src):])
        tree[src + "Lib.antt"] = "".join(f"pub mod {m}\n" for m in modules).encode("utf-8")

        used = set()
        for name, content in tree.items():
            if name.startswith(src):
                content = content.read_bytes() if isinstance(content, Path) else content
                for match in re.finditer(rb"\bRattle\.[a-z0-9_]+\.|\b(?:Rattle[A-Za-z0-9]+|X86|X86User|std|native"
                                         rb"|text|reals|mathlib|seplogic)\.[A-Z]", content):
                    used.add(re.sub(r"\.[A-Z]?$", "", match[0].decode("ascii")))
        mounted = [(f"Rattle.{crate}", ".")]
        for name in sorted(used):
            if name.startswith("Rattle."):
                if name != f"Rattle.{crate}":
                    mounted.append((name, "../" + name.removeprefix("Rattle.")))
            elif name in library:
                mounted.append((name, "../../../" + library[name]))
        tree[f"{crate}/antt-project.json"] = (
            f'{{\n  "name": "Mounted_{crate}",\n  "mounts": {{\n'
            + ",\n".join(f'    "{name}": "{path}"' for name, path in mounted)
            + '\n  },\n  "native-extensions": ["nat", "char", "string"]\n}\n').encode("utf-8")

    # The runtime's routines, as data
    tree["listing/src/Listing.antt"] = BOOTSTRAP / "listing/Listing.antt"
    for module in ("Inputs", "Launch", "Routines", "Vdso"):
        content = (folder["runtime"] / f"specs/{module}.antt").read_bytes()
        content = b"".join(
            re.sub(rb"Rattle\.runtime\.specs\.", b"RattleListing.",
                   re.sub(rb"Rattle\.assembler\.specs\.Assembler\b", b"RattleListing.Listing", line, count=1), count=1)
            for line in re.findall(rb"[^\n]*\n|[^\n]+\Z", content))
        tree[f"listing/src/{module}.antt"] = content
    tree["listing/src/Lib.antt"] = "".join(
        f"pub mod {m}\n" for m in ("Inputs", "Launch", "Listing", "Routines", "Vdso")).encode("utf-8")
    tree["listing/antt-project.json"] = b"".join(
        line.replace(b"Mounted_runtime", b"RattleListing", 1)
        for line in tree["runtime/antt-project.json"].splitlines(keepends=True)
        if not re.search(rb'"Rattle.runtime"', line))
    return tree


# ---- Writing and comparing


def link_text(target: Path, link: Path) -> str:
    return os.path.relpath(target.resolve(strict=True), link.parent)


def differences(tree: Tree, folder: Path) -> list[str]:
    """How an existing folder differs from a tree. Symlinks are compared by their text."""
    if folder.is_symlink() or not folder.is_dir():
        return ["(not a folder)"]
    parents = {name.rsplit("/", i)[0] for name in tree for i in range(1, name.count("/") + 1)}
    result, met = [], set()
    for parent, dirs, names in os.walk(folder):
        for name in dirs + names:
            path = Path(parent) / name
            relative = path.relative_to(folder).as_posix()
            met.add(relative)
            expected = tree.get(relative)
            if path.is_symlink():
                same = isinstance(expected, Path) and os.readlink(path) == link_text(expected, path)
            elif path.is_dir():
                same = relative in parents
            else:
                same = isinstance(expected, bytes) and path.read_bytes() == expected
            if not same:
                result.append(relative)
    return sorted(result + [name for name in tree if name not in met])


def write_tree(tree: Tree, folder: Path, final: Path) -> None:
    """Writes into folder, which will be renamed to final, its neighbour."""
    folder.mkdir(parents=True)
    for name, content in sorted(tree.items()):
        path = folder / name
        if isinstance(content, bytes):
            put(path, content)
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        try:
            os.symlink(link_text(content, final / name), path)
        except OSError as error:
            if getattr(error, "winerror", None) == 1314:
                raise Invalid("Windows denied a symlink: turn on Developer Mode") from error
            raise


def replace(tree: Tree, final: Path) -> bool:
    """An unchanged folder stays as it is, since another antt may be reading it."""
    new, old = (final.with_name(final.name + suffix) for suffix in (".new", ".old"))
    for leftover in (new, old):
        if leftover.exists():
            shutil.rmtree(leftover)
    if final.exists() and not differences(tree, final):
        return False
    write_tree(tree, new, final)
    # Renaming first leaves the old folder whole if a program holds it open.
    if final.exists():
        final.rename(old)
    new.rename(final)
    if old.exists():
        shutil.rmtree(old)
    return True


def model_folder() -> Path:
    return (ROOT / (os.environ.get("X86_MODEL") or "../x86-model")).resolve()


def require_safe_out(out: Path, model: Path) -> None:
    repository = ROOT.parent.resolve()
    if out != BUILD.resolve() and out.is_relative_to(repository):
        raise Invalid(f"--out may be in the repository only as {BUILD}")
    for tree in TREES:
        for folder in (out / tree, out / f"{tree}.new", out / f"{tree}.old"):
            if folder.is_relative_to(model) or model.is_relative_to(folder):
                raise Invalid(f"--out would overwrite the model of x86 at {model}")


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Writes the model of x86, its call table and the mounts.")
    parser.add_argument("--out", type=Path, default=BUILD, help=f"default: {BUILD}")
    parser.add_argument("--check", action="store_true", help="validate and compare; write nothing")
    options = parser.parse_args(arguments)
    try:
        out, model = options.out.resolve(), model_folder()
        require_safe_out(out, model)
        check_reference()
        trees = dict(zip(TREES, (x86_model(model), call_table(model), mounts())))
        status = 0
        for name, tree in trees.items():
            links = sum(isinstance(c, Path) for c in tree.values())
            summary = f"{out / name}: {len(tree) - links} files, {links} links"
            if not options.check:
                print(summary, "written" if replace(tree, out / name) else "unchanged")
            elif not (out / name).exists():
                print(summary, "not generated; inputs checked")
            elif found := differences(tree, out / name):
                status = 1
                print(summary, f"differs in {len(found)}: {', '.join(found[:10])}", file=sys.stderr)
            else:
                print(summary, "up to date")
        return status
    except (Invalid, OSError, ValueError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
