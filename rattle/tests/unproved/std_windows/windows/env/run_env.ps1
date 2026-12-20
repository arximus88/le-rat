# Needs a Windows machine (std_windows.sh only compiles these programs for Windows). In one folder: environment.exe,
# paths.exe, exitcode.exe and argprint.exe (environment.rt, paths.rt, exitcode.rt and argprint.rt built for Windows),
# cases.txt, one.cmd, and out\drive.exe and out\expected_c.txt (build_ref.cmd makes them; expected_c.txt must equal
# args/expected_c.txt but for line ends). Then: powershell -File run_env.ps1. expected.txt is what it prints;
# got_clean.txt must equal args/expected_c.txt except the cases 55 and 56 (Windows then gives the program's own path,
# which differs by name). -SkipUnicodeCase leaves out the check of a non-ASCII name in the other case, for a build
# without `CompareStringOrdinal`.
# run_env.ps1: sets the variables that the tests need (a Unicode name and value need PowerShell), then runs one.cmd
# in cmd (which gives the child the `=C:` entry), and then compares argprint.exe with the C runtime.
param([switch]$SkipUnicodeCase)
$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $here
$env:RATTLE_TEXT = 'a b=c'
$env:RATTLE_N = '7'
$env:RATTLE_CPUS = [string][Environment]::ProcessorCount
if (-not $SkipUnicodeCase) { $env:RATTLE_CASE = '1' }
[Environment]::SetEnvironmentVariable('RATTLE_LONE', ('x' + [char]0xD800 + 'y'))
$umlauts = [string]::Concat([char]0xC4, [char]0xD6, [char]0xDC) + '_' + [string]::Concat([char]0xFC, 'n', [char]0xEF)
$unicodeValue = [string][char]0x20AC + [char]::ConvertFromUtf32(0x1D11E) + ' ' + [char]0xFC
[Environment]::SetEnvironmentVariable($umlauts, $unicodeValue)
cmd /c one.cmd
Write-Output '== temp_dir with TMP of 100 to 32,000 characters'
# TMP is set for the child only, through ProcessStartInfo, and each child is stopped after 10 s: with a TMP of more
# than 260 characters in the PowerShell session itself, Start-Process (Windows PowerShell 5.1) does not return.
foreach ($n in 100, 250, 259, 260, 261, 300, 32000) {
  $tmp = 'C:\' + ('d' * ($n - 3))
  $psi = New-Object System.Diagnostics.ProcessStartInfo
  $psi.FileName = "$here\environment.exe"; $psi.Arguments = '"a b" "c\"d" e'
  $psi.UseShellExecute = $false; $psi.RedirectStandardOutput = $true
  $psi.EnvironmentVariables['TMP'] = $tmp
  # Up to 260 characters the system uses TMP (and puts a backslash after it); over that it leaves it out and takes TEMP.
  $psi.EnvironmentVariables['RATTLE_TMPWANT'] = if ($n -le 260) { $tmp + '\' } else { $env:TEMP.TrimEnd('\') + '\' }
  $t = [System.Diagnostics.Process]::Start($psi)
  if ($t.WaitForExit(10000)) {
    Write-Output ("TMP of $n characters: " + $t.StandardOutput.ReadToEnd().Trim() + " exit=" + $t.ExitCode)
  } else { $t.Kill(); Write-Output "TMP of $n characters: no end after 10 s" }
}
Write-Output '== argprint against the C runtime'
$proc = Start-Process -FilePath "$here\out\drive.exe" -ArgumentList 'argprint.exe','cases.txt' -NoNewWindow -Wait `
    -RedirectStandardOutput "$here\got.txt" -PassThru
$got = [IO.File]::ReadAllText("$here\got.txt", [Text.UTF8Encoding]::new($false)).Replace("`r", '')
[IO.File]::WriteAllText("$here\got_clean.txt", $got, [Text.UTF8Encoding]::new($false))
Write-Output "drive exit $($proc.ExitCode), $($got.Length) chars"
Write-Output '== process id'
$p = Start-Process -FilePath "$here\environment.exe" -ArgumentList '"a b" "c\"d" e' -NoNewWindow -Wait -PassThru `
    -RedirectStandardOutput "$here\pid.txt"
Write-Output ("shell says " + $p.Id + "; program says " + ((Get-Content "$here\pid.txt") -join ' '))
