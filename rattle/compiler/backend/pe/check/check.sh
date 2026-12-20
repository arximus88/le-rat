#!/usr/bin/env bash
# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0

# check.sh COMPILER [OUT]: builds the pe crate, tests it and writes a hello.exe, then reads that file back.
#
# COMPILER is a `rattle` binary. It needs no Bazel and no proofs: the build is the compiler's `--unproved` one.
# OUT is a folder for what is built (default: a new one under $TMPDIR). The checkout is not written to.
# With ANTT set to an `antt` binary, it also checks specs/Lib.antt and compares it with the file.
#
# One line for each step: `ok` or `FAIL`. The exit status is 0 only if every step passed.
# PE_CRATE names another copy of this crate's folder, which planted.sh uses for the bugs that it plants.
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
crate=$(cd "${PE_CRATE:-$here/..}" && pwd)
rattle=$(cd "$here/../../../.." && pwd)
[ -f "$rattle/bootstrap/steps.sh" ] || { echo "check.sh: $rattle is not the rattle/ folder" >&2; exit 2; }
[ $# -ge 1 ] && [ -x "$1" ] || { echo "usage: check.sh COMPILER [OUT]" >&2; exit 2; }
compiler=$(realpath "$1")
out=$(realpath -m "${2:-$(mktemp -d)}")
mkdir -p "$out/std" "$out/pe" "$out/tests"
failed=0

pass() { printf 'ok    %s\n' "$1"; }
fail() { printf 'FAIL  %s\n' "$1"; failed=1; }

libs=core,os,access,heap,global,alloc,std
std_options=()
for name in ${libs//,/ }; do
  std_options+=(--interface "$out/std/$name.interface" --codegen-interface "$out/std/$name.codegen-interface")
done

# build FOLDER NAME ROOT [--tests] [DEPENDENCY]: the three steps that make a crate's object. DEPENDENCY is a built crate's path without extension.
build() {
  local folder=$1 name=$2 root=$3; shift 3
  local flags=() dependency=()
  while [ $# -gt 0 ]; do
    case $1 in --tests) flags+=(--tests) ;; *) dependency+=(--interface "$1.interface" --codegen-interface "$1.codegen-interface") ;; esac
    shift
  done
  local common=(--library-crates "$libs" --crate-name "$name" "${flags[@]}")
  "$compiler" interface "${common[@]}" --output "$folder/$name.interface" "${std_options[@]}" "${dependency[@]}" "$root" &&
  "$compiler" codegen-interface "${common[@]}" --output "$folder/$name.codegen-interface" "${std_options[@]}" "${dependency[@]}" "$root" &&
  "$compiler" object "${common[@]}" --output "$folder/$name.object" --baseline "${std_options[@]}" "${dependency[@]}" "$root"
}

# compare_spec ANTT CRATE ANTT_FOLDER OUT HELLO.EXE: antt accepts specs/Lib.antt, and the bytes that it defines for hello.exe's sizes
# are the file's header and relocation table. A test on one sample, not a proof. It runs in a subshell, which stops at the first failure.
compare_spec() (
  set -e
  antt=$1 crate=$2 lib=$3 out=$4 exe=$5
project=$out/spec; mkdir -p "$project/src"; cd "$project"
cat > antt-project.json <<J
{"name": "pespec", "mounts": {"std": "$lib/lib", "native": "$lib/lib/native"}, "native-extensions": ["nat"]}
J
{ echo "pub mod Sample"; cat "$crate/specs/Lib.antt"; } > src/Lib.antt
# hello.exe: .text 102 bytes, .rdata 45 (and then its debug directory), .idata 159, .data 8, no zeros after it, a
# relocation table of 24 bytes. The spec's debug directory has a hash of zeros: the file's build id is checked by the
# reader (check_image.py), so it is zeroed here.
# The import directory table is 40 bytes, the address tables begin 72 bytes into .idata and are 32 bytes long,
# and the two places are at 0x2018 and 0x4000.
cat > src/Sample.antt <<'S'
from Prim.Native.Nat use ℕ, ◌+◌
from pespec use Sizes, headers, relocation_table, debug_block, debug_file_offset, rva, debug_offset
from std.List use List, [], ◌∷◌
from native.List use replicate

sizes : Sizes
sizes = record { text = 102; rodata = 45; imports = 159; variables = 8; bss = 0; relocations = 24 }

pub hello_headers : List ℕ
hello_headers = headers sizes 0 40 72 32

pub hello_relocations : List ℕ
hello_relocations = relocation_table (8216 ∷ 16384 ∷ [])

-- The debug directory ends .rdata: its entry and data, with a hash of zeros, and its place in the file.
pub hello_debug : List ℕ
hello_debug = debug_block (rva sizes 1 + debug_offset sizes + 28) (debug_file_offset sizes + 28) (replicate 32 0)

pub hello_debug_at : ℕ
hello_debug_at = debug_file_offset sizes
S
"$antt" check src > check.log 2>&1 || { cat check.log; echo "antt refused specs/Lib.antt"; exit 1; }
"$antt" nf src/Sample.antt hello_headers > headers.txt
"$antt" nf src/Sample.antt hello_relocations > relocs.txt
"$antt" nf src/Sample.antt hello_debug > debug.txt
"$antt" nf src/Sample.antt hello_debug_at > debug_at.txt
python3 -I - "$exe" <<'PY'
import re, sys
d = open(sys.argv[1], "rb").read()
nums = lambda f: [int(x) for x in re.findall(r"\d+", open(f).read())]
h, r, g, g_at = nums("headers.txt"), nums("relocs.txt"), nums("debug.txt"), nums("debug_at.txt")[0]
d = bytearray(d); d[g_at + 32:g_at + 64] = bytes(32); d = bytes(d)
if bytes(g) != d[g_at:g_at + len(g)]:
    print("spec and file differ in the debug directory"); sys.exit(1)
if bytes(h) != d[:len(h)]:
    print("spec and file differ at header byte(s)", [i for i in range(min(len(h), len(d))) if h[i] != d[i]][:6]); sys.exit(1)
at = len(h) + 0x200 * 4
if bytes(r) != d[at:at + len(r)]:
    print("spec and file differ in the relocation table"); sys.exit(1)
print("accepted; equals hello.exe in %d header bytes, %d relocation bytes and %d debug directory bytes (build id zeroed)"
      % (len(h), len(r), len(g)))
PY
)

# 1. The standard library, with the compiler's own `compile` function.
if ( cd "$rattle" && source bootstrap/steps.sh && set +u && compile "$compiler" "$out/std" library/std ) > "$out/std.log" 2>&1; then
  pass "standard library built"
else
  fail "standard library did not build ($out/std.log)"; tail -5 "$out/std.log" >&2; exit 1
fi

# 2. The crate, and the program that writes hello.exe.
if build "$out/pe" pe "$crate/src/lib.rt" > "$out/pe.log" 2>&1 &&
   build "$out/pe" pe_hello "$crate/hello/src/main.rt" "$out/pe/pe" >> "$out/pe.log" 2>&1 &&
   # Each crate's object, and the standard library's.
   "$compiler" link --unproved --library-crates "$libs" --crate-name pe_hello --output "$out/write_hello" "$out"/pe/*.object "$out"/std/*.object >> "$out/pe.log" 2>&1; then
  pass "pe and the hello writer built"
else
  fail "pe or the hello writer did not build ($out/pe.log)"; tail -5 "$out/pe.log" >&2; exit 1
fi

# 3. The crate's #[test]s, each in a process of its own, as rattle_test runs them.
harness="$out/tests/harness-src"
mkdir -p "$harness"; cp "$rattle/bazel/harness/plain.rt" "$rattle/bazel/harness/protocol.rt" "$harness/"
if build "$out/tests" pe "$crate/src/lib.rt" --tests > "$out/tests.log" 2>&1 &&
   "$compiler" test-list --tests --library-crates "$libs" --crate-name pe --output "$out/tests/pe.tests" "${std_options[@]}" "$crate/src/lib.rt" >> "$out/tests.log" 2>&1 &&
   build "$out/tests" pe_harness "$harness/plain.rt" "$out/tests/pe" >> "$out/tests.log" 2>&1 &&
   "$compiler" link --unproved --library-crates "$libs" --crate-name pe_harness --output "$out/tests/harness" "$out"/tests/*.object "$out"/std/*.object >> "$out/tests.log" 2>&1; then
  total=0; bad=()
  while read -r id name; do
    total=$((total + 1))
    timeout 60 "$out/tests/harness" "$id" > /dev/null 2>&1
    [ $? = 50 ] || bad+=("$name")
  done < "$out/tests/pe.tests"
  if [ ${#bad[@]} = 0 ] && [ $total -gt 0 ]; then pass "tests: $total passed"; else fail "tests: ${#bad[@]} of $total failed: ${bad[*]}"; fi
else
  fail "tests did not build ($out/tests.log)"; tail -5 "$out/tests.log" >&2
fi

# 4. hello.exe, and a second reader of it.
if "$out/write_hello" "$out/hello.exe" > "$out/hello.log" 2>&1; then
  pass "hello.exe written ($(stat -c %s "$out/hello.exe") bytes, sha256 $(sha256sum "$out/hello.exe" | cut -c1-16))"
  if verdict=$(python3 -I "$here/check_image.py" "$out/hello.exe" 2>&1); then pass "reader: ${verdict%% sections*}"; else fail "reader: ${verdict#FAIL: }"; fi
else
  fail "write_hello did not run ($out/hello.log)"; exit 1
fi

# 4b. The same input gives the same bytes, build id included: the writer runs again and the files are compared.
if "$out/write_hello" "$out/hello2.exe" > "$out/hello2.log" 2>&1 && cmp -s "$out/hello.exe" "$out/hello2.exe"; then
  pass "hello.exe is the same on a second run"
else
  fail "hello.exe differs on a second run ($out/hello2.log)"
fi

# 5. The spec in AnTT: accepted, and equal to the file on this sample.
if [ -n "${ANTT:-}" ]; then
  if compare_spec "$(realpath "$ANTT")" "$crate" "$rattle/../antt" "$out" "$out/hello.exe" > "$out/spec.log" 2>&1; then
    pass "spec: $(tail -1 "$out/spec.log")"
  else
    fail "spec: $(tail -1 "$out/spec.log")"
  fi
else
  echo "skip  spec: set ANTT to an antt binary to check specs/Lib.antt"
fi
exit $failed
