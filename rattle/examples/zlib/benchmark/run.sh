#!/bin/bash
# Copyright 2026 Anthropic PBC
# SPDX-License-Identifier: Apache-2.0

# run.sh [WORK] fetches, builds and measures everything in the folder WORK. README.md lists the settings.
set -euo pipefail
here=$(dirname "$(realpath "$0")")
hash awk bzip2 curl find getconf grep gzip lscpu sed tar taskset xargs
work=${1:-zlib-benchmark}
[ ! -e "$work" ] || [ -d "$work/downloads" ] || { echo "$work has other files" >&2; exit 1; }
mkdir -p "$work"/{downloads,programs,results}

for variant in lean-zip faster assembly; do
  if [ -n "${PROGRAMS:-}" ]; then
    install "$PROGRAMS/rattle-$variant" "$work/programs"
  elif [ ! -f "$work/build.sh.done" ] || [ ! -x "$work/programs/rattle-$variant" ]; then
    (cd "$here" && bazel build --define=variant=$variant //examples/zlib/benchmark/drivers/rattle:driver)
    install "$here/../../../bazel-bin/examples/zlib/benchmark/drivers/rattle/driver" "$work/programs/rattle-$variant"
  fi
done

cd "$work"
grep -o 'https://.*' "$here/sources.txt" | while read -r url; do
  file=downloads/${url##*/}
  [ -z "${MIRROR:-}" ] || url=$MIRROR/${url##*/}
  [ -f "$file" ] || { curl --fail --location --no-progress-meter --retry 3 --output "$file.part" "$url" && mv "$file.part" "$file"; }
done

# The rest needs no network.
export PATH=$PWD/tools/bin:$PATH
step() { echo "$(date +%T) $1"; ${RUN_UNDER:-} "$here/$1"; }
for name in unpack.sh corpus.js build.sh; do
  [ -f $name.done ] || step $name
  touch $name.done
done

load() {
  date -u; cat /proc/loadavg; grep MHz /proc/cpuinfo | cut -d : -f 2 | xargs
  grep -s . /sys/fs/cgroup/cpu.{max,stat} || :
}
{
  echo "CORES=${CORES:-} REPEATS=${REPEATS:-} FILES=${FILES:-} PROGRAMS=${PROGRAMS:-}"
  echo "MIRROR=${MIRROR:-} RUN_UNDER=${RUN_UNDER:-}"
  lscpu; lscpu --extended; head -1 /proc/meminfo; uname -r; getconf GNU_LIBC_VERSION
  grep -s . /sys/kernel/mm/transparent_hugepage/{enabled,defrag} /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor || :
  sha256sum programs/*; load
} > results/machine.txt
step measure.js
load >> results/machine.txt
step report.js
