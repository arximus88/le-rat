"""Reads what the facade's build checks in a PE file: machine, exports, imports and the /Brepro hash."""
from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from struct import unpack_from


@dataclass
class Image:
    machine: int
    is_dll: bool
    exports: list[str]
    forwarded: list[str]
    imports: list[str]
    repro: str | None


def read(path: Path) -> Image:
    data = path.read_bytes()
    at = unpack_from("<I", data, 0x3C)[0]
    if data[:2] != b"MZ" or data[at:at + 4] != b"PE\0\0":
        raise ValueError(f"{path} is no PE file")
    machine, count, _, _, _, optional_size, flags = unpack_from("<HHIIIHH", data, at + 4)
    optional = at + 24
    if unpack_from("<H", data, optional)[0] != 0x20B:
        raise ValueError(f"{path} is not PE32+")
    directories = [unpack_from("<II", data, optional + 112 + 8 * i)
                   for i in range(unpack_from("<I", data, optional + 108)[0])]
    sections = [unpack_from("<IIII", data, optional + optional_size + 40 * i + 8) for i in range(count)]

    def place(rva: int) -> int:
        for _, start, size, raw in sections:
            if start <= rva < start + size:
                return rva - start + raw
        raise ValueError(f"address {rva:#x} is in no section of {path}")

    def text(rva: int) -> str:
        start = place(rva)
        return data[start:data.index(b"\0", start)].decode("ascii")

    exports, forwarded = [], []
    start, size = directories[0]
    if size:
        named, functions, names, ordinals = unpack_from("<IIII", data, place(start) + 24)
        for i in range(named):
            name = text(unpack_from("<I", data, place(names) + 4 * i)[0])
            ordinal = unpack_from("<H", data, place(ordinals) + 2 * i)[0]
            target = unpack_from("<I", data, place(functions) + 4 * ordinal)[0]
            exports.append(name)
            if start <= target < start + size:
                forwarded.append(name)

    imports = []
    start, size = directories[1]
    if size:
        entry = place(start)
        while name := unpack_from("<I", data, entry + 12)[0]:
            imports.append(text(name).lower())
            entry += 20

    repro = None
    start, size = directories[6]
    if size:
        for entry in range(place(start), place(start) + size, 28):
            kind, length, _, raw = unpack_from("<IIII", data, entry + 12)
            if kind == 16 and length > 4:
                stored = unpack_from("<I", data, raw)[0]
                if stored == length - 4 and any(data[raw + 4:raw + length]):
                    repro = data[raw + 4:raw + length].hex()
    return Image(machine, bool(flags & 0x2000), exports, forwarded, imports, repro)
