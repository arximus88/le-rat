# Copyright 2026 Open Rattle contributors
# SPDX-License-Identifier: Apache-2.0

# build.ps1 -Shims FILE [-Imports FILE] [-Antt DIR] [-Work DIR] [-Relock]
#
# Builds rattle_host.dll, the Rust half of the compiler on Windows, and checks it. Run it in 64-bit Windows PowerShell with rustup and
# the Visual Studio build tools installed. The toolchain is the one in antt's rust-toolchain.toml, which is copied beside the build.
#
#   -Shims    antt.shims, from write-shims.sh on Linux. Required: without it there is nothing to export.
#   -Imports  rattle.imports, from build/stage2 of a Linux build. If given, every shim that the compiler imports has to be exported.
#   -Antt     the antt folder, with files in place of symlinks. Default: ..\..\..\..\antt of this checkout.
#   -Work     where the folder is laid out and built. Default: rattle\build\windows-host. Its subfolder `host` is deleted first.
#
#   -Relock   makes Cargo.lock again, from antt's Cargo.lock, and stops. Cargo keeps every version in it and adds the two local
#             crates. Use it when a crate of antt changed, and read the diff of Cargo.lock: only these two may be new.
#
# Writes $Work\rattle_host.dll and runs test-host.ps1 on it. Any failure stops with a message and a non-zero exit code.
param(
    [Parameter(Mandatory)][string]$Shims,
    [string]$Imports,
    [string]$Antt,
    [string]$Work,
    [switch]$Relock
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Fail([string]$message) { Write-Host "build.ps1: $message" -ForegroundColor Red; exit 1 }
function Copy-Folder([string]$from, [string]$to) {
    robocopy $from $to /MIR /XD target .git /NFL /NDL /NJH /NJS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) { Fail "could not copy $from to $to (robocopy exit code $LASTEXITCODE)" }
}

$here = $PSScriptRoot
$rattle = (Resolve-Path "$here\..\..\..").Path
if (-not $Antt) { $Antt = Join-Path (Split-Path $rattle) 'antt' }
if (-not $Work) { $Work = Join-Path $rattle 'build\windows-host' }

# What the build needs has to be there, and a missing file must not give an empty DLL.
if (-not (Test-Path -LiteralPath $Shims -PathType Leaf)) { Fail "no shims file at '$Shims': write it with write-shims.sh on Linux" }
$shimCount = ([regex]::Matches([System.IO.File]::ReadAllText((Resolve-Path -LiteralPath $Shims).Path), 'unsafe extern "C" fn rattle_shim_')).Count
if ($shimCount -eq 0) { Fail "'$Shims' defines no shim function: it is empty or not the output of write-shims.sh" }
if ($Imports -and -not (Test-Path -LiteralPath $Imports -PathType Leaf)) { Fail "no imports file at '$Imports'" }
foreach ($need in "$Antt\Cargo.toml", "$Antt\rust-toolchain.toml", "$Antt\crates\antt-elab\Cargo.toml", "$rattle\compiler\antt-facade\src\lib.rs", "$rattle\bootstrap\image\allocator.rs") {
    if (-not (Test-Path -LiteralPath $need)) { Fail "missing $need" }
}

# Git for Windows without symlinks leaves a symlink as a small file that holds its target. Cargo would read that as source.
foreach ($folder in "$Antt\crates", "$Antt\kernels", "$Antt\tools\agda2antt", "$rattle\compiler\antt-facade\src") {
    foreach ($file in Get-ChildItem -LiteralPath $folder -Recurse -File | Where-Object { $_.Length -lt 300 }) {
        if ((Get-Content -LiteralPath $file.FullName -Raw) -match '^(\.\./|\./)[\w./-]+\s*$') {
            Fail "$($file.FullName) is a symlink that was checked out as a text file. Use a checkout with symlinks, or a copy made on Linux with cp -rL."
        }
    }
}

# Lay the folder out the way ../main.rs's workspace is (lay_out_image in ../../steps.sh).
$host_ = Join-Path $Work 'host'
if (Test-Path -LiteralPath $host_) { Remove-Item -LiteralPath $host_ -Recurse -Force }
New-Item -ItemType Directory -Force "$host_\facade-crate", "$host_\.cargo", "$host_\antt\tools" | Out-Null
Copy-Folder "$Antt\crates" "$host_\antt\crates"
Copy-Folder "$Antt\kernels" "$host_\antt\kernels"
Copy-Folder "$Antt\tools\agda2antt" "$host_\antt\tools\agda2antt"
Copy-Folder "$rattle\compiler\antt-facade" "$host_\facade"
foreach ($name in 'Cargo.toml', 'rust-toolchain.toml', 'rustfmt.toml') {
    if (Test-Path -LiteralPath "$Antt\$name") { Copy-Item -LiteralPath "$Antt\$name" "$host_\antt\$name" }
}
Copy-Item "$Antt\rust-toolchain.toml" "$host_\rust-toolchain.toml"
Copy-Item "$here\Cargo.toml", "$here\host.rs" $host_
if ($Relock) { Copy-Item "$Antt\Cargo.lock" "$host_\Cargo.lock" } else { Copy-Item "$here\Cargo.lock" "$host_\Cargo.lock" }
Copy-Item "$here\.cargo\config.toml" "$host_\.cargo\config.toml"
Copy-Item "$here\facade\Cargo.toml" "$host_\facade-crate\Cargo.toml"
Copy-Item "$rattle\bootstrap\image\allocator.rs" $host_
Copy-Item -LiteralPath $Shims "$host_\antt.shims"

if ($Relock) {
    Push-Location $host_
    try { cargo metadata --format-version 1 > $null; if ($LASTEXITCODE -ne 0) { Fail "cargo metadata failed" } } finally { Pop-Location }
    Copy-Item "$host_\Cargo.lock" "$here\Cargo.lock"
    Write-Host "build.ps1: wrote $here\Cargo.lock"
    exit 0
}

# --locked: the lock file is the one in this folder, and the build may not change it, which would mean a crate that nobody reviewed.
Push-Location $host_
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { Fail "cargo build failed with exit code $LASTEXITCODE" }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$host_\target" }
} finally { Pop-Location }
$dll = "$target\release\rattle_host.dll"
if (-not (Test-Path -LiteralPath $dll)) { Fail "cargo did not write $dll" }
Copy-Item $dll "$Work\rattle_host.dll"

$check = @{ Dll = "$Work\rattle_host.dll"; Shims = $Shims }
if ($Imports) { $check.Imports = $Imports }
& "$here\test-host.ps1" @check
if ($LASTEXITCODE -ne 0) { Fail "test-host.ps1 failed" }
Write-Host "build.ps1: $Work\rattle_host.dll is built and checked ($shimCount shims)"
