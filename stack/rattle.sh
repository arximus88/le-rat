#!/bin/bash
# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0
#
# rattle.sh PACKAGE [CRATE...]: builds the crates of stack/ with the Rattle compiler, and runs their tests.
#
# test.sh does the same with rustc. This one is for the compiler that Rattle is: the stack is plain Rust that
# Rattle takes as it is (a .rs file is in the Rust dialect), so what rustc builds and Rattle refuses, or
# builds and runs differently, is a fault in one of them, and this finds it.
#
# PACKAGE is a folder with rattle (the compiler) and std/ (the standard library, built: core.rti,
# core.rtc, core.rtg and core.rts for each of its seven crates), as the unofficial packages of the compiler
# ship them. Nothing is proved: every build is --unproved, so run this in a sandbox and trust no result as a
# theorem. No Bazel and no network. STACK_OUT names the folder for the outputs (default: a new one).
# STACK_JOBS (default 4) is how many crates run their tests side by side, STACK_TEST_TIMEOUT (default 60)
# the seconds that one test may take.
#
# For each crate, in the order of test.sh: its library, then its tests, then each test in a process of its
# own (the harness of rattle/bazel/harness, as the Bazel rule rattle_test runs it), and the programs
# (src/main.rs) of the crates that have one. notes is also started and asked for /health.
#
# What does not pass yet is listed below, each with its reason. The list has to stay true in both directions:
# a crate or a test that fails and is not listed is an error, and one that is listed and passes is an error,
# so whoever fixes it also deletes its line. The exit status is 0 only when both hold.
set -uo pipefail
cd "$(dirname "$0")"

# ---- what does not pass yet: "crate|reason" or "crate::path::of::the_test|reason" ----------------------

# The library does not build. Its dependents are not built either, and are not listed.
KNOWN_LIBRARY=(
  "ui_state|T: 'static is not Any under Rattle, which wants T: Any in a generic function (its witness of Spelled); the same source with Any is taken by rustc too: components.rs, 14 errors; ui_web, ui_server and ui_live wait for it"
  "rpc|T: 'static is not Any under Rattle, which wants T: Any in a generic function (its witness of Spelled); the same source with Any is taken by rustc too: context.rs, state.rs, upload.rs, lib.rs, 9 errors"
)

# The library builds, but its tests do not.
KNOWN_TESTS_DO_NOT_BUILD=(
  "http|include_str!(\"../heads.txt\") in tests.rs is outside src/"
  "ui|tests/html.rs and tests/markup.rs run rustc with std::process::Command, which Rattle's std does not have"
  "metrics|tests.rs moves response.body out of an http::Response, which has private fields: Rattle refuses a move out of a field of such a struct from another crate"
  "postgres|Option<&str> is not ToParam under Rattle (impl<T: ToParam + ?Sized> ToParam for &T does not cover &str): tests.rs:788 and :1029"
)

# The test builds and runs, and fails.
KNOWN_TEST_FAILS=(
  "jobs::tests::a_queue_retries_failures_with_doubling_waits_and_shuts_down_gracefully|a panic aborts the process under Rattle, so catch_unwind catches nothing"
  "log::tests::a_writer_that_panics_is_a_lost_line_and_the_sink_goes_on|a panic aborts the process under Rattle, so catch_unwind catches nothing"
  "log::tests::a_5xx_is_an_error_line_and_a_panic_is_500_and_goes_on_to_the_server|a panic aborts the process under Rattle, so catch_unwind catches nothing"
  "middleware::tests::layers_see_a_404_and_a_405_and_a_panic_skips_them|a panic aborts the process under Rattle, so catch_unwind catches nothing"
  "server::tests::a_panicking_handler_gets_500|a panic aborts the process under Rattle, so catch_unwind catches nothing"
  "server::tests::the_server_answers_over_a_real_socket_and_survives_a_panic|a panic aborts the process under Rattle, so catch_unwind catches nothing"
  "server::tests::a_panicking_handler_closes_the_connection|a panic aborts the process under Rattle, so catch_unwind catches nothing"
  "server::tests::a_streamed_body_that_fails_is_cut_with_no_end_and_the_connection_closes|a panic aborts the process under Rattle, so catch_unwind catches nothing"
  "server::tests::a_failure_in_the_first_piece_gives_a_clean_500_not_a_cut_200|a panic aborts the process under Rattle, so catch_unwind catches nothing"
  "server::tests::switch::a_101_hands_the_socket_over_with_the_bytes_read_past_the_request|a panic aborts the process under Rattle, so catch_unwind catches nothing"
)
# ---------------------------------------------------------------------------------------------------------

# folder:crate_name:dependencies (comma separated crate names), in build order: the list of test.sh
CRATES=()
while IFS=: read -r folder name deps; do CRATES+=("$folder:$name:$deps"); done < <(sed -n '/^CRATES=(/,/^)/p' test.sh | grep '"' | tr -d ' "')

if [ $# -lt 1 ] || [ ! -x "$1/rattle" ] || [ ! -f "$1/std/std.rti" ]; then
  echo "usage: rattle.sh PACKAGE [CRATE...]   (PACKAGE holds rattle and std/)" >&2
  exit 2
fi
package=$(cd "$1" && pwd)
shift
for crate in "$@"; do
  for spec in "${CRATES[@]}"; do
    [[ ${spec%%:*} == "$crate" ]] && continue 2
  done
  printf 'rattle.sh: unknown crate %q\n' "$crate" >&2
  exit 2
done
want=" $* "

rattle=$package/rattle
std=$package/std
libraries=core,os,access,heap,global,alloc,std
harness_source=$(cd ../rattle/bazel/harness && pwd)
out=$(realpath -m "${STACK_OUT:-$(mktemp -d)}")
mkdir -p "$out"/{lib,tests,run,log,harness,programs}
cp "$harness_source/plain.rt" "$harness_source/protocol.rt" "$out/harness/"
here=$(pwd)

declare -A folder_of deps_of
for spec in "${CRATES[@]}"; do
  IFS=: read -r folder name deps <<< "$spec"
  folder_of[$name]=$folder
  deps_of[$name]=$deps
done

# The interface options for a crate: the standard library's, and each direct dependency's from $2.
interfaces() {
  local name=$1 where=$2 dep
  for dep in core alloc std; do printf '%s\n' --interface "$std/$dep.rti" --codegen-interface "$std/$dep.rtc"; done
  for dep in ${deps_of[$name]//,/ }; do printf '%s\n' --interface "$where/$dep.rti" --codegen-interface "$where/$dep.rtc"; done
}

# The crates below one, in build order, without it.
below_seen=
below_walk() {
  local dep
  for dep in ${deps_of[$1]//,/ }; do below_walk "$dep"; done
  [[ " $below_seen " == *" $1 "* ]] || below_seen+=" $1"
}
below() { below_seen=; below_walk "$1"; local c; for c in $below_seen; do [ "$c" = "$1" ] || echo "$c"; done; }

# build_crate NAME ROOT WHERE [--tests]: interface, bodies and object of one crate into WHERE
build_crate() {
  local name=$1 root=$2 where=$3 tests=${4:-} dep
  local common=(--library-crates "$libraries" --crate-name "$name" ${tests:+$tests})
  local opts=(); mapfile -t opts < <(interfaces "$name" "$out/lib")
  local exports=() lib; for lib in ${libraries//,/ }; do exports+=("$std/$lib.rtg"); done
  for dep in $(below "$name"); do exports+=("$out/lib/$dep.rtg"); done
  mkdir -p "$where"
  "$rattle" interface "${common[@]}" --output "$where/$name.rti" --codegen-output "$where/$name.rtc" "${opts[@]}" "$root" &&
  "$rattle" bodies "${common[@]}" --output "$where/$name.rtb" --export-output "$where/$name.rtg" "${opts[@]}" "$root" &&
  "$rattle" object "${common[@]}" --output "$where/$name.rto" "$where/$name.rtb" "${exports[@]}" &&
  ln -sfn "$name.rto" "$where/$name.rts"
}

# link_program NAME ROOT DIRECT_DEPENDENCIES TESTS_CRATE_DIR: a program (or harness) crate NAME, linked to every crate below
link_program() {
  local name=$1 root=$2 direct=$3 tested=${4:-} dep lib
  local common=(--library-crates "$libraries" --crate-name "$name") opts=() exports=() objects=() seen=
  for lib in core alloc std; do opts+=(--interface "$std/$lib.rti" --codegen-interface "$std/$lib.rtc"); done
  for lib in ${libraries//,/ }; do exports+=("$std/$lib.rtg"); objects+=("$std/$lib.rts"); done
  for dep in $direct; do
    local where=$out/lib; [ "$dep" = "$tested" ] && where=$out/tests
    opts+=(--interface "$where/$dep.rti" --codegen-interface "$where/$dep.rtc")
    for lib in $(below "$dep") "$dep"; do
      [[ " $seen " == *" $lib "* ]] && continue
      seen+=" $lib"
      where=$out/lib; [ "$lib" = "$tested" ] && where=$out/tests
      exports+=("$where/$lib.rtg"); objects+=("$where/$lib.rts")
    done
  done
  "$rattle" interface "${common[@]}" --output "$out/programs/$name.rti" --codegen-output "$out/programs/$name.rtc" "${opts[@]}" "$root" &&
  "$rattle" bodies "${common[@]}" --output "$out/programs/$name.rtb" --export-output "$out/programs/$name.rtg" "${opts[@]}" "$root" &&
  "$rattle" object "${common[@]}" --output "$out/programs/$name.rto" "$out/programs/$name.rtb" "${exports[@]}" &&
  "$rattle" link --unproved "${common[@]}" --output "$out/programs/$name" "${objects[@]}" "$out/programs/$name.rto"
}

first_error() { grep -m1 '^error' "$1" | cut -c1-200; }
selected() { [ -z "${want// /}" ] || [[ $want == *" $1 "* ]]; }

# ---- the libraries, in order ------------------------------------------------------------------------------
echo "== libraries"
for spec in "${CRATES[@]}"; do
  IFS=: read -r folder name deps <<< "$spec"
  blocked=
  for dep in ${deps//,/ }; do
    [ "$(cat "$out/log/$dep.lib" 2>/dev/null)" = ok ] || blocked=$dep
  done
  if [ -n "$blocked" ]; then
    echo "blocked:$blocked" > "$out/log/$name.lib"; echo "  $folder: not built, since $blocked did not build"; continue
  fi
  if build_crate "$name" "$here/$folder/src/lib.rs" "$out/lib" > "$out/log/$name.lib.log" 2>&1; then
    echo ok > "$out/log/$name.lib"; echo "  $folder: ok"
  else
    echo failed > "$out/log/$name.lib"; echo "  $folder: FAILED: $(first_error "$out/log/$name.lib.log")"
  fi
done

# ---- one crate's tests: build with --tests, list, build the harness, run each test -----------------------
run_crate() {
  local folder=$1 name=$2 deps=$3 id test expected text status reason passed=0 failed=0
  local log=$out/log/$name
  [ "$(cat "$out/log/$name.lib")" = ok ] || { echo "no library" > "$log.tests"; return; }
  if ! build_crate "$name" "$here/$folder/src/lib.rs" "$out/tests" --tests > "$log.tests.log" 2>&1; then
    echo "failed to build" > "$log.tests"; first_error "$log.tests.log" >> "$log.tests"; return
  fi
  local opts=(); mapfile -t opts < <(interfaces "$name" "$out/lib")
  if ! "$rattle" test-list --library-crates "$libraries" --crate-name "$name" --tests --output "$log.list" "${opts[@]}" "$here/$folder/src/lib.rs" > "$log.list.log" 2>&1; then
    echo "failed to list" > "$log.tests"; first_error "$log.list.log" >> "$log.tests"; return
  fi
  if ! link_program "${name}_tests" "$out/harness/plain.rt" "$name" "$name" > "$log.harness.log" 2>&1; then
    echo "failed to link the harness" > "$log.tests"; first_error "$log.harness.log" >> "$log.tests"; return
  fi
  : > "$log.results"
  while read -r id test expected text; do
    if [ "$expected" = ignored ]; then echo "ignored $test" >> "$log.results"; continue; fi
    status=0
    { timeout "${STACK_TEST_TIMEOUT:-60}" "$out/programs/${name}_tests" "$id" < /dev/null > "$log.$id.out" 2>&1; } 2> /dev/null || status=$?
    reason=
    case $status in
      50) ;;
      132) reason=panicked ;;
      133) reason="ran out of room" ;;
      124) reason="timed out" ;;
      51) reason="returned an error" ;;
      *) reason="status $status" ;;
    esac
    # #[should_panic]: a panic passes, and with a text, the text has to be in the message (the text is in hexadecimal)
    if [ "$expected" = panics ]; then
      if [ $status = 132 ] && grep -qF -- "$(printf "$(sed 's/../\\x&/g' <<< "$text")")" "$log.$id.out"; then reason=; else reason=${reason:-"did not panic"}; fi
    fi
    if [ -z "$reason" ]; then echo "ok $test" >> "$log.results"; else echo "FAILED $test: $reason" >> "$log.results"; fi
  done < "$log.list"
  echo ran > "$log.tests"
}

echo "== tests"
for spec in "${CRATES[@]}"; do
  IFS=: read -r folder name deps <<< "$spec"
  selected "$folder" || continue
  run_crate "$folder" "$name" "$deps" &
  # a few at a time
  while [ "$(jobs -rp | wc -l)" -ge "${STACK_JOBS:-4}" ]; do wait -n; done
done
wait

# ---- programs ---------------------------------------------------------------------------------------------
echo "== programs"
for spec in "${CRATES[@]}"; do
  IFS=: read -r folder name deps <<< "$spec"
  selected "$folder" || continue
  [ -f "$folder/src/main.rs" ] || continue
  [ "$(cat "$out/log/$name.lib")" = ok ] || continue
  direct="$name ${deps//,/ }"
  if link_program "${name}_main" "$here/$folder/src/main.rs" "$direct" > "$out/log/$name.main.log" 2>&1; then
    echo ok > "$out/log/$name.main"; echo "  $folder: built"
  else
    echo failed > "$out/log/$name.main"; echo "  $folder: FAILED: $(first_error "$out/log/$name.main.log")"
  fi
done

# notes: start it and ask for /health
if [ "$(cat "$out/log/notes.main" 2>/dev/null)" = ok ]; then
  port=$((20000 + RANDOM % 20000))
  "$out/programs/notes_main" "127.0.0.1:$port" > "$out/log/notes.run" 2>&1 &
  server=$!
  answer=
  for _ in $(seq 1 50); do
    if exec 3<> "/dev/tcp/127.0.0.1/$port" 2> /dev/null; then
      printf 'GET /health HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n' >&3
      answer=$(timeout 5 cat <&3); exec 3>&-
      break
    fi
    sleep 0.1
  done
  kill "$server" 2> /dev/null; wait "$server" 2> /dev/null
  if [[ $answer == "HTTP/1.1 200 OK"* && $answer == *$'\r\n\r\nok' ]]; then echo "  notes: answers GET /health"; echo ok > "$out/log/notes.smoke"
  else echo "  notes: FAILED to answer GET /health: ${answer:0:80}"; echo failed > "$out/log/notes.smoke"; fi
fi

# ---- the verdict ------------------------------------------------------------------------------------------
echo "== results"
problems=0
problem() { echo "ERROR: $*"; problems=$((problems + 1)); }
listed() { local entry; for entry in "${@:2}"; do [ "${entry%%|*}" = "$1" ] && { echo "${entry#*|}"; return 0; }; done; return 1; }

printf '%-14s %-9s %-26s %s\n' crate library tests "passed/failed"
for spec in "${CRATES[@]}"; do
  IFS=: read -r folder name deps <<< "$spec"
  selected "$folder" || continue
  lib=$(cat "$out/log/$name.lib")
  tests=$(head -1 "$out/log/$name.tests" 2> /dev/null || echo "-")
  counts=-
  if reason=$(listed "$name" "${KNOWN_LIBRARY[@]}"); then
    [ "$lib" = failed ] || problem "$name: listed in KNOWN_LIBRARY, but its library is $lib: delete the line if it builds ($reason)"
  else
    # a crate that is blocked by one that does not build is no news: the one below is judged on its own
    [ "$lib" = failed ] && problem "$name: the library does not build and is not listed: $(first_error "$out/log/$name.lib.log")"
  fi
  if [ "$lib" = ok ]; then
    if reason=$(listed "$name" "${KNOWN_TESTS_DO_NOT_BUILD[@]}"); then
      [ "$tests" = ran ] && problem "$name: the tests build and run now: delete it from KNOWN_TESTS_DO_NOT_BUILD ($reason)"
    else
      [ "$tests" = ran ] || problem "$name: the tests did not run and the crate is not listed: $(sed -n 2p "$out/log/$name.tests" 2> /dev/null)"
    fi
  fi
  if [ "$tests" = ran ]; then
    p=$(grep -c '^ok ' "$out/log/$name.results"); f=$(grep -c '^FAILED ' "$out/log/$name.results"); counts="$p/$f"
    while read -r line; do
      test=${line#FAILED }; test=${test%%: *}
      listed "$test" "${KNOWN_TEST_FAILS[@]}" > /dev/null || problem "$test fails and is not listed (see $out/log/$name.results)"
    done < <(grep '^FAILED ' "$out/log/$name.results")
    for entry in "${KNOWN_TEST_FAILS[@]}"; do
      test=${entry%%|*}
      [[ $test == "$name"::* ]] || continue
      if grep -qF "ok $test" "$out/log/$name.results"; then problem "$test passes now: delete it from KNOWN_TEST_FAILS"
      elif ! grep -qF "FAILED $test: " "$out/log/$name.results"; then problem "$test is listed but is not one of the crate's tests"; fi
    done
  fi
  printf '%-14s %-9s %-26s %s\n' "$folder" "${lib/blocked:/blocked by }" "${tests:0:26}" "$counts"
done
for spec in "${CRATES[@]}"; do
  IFS=: read -r folder name deps <<< "$spec"
  selected "$folder" || continue
  [ -f "$out/log/$name.main" ] && [ "$(cat "$out/log/$name.main")" != ok ] && problem "$name: the program does not build"
done
[ -f "$out/log/notes.smoke" ] && [ "$(cat "$out/log/notes.smoke")" != ok ] && problem "notes does not answer GET /health"
if [ $problems -ne 0 ]; then echo "rattle.sh: $problems problem(s); outputs are in $out"; exit 1; fi
echo "rattle.sh: everything is as listed (outputs: $out)"
