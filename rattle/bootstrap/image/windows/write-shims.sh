#!/usr/bin/env bash
# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0

# write-shims.sh COMPILER FOLDER. Writes FOLDER/antt.shims, the Rust source of the functions that the DLL exports, with a Rattle
# compiler that runs on this machine (Linux): it makes only the interfaces of compiler/antt and below, a few seconds' work (write_shims_alone in
# ../../steps.sh). The Windows machine then takes antt.shims to build.ps1. Pass FOLDER as an absolute path or one that exists.
set -euo pipefail
[ $# = 2 ] || { echo "usage: write-shims.sh COMPILER FOLDER" >&2; exit 2; }
compiler=$(realpath "$1")
mkdir -p "$2"
folder=$(realpath "$2")
cd "$(dirname "$0")/../../.."
# shellcheck source=../../steps.sh
source bootstrap/steps.sh
write_shims_alone "$compiler" "$folder"
[ -s "$folder/antt.shims" ] || { echo "write-shims.sh: $folder/antt.shims is empty or missing" >&2; exit 1; }
echo "$folder/antt.shims: $(grep -c 'extern "C" fn' "$folder/antt.shims") functions"
