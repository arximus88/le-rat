# Smoke test of a native antt.exe: a true text must be accepted and a false one refused
# for its false statement. Nothing is read from or written to AnTT's cache.
# ASCII only, so Windows PowerShell 5.1 reads it the same way as PowerShell 7.
param([string]$Antt)
if (-not $Antt) {
    $repo = Join-Path $PSScriptRoot '..\repo'
    if (-not (Test-Path -LiteralPath $repo)) { $repo = Join-Path $PSScriptRoot '..\..' }
    $Antt = Join-Path $repo 'antt\target\release\antt.exe'
}
if (-not (Test-Path -LiteralPath $Antt)) { Write-Host "NOT RUN: no binary at $Antt"; exit 2 }
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$Antt = (Resolve-Path -LiteralPath $Antt).Path

function Invoke-Check([string]$Name) {
    $src = Join-Path (Join-Path $PSScriptRoot $Name) 'src'
    $text = (& $Antt check --no-cache $src 2>&1 | ForEach-Object { "$_" }) -join "`n"
    $code = $LASTEXITCODE
    Write-Host "--- antt check --no-cache $src`n$text`nexit $code"
    [pscustomobject]@{ Text = $text; Code = $code }
}

Write-Host "binary $Antt"
Write-Host "sha256 $((Get-FileHash -Algorithm SHA256 -LiteralPath $Antt).Hash)"
$good = Invoke-Check 'valid'
$bad = Invoke-Check 'false'

# An error line reads FILE:LINE:COL: Kind: in `declaration`: ...
$errors = @($bad.Text -split "`n" | Where-Object { $_ -match '\.antt:\d+:\d+: ' -and $_ -notmatch ': warning: ' })
$okGood = $good.Code -eq 0 -and $good.Text -match '4 declaration\(s\) admitted, 0 rejected, 0 with holes'
$okBad = $bad.Code -eq 1 -and $bad.Text -match '3 declaration\(s\) admitted, 1 rejected, 0 with holes' -and
    $errors.Count -eq 1 -and $errors[0] -match ': TypeMismatch: in `two_plus_two`:'
Write-Host "true text accepted:                  $okGood"
Write-Host "2+2=5 refused, for that and no more: $okBad"
if ($okGood -and $okBad) { Write-Host 'PASS'; exit 0 }
Write-Host 'FAIL'; exit 1
