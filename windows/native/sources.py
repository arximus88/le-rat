"""Windows paths, crate graph and generated sources for the Rattle bootstrap."""
from __future__ import annotations
from dataclasses import dataclass
from functools import cache
from hashlib import sha256
from pathlib import Path
import os
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
# The checkout is in repo/ beside this folder, or this folder is in its windows/.
REPO = next(it for it in (HERE.parent / "repo", HERE.parents[1]) if (it / "rattle").is_dir())
ROOT = REPO / "rattle"
BUILD = ROOT / "build"
WIN = BUILD / "win64"
LOG = WIN / "log"
ANTT = ROOT.parent / "antt/target/release/antt.exe"
STAGE1 = BUILD / "stage1"
WORK = STAGE1 / "bootstrap.work"
BOOT = "compiler/cli/bootstrap"
FULL = "compiler/cli/rattle"
LIBS = "core,os,access,heap,global,alloc,std"
UNSET = frozenset(("ANTT", "TIME", "MAX_TYPE_DEPTH", "SEARCH_DEPTH", "MAX_MACRO_DEPTH",
                   "RATTLE_WINDOWS_TRACE", "ANTT_CACHE_DIR"))
for d in (LOG, STAGE1):
    d.mkdir(exist_ok=True, parents=True)


def build_environment():
    # bootstrap/steps.sh keeps the reference and self-hosted limits identical.
    return {k: v for k, v in os.environ.items() if k.upper() not in UNSET}


def put(path: Path, text: str | bytes) -> None:
    data = text.encode("utf-8") if isinstance(text, str) else text
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.is_file() and path.read_bytes() == data:
        return
    tmp = path.with_suffix(path.suffix + ".writing")
    tmp.write_bytes(data)
    tmp.replace(path)


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


@dataclass(frozen=True)
class Crate:
    label: str
    name: str
    path: Path
    deps: tuple[str, ...]

    @property
    def local(self):
        return self.path.relative_to(ROOT).as_posix()


def short_name(label):
    return re.split(r"[:/]", label)[-1]


@cache
def crate(label: str) -> Crate:
    folder = label.split(":")[0]
    paths = [ROOT / folder / "src" / name for name in ("lib.rt", "main.rt")]
    paths += [BUILD / folder / "src/lib.rt"]
    found = [p for p in paths if p.is_file()]
    if len(found) > 1:
        raise ValueError(f"ambiguous root for {label}: {found}")
    if not found and folder not in ("compiler/cli/source-hash", "compiler/proving/logic-hashes",
                                    "compiler/backend/abi/tables/listings"):
        raise FileNotFoundError(f"no root for {label}")
    source = read(ROOT / folder / "BUILD.bazel")
    deps = (["library/core"] if label != "library/core" else [])
    deps.extend(re.findall(r'^ *(?:deps = \[)?"//([^"]*)', source, re.M))
    return Crate(label, short_name(label), (found or paths[-1:])[0], tuple(deps))


@cache
def graph(label: str) -> tuple[Crate, ...]:
    order = []
    seen = set()

    def visit(item):
        if item not in seen:
            seen.add(item)
            obj = crate(item)
            for dep in obj.deps:
                visit(dep)
            order.append(obj)

    visit(label)
    if len(set(c.name for c in order)) != len(order):
        raise ValueError("two labels have the same short name")
    return tuple(order)


def files(directory, pattern, follow=False):
    for parent, _, names in os.walk(directory, followlinks=follow):
        for name in names:
            if name.endswith(pattern):
                yield Path(parent) / name


def logic_sources():
    definitions = read(ROOT / "bazel/BUILD.bazel")
    for group in ("compiler_logic", "stated_logic"):
        table = definitions.split('name = "' + group + '"', 1)[1].split("\n)", 1)[0]
        for folder, library in re.findall(r'"//(.*?)": "(.*?)",', table):
            folder = re.sub(r"^antt:(std|native|reals)$",
                            lambda m: "antt/lib" + ("" if m[1] == "std" else "/" + m[1]), folder)
            folder = folder.replace("antt:", "antt/port/").replace("logic/linux/table", "build/call-table")
            yield library, ROOT / folder / "src"


def logic_hashes():
    # Same NUL-separated bytes and little-endian size prefix as bazel/hash_library.sh.
    lines = []
    for library, src in logic_sources():
        paths = sorted(p.relative_to(src).as_posix() for p in files(src, ".antt", follow=True))
        if not paths:
            raise ValueError(f"empty library {library} under {src}")
        data = b"".join((src / p).read_bytes() + b"\0" for p in paths)
        result = sha256(len(data).to_bytes(8, "little") + data).hexdigest()
        lines.append(" ".join([library, result, *paths]))
    if not lines:
        raise ValueError("compiler logic list missing")
    return "\n".join(lines) + "\n"


def source_hash():
    lines = []
    for obj in graph(FULL):
        if obj.name == "compiler_source":
            continue
        for path in files(obj.path.parent, ".rt"):
            name = path.relative_to(ROOT).as_posix().removeprefix("build/")
            lines.append(f"{sha256(path.read_bytes()).hexdigest()}  {name}\n")
    return sha256("".join(sorted(lines)).encode()).hexdigest()[:16]


def generate():
    listings = ROOT / "compiler/backend/abi/tables"
    rendered = subprocess.run([ANTT, "nf", "--whole", "--no-cache",
                               "compiler/backend/abi/tables/assembly/src/Print.antt", "text"],
                               cwd=ROOT, env=build_environment(), stdout=subprocess.PIPE, check=True).stdout
    if not rendered.startswith(b'"pub const COUNT:') or b"\r" in rendered:
        raise ValueError("unexpected listing format " + repr(rendered[:96]))
    put(crate("compiler/backend/abi/tables/listings:table_listings").path,
        (listings / "listings/line.rt").read_bytes() + rendered.replace(b'"', b''))
    logic = logic_hashes()
    put(WIN / "logic-hashes.txt", logic)
    opts = ["--crate-name", "logic", "--logic-hashes", (WIN / "logic-hashes.txt").as_posix()]
    for library, src in logic_sources():
        opts.extend(["--logic", library + "=" + src.as_posix()])
    put(WIN / "logic.args", "\n".join(opts) + "\n")
    put(crate("compiler/proving/logic-hashes:logic_hashes").path,
        '#![dialect(Rust)]\npub const HASHES: &str = "' + logic + '";\n')
    tag = source_hash()
    put(crate("compiler/cli/source-hash:compiler_source").path,
        f'#![dialect(Rust)]\npub const HASH: &[u8] = b"{tag}";\n')
    print(f"Generated {len(logic.splitlines())} library hashes and compiler source hash {tag}")
    for label in BOOT, FULL:
        manifest = "\n".join(" ".join((c.name, c.path.as_posix(), *map(short_name, c.deps)))
                             for c in graph(label)) + "\n"
        put(STAGE1 / (short_name(label) + ".crates"), manifest)
        print(label, len(graph(label)), "crates")


if __name__ == "__main__":
    generate()

