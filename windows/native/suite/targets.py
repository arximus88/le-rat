"""Read the upstream BUILD.bazel files as Python, and list the crates and tests that they declare.

A BUILD file is Starlark, whose syntax these files share with Python. Each macro of bazel/rules.bzl and
tests/defs.bzl is a function here that only records its arguments, so every expectation is upstream's own.
"""
from __future__ import annotations
import ast
import builtins
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sources import ROOT

TOP = ('tests', 'library', 'examples', 'compiler')


@dataclass
class Rule:
    kind: str
    package: str
    name: str
    args: dict = field(default_factory=dict)

    @property
    def label(self):
        return f'//{self.package}:{self.name}'

    @property
    def folder(self):
        return ROOT / self.package


def resolve(label, package):
    if label.startswith('//'):
        folder, _, name = label[2:].partition(':')
        return f'//{folder}:{name or folder.rpartition("/")[2]}'
    return f'//{package}:{label.removeprefix(":")}'


def package_files(folder):
    """Bazel's glob stops at a folder that is a package of its own."""
    for path in sorted(folder.iterdir()):
        if path.is_dir():
            if not (path / 'BUILD.bazel').exists():
                yield from package_files(path)
        else:
            yield path


def read_package(file):
    folder = file.parent
    package = folder.relative_to(ROOT).as_posix()
    rules, names, origins = [], [], {}

    def glob(include, exclude=(), **_):
        if not names:
            names.extend(p.relative_to(folder).as_posix() for p in package_files(folder))

        def matches(name, patterns):
            return any(PurePosixPath(name).full_match(p) for p in patterns)
        return [n for n in names if matches(n, include) and not matches(n, exclude)]

    def recorder(kind):
        def record(*positional, **args):
            # The compiler's own tests have another rule of this name.
            other = kind == 'program_test' and origins.get(kind) != '//tests:defs.bzl'
            rules.append(Rule('compiler_' * other + kind, package, args.pop('name', positional[0] if positional else ''), args))
        return record

    def load(source, *names, **renamed):
        origins.update(dict.fromkeys([*names, *renamed], source))

    tree = ast.parse(file.read_text(encoding='utf-8'), str(file))
    # tests/defs.bzl and examples/ray_tracer/processor.bzl have these constants.
    scope = {'glob': glob, 'Label': lambda it: it, 'load': load, 'package': lambda *a, **k: None,
             'select': lambda it: it.get('//conditions:default', next(iter(it.values()))),
             'package_name': lambda: package, 'runfile': lambda it: it, 'RUSTC_FLAGS': [],
             'PANICKED': 132, 'OVERFLOWED': 133, 'PROCESSOR': 'x86-64-v4+vbmi2+vnni+vpopcntdq'}
    for node in ast.walk(tree):
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Name):
            if node.func.id not in scope and not hasattr(builtins, node.func.id):
                scope[node.func.id] = recorder(node.func.id)
    exec(compile(tree, str(file), 'exec'), scope)
    return rules


def read_all(tops=TOP):
    rules, problems = [], []
    for top in tops:
        for file in sorted((ROOT / top).rglob('BUILD.bazel')):
            if file.relative_to(ROOT).parts[:2] in (('tests', 'outside'), ('tests', 'packages')):
                continue  # these are Bazel modules of their own
            try:
                rules += read_package(file)
            except Exception as error:
                problems.append((file.relative_to(ROOT).as_posix(), repr(error)))
    return rules, problems
