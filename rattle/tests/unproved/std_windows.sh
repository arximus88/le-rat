#!/bin/bash
# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0

# Checks the Windows part of `std` (`os/windows.rt` and the files below it):
#  * for Linux, std's interface, codegen interface and object are the same as with those files and `os.windows.rt`
#    deleted, so a Linux program or proof cannot see them;
#  * `os.windows.rt` is `os.rt` and one more line;
#  * the twins of the system calls (`os/linux.windows.rt`, `intrinsics.windows.rt`) are what `std_windows/seam/gen.py` writes
#    from `os/linux.rt` and `intrinsics.rt`, and are those files but for the bodies of the calls;
#  * the hand-written twins have the interface of their originals, and differ in the lines of
#    `std_windows/twins/*.diff` only;
#  * a part of `std::os::windows` that defines a call is bound by regenerating the twins, and a part whose function has
#    another signature than the call's is refused;
#  * for `--target x86_64-windows`, std compiles, and a program that uses `std::os::windows` compiles against it,
#    while for Linux the same program does not;
#  * the standard streams, the clocks, random bytes and exit are bound to `streams` (`read` and `write` to `files`), and
#    `nanosleep` to `threads`, and a part with another signature is refused;
#  * `wide.rt` and `error.rt`, which are plain code, run here, in a program that has them as modules, and so do
#    `streams/pure.rt` (text conversion and clock arithmetic) and `threads/pure.rt` (what a `timespec` asks for, in
#    ticks, milliseconds and counts);
#  * the same for the plain code of `os/windows/env/` (the command line's rules against the C runtime's answers for 54
#    command lines, the environment block, names, the mask of `sched_getaffinity`), and the table of command lines
#    is what `windows/args/gen_table.py` writes;
#  * the programs of `std_windows/windows/` (which need a Windows machine to run) compile for Windows.
set -euo pipefail

rattle=$(realpath -s "$RATTLE")
here=$(realpath -s "$(dirname "$0")")
library=$here/../../library
work=$1
mkdir -p "$work"
cd "$work"

crates=(core global os access heap alloc std)
list=$(IFS=,; echo "${crates[*]}")
declare -A below=([core]="" [global]="core" [os]="core" [access]="core os" [heap]="core access os" [alloc]="core global" \
    [std]="core access alloc global heap os")

# step STEP CRATE ROOT OUTPUT [OPTION...]. The interfaces below a crate are in $work/below.
step() {
    local options=() dependency
    for dependency in ${below[$2]}; do
        options+=(--interface "$work/below/$dependency.interface" --codegen-interface "$work/below/$dependency.codegen-interface")
    done
    "$rattle" "$1" --library-crates "$list" --crate-name "$2" --output "$4" "${@:5}" "${options[@]}" "$3"
}

# The crates below std, once. Nothing of them is read differently for Windows.
mkdir -p below
for crate in "${crates[@]}"; do
    [[ $crate == std ]] && break
    step interface "$crate" "$library/$crate/src/lib.rt" "below/$crate.interface"
    step codegen-interface "$crate" "$library/$crate/src/lib.rt" "below/$crate.codegen-interface"
    step object "$crate" "$library/$crate/src/lib.rt" "below/$crate.object" --baseline
done

# Two copies of std. The files are read in a folder of the same name, so that each output holds the same paths.
rm -rf full pruned
for copy in full pruned; do
    mkdir -p "$copy/std"
    cp -rL "$library/std/src" "$copy/std/src"
done
rm -rf pruned/std/src/os/windows pruned/std/src/os/windows.rt
find pruned/std/src -name '*.windows.rt' -delete
[[ -e full/std/src/os/windows.rt && -e full/std/src/os.windows.rt && -e full/std/src/os/linux.windows.rt && \
    -e full/std/src/intrinsics.windows.rt && -e full/std/src/env.windows.rt &&
    -e full/std/src/env/strings.windows.rt ]] ||
    { echo "std has no Windows files"; exit 1; }

# std() COPY NAME [OPTION...] builds std from COPY, and writes the files NAME.interface, NAME.codegen-interface and NAME.object.
std() {
    (
        cd "$1"
        for output in interface codegen-interface object; do
            local extra=()
            [[ $output == object ]] && extra=(--baseline)
            step "$output" std std/src/lib.rt "$work/$2.$output" "${extra[@]}" "${@:3}"
        done
    )
}

std full full.linux
std pruned pruned.linux
std full full.explicit --target x86_64-linux
std full full.windows --target x86_64-windows

# Linux does not see the Windows files.
for output in interface codegen-interface object; do
    cmp full.linux.$output pruned.linux.$output || { echo "the Windows files change std's $output for Linux"; exit 1; }
    cmp full.linux.$output full.explicit.$output || { echo "--target x86_64-linux changes std's $output"; exit 1; }
done
# Windows reads them.
for output in interface codegen-interface object; do
    if cmp -s full.linux.$output full.windows.$output; then echo "the Windows target read the same files as Linux (std's $output)"; exit 1; fi
done
grep -aq ProcessPrng full.windows.object || { echo "std for Windows does not hold the Windows imports"; exit 1; }
! grep -aq ProcessPrng full.linux.object || { echo "std for Linux holds a Windows import"; exit 1; }

# The twins of the system calls are what the generator writes, and their original with bodies for the calls.
seam=$here/std_windows/seam
python3 "$seam/gen.py" --check "$library/std/src" || { echo "regenerate the twins: python3 $seam/gen.py $library/std/src"; exit 1; }

# The hand-written twins (`env.windows.rt`, `env/strings.windows.rt`) have the interface of their originals, and differ
# from them in the lines of `std_windows/twins/*.diff` only.
python3 "$here/std_windows/twins/check.py" "$library/std/src" ||
    { echo "read std_windows/twins/check.py's message"; exit 1; }

# A part that defines a call is bound to it, and the twin that is written compiles. A part with another signature is refused.
# The part is a stand-in of its own (`probe`, with its own table of areas), so that no real part is in the way.
rm -rf bound
mkdir -p bound/std bound/gen
cp -rL "$library/std/src" bound/std/src
cp "$seam/gen.py" bound/gen/gen.py
echo "getpid probe" > bound/gen/areas.txt
cp "$here/std_windows/seam/getpid.rt" bound/std/src/os/windows/probe.rt
sed -i 's/^pub mod handle;/pub mod handle;\npub mod probe;/' bound/std/src/os/windows.rt
python3 bound/gen/gen.py bound/std/src > /dev/null
grep -q 'crate::os::windows::probe::getpid()' bound/std/src/os/linux.windows.rt ||
    { echo "the call getpid is not bound to probe::getpid"; exit 1; }
python3 bound/gen/gen.py --check bound/std/src > /dev/null
(cd bound && step interface std std/src/lib.rt "$work/bound.interface" --target x86_64-windows) ||
    { echo "std with a bound call does not compile for Windows"; exit 1; }
sed -i 's/pub unsafe fn getpid() -> isize/pub unsafe fn getpid(extra: u32) -> isize/' bound/std/src/os/windows/probe.rt
if python3 bound/gen/gen.py bound/std/src > bound.log 2>&1; then
    echo "gen.py accepted getpid with another signature"; exit 1
fi
grep -q 'probe::getpid does not have the signature' bound.log ||
    { echo "gen.py refused for another reason"; cat bound.log; exit 1; }

# The real part `env` binds `getpid` and `sched_getaffinity`, and the other calls that `areas.txt` gives it stay -38.
twin=$library/std/src/os/linux.windows.rt
grep -q 'crate::os::windows::env::getpid()' "$twin" || { echo "getpid is not bound to env::getpid"; exit 1; }
grep -q 'crate::os::windows::env::sched_getaffinity(' "$twin" || { echo "sched_getaffinity is not bound"; exit 1; }
grep -A1 'unsafe fn raw_getuid\|unsafe fn getuid' "$twin" | grep -q -- '-38' ||
    { echo "getuid does not answer -38"; exit 1; }

# `nanosleep` is bound to the part that owns it, and the twin is still what the generator writes. A part with another signature is refused.
twin=$library/std/src/os/linux.windows.rt
grep -q 'crate::os::windows::threads::nanosleep(' "$twin" || { echo "the call nanosleep is not bound to threads::nanosleep"; exit 1; }
rm -rf sleepchanged
mkdir -p sleepchanged/std
cp -rL "$library/std/src" sleepchanged/std/src
sed -i 's/pub unsafe fn nanosleep(request: \*const u8, remaining: \*mut u8)/pub unsafe fn nanosleep(request: *const u8)/' sleepchanged/std/src/os/windows/threads.rt
if python3 "$seam/gen.py" sleepchanged/std/src > sleepchanged.log 2>&1; then echo "gen.py accepted nanosleep with another signature"; exit 1; fi
grep -q 'threads::nanosleep does not have the signature' sleepchanged.log || { echo "gen.py refused for another reason"; cat sleepchanged.log; exit 1; }

# The streams are bound: each call that `areas.txt` gives to `streams` (and `read` and `write`, to `files`) calls the
# part, and the twin is still what the generator writes. A change of a signature in the part is refused, and the
# generator names it.
twin=$library/std/src/os/linux.windows.rt
for call in ioctl_tcgets clock_gettime getrandom exit_group; do
    grep -q "crate::os::windows::streams::$call(" "$twin" ||
        { echo "the call $call is not bound to streams::$call"; exit 1; }
done
for call in read write; do
    grep -q "crate::os::windows::files::$call(" "$twin" ||
        { echo "the call $call is not bound to files::$call"; exit 1; }
done
rm -rf changed
mkdir -p changed/std
cp -rL "$library/std/src" changed/std/src
sed -i 's/size: usize, flags: u32) -> isize {/size: usize) -> isize {/' changed/std/src/os/windows/streams/random.rt
if python3 "$seam/gen.py" changed/std/src > changed.log 2>&1; then
    echo "gen.py accepted getrandom with another signature"
    exit 1
fi
grep -q 'streams::getrandom does not have the signature' changed.log ||
    { echo "gen.py refused for another reason"; cat changed.log; exit 1; }

# os.windows.rt is os.rt and `pub mod windows;`, as the Windows target reads them (comments left out).
code() { grep -v '^//' "$1"; }
diff <(code "$library/std/src/os.rt" | sed '/^pub mod unix;$/a pub mod windows;') <(code "$library/std/src/os.windows.rt") ||
    { echo "os.windows.rt is not os.rt with the line \`pub mod windows;\` after \`pub mod unix;\`"; exit 1; }

# A program that uses the helpers of the Windows part: it compiles for Windows and not for Linux.
deps=()
for crate in "${crates[@]}"; do
    [[ $crate == std ]] || deps+=(--interface "$work/below/$crate.interface" --codegen-interface "$work/below/$crate.codegen-interface")
done
# app NAME FOLDER ROOT [OPTION...] compiles ROOT in FOLDER against the std that std() wrote as full.NAME.
app() {
    (
        cd "$2"
        "$rattle" object --baseline --library-crates "$list" --crate-name app --output "$work/app.$1" "${@:4}" "${deps[@]}" \
            --interface "$work/full.$1.interface" --codegen-interface "$work/full.$1.codegen-interface" "$3"
    )
}
mkdir -p program
cp "$here/std_windows/uses.rt" program/app.rt
app windows program app.rt --target x86_64-windows
if app linux program app.rt 2> errors; then
    echo "a Linux program can use std::os::windows"
    exit 1
fi
grep -q 'windows' errors || { echo "the error for a Linux program that uses std::os::windows does not name it"; cat errors; exit 1; }

# `wide.rt` and `error.rt` are plain code that does not need Windows, so they run here, as modules of a program.
rm -rf helpers
cp -r "$here/std_windows/helpers" helpers
mkdir -p helpers/os/windows
cp "$library/std/src/os/windows/wide.rt" "$library/std/src/os/windows/error.rt" helpers/os/windows/
app linux helpers main.rt
objects=()
for crate in "${crates[@]}"; do
    [[ $crate == std ]] && objects+=(full.linux.object) || objects+=("below/$crate.object")
done
"$rattle" link --unproved --library-crates "$list" --crate-name app --output helpers.exe app.linux "${objects[@]}"
chmod +x helpers.exe
status=0
./helpers.exe || status=$?
[[ $status == 0 ]] || { echo "helpers.exe exits with $status, the number of the check that failed"; exit 1; }

# The plain code of `os/windows/env/` runs here as well, with a `kernel32` of the program's own. Its table of command
# lines is what the generator writes from the C runtime's answers.
python3 "$here/std_windows/windows/args/gen_table.py" "$here/std_windows/windows/args/cases.txt" \
    "$here/std_windows/windows/args/expected_c.txt" table.rt > /dev/null
cmp table.rt "$here/std_windows/env_helpers/table.rt" ||
    { echo "table.rt is not what windows/args/gen_table.py writes"; exit 1; }
rm -rf env_helpers
cp -r "$here/std_windows/env_helpers" env_helpers
mkdir -p env_helpers/os/windows/env
cp "$library/std/src/os/windows/wide.rt" "$library/std/src/os/windows/error.rt" env_helpers/os/windows/
for part in buffers command_line environment identity parse; do
    cp "$library/std/src/os/windows/env/$part.rt" env_helpers/os/windows/env/
done
app linux env_helpers main.rt
"$rattle" link --unproved --library-crates "$list" --crate-name app --output env_helpers.exe app.linux "${objects[@]}"
chmod +x env_helpers.exe
status=0
./env_helpers.exe || status=$?
[[ $status == 0 ]] || { echo "env_helpers.exe exits with $status, the number of the check that failed"; exit 1; }

# The conversions of the standard streams and the clock arithmetic (`streams/pure.rt`) are plain code, so they run
# here too.
rm -rf text
mkdir text
cp "$here/std_windows/text/main.rt" text/
cp "$library/std/src/os/windows/streams/pure.rt" text/
app linux text main.rt
"$rattle" link --unproved --library-crates "$list" --crate-name app --output text.exe app.linux "${objects[@]}"
chmod +x text.exe
status=0
./text.exe > text.out || status=$?
[[ $status == 0 ]] || { echo "text.exe exits with $status, the number of the check that failed"; exit 1; }
grep -qx 'text ok' text.out || { echo "text.exe did not print text ok"; exit 1; }

# What a `timespec` asks for (`threads/pure.rt`) is plain code too.
rm -rf sleep
mkdir sleep
cp "$here/std_windows/sleep/main.rt" sleep/
cp "$library/std/src/os/windows/threads/pure.rt" sleep/
app linux sleep main.rt
"$rattle" link --unproved --library-crates "$list" --crate-name app --output sleep.exe app.linux "${objects[@]}"
chmod +x sleep.exe
status=0
./sleep.exe || status=$?
[[ $status == 0 ]] || { echo "sleep.exe exits with $status, the number of the check that failed"; exit 1; }

# The programs that run on a Windows machine (`std_windows/windows/`) compile for Windows.
for program in args/argprint env/environment env/exitcode env/paths streams/stdin; do
    rm -rf program
    mkdir -p program
    cp "$here/std_windows/windows/$program.rt" program/app.rt
    app windows program app.rt --target x86_64-windows || { echo "$program.rt does not compile for Windows"; exit 1; }
done
echo "std: Linux is unchanged, Windows compiles, the plain code of its parts runs"
