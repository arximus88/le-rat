#Requires -Version 7.2
# Відтворює кроки Windows з platforms.yml і перевіряє лічильники кешу, як у antt.yml.

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false   # коди виходу перевіряємо самі

$repo = Join-Path $PSScriptRoot 'repo'
if (-not (Test-Path -LiteralPath $repo)) { $repo = Split-Path $PSScriptRoot }
$antt = Join-Path $repo 'antt'
$run = Join-Path $PSScriptRoot "runs\$(Get-Date -Format 'yyyyMMdd-HHmmss')-$([guid]::NewGuid().ToString('N').Substring(0, 8))"
$cache = Join-Path $run 'cache'
$oldCache = $env:ANTT_CACHE_DIR

function Invoke-Logged([string]$Log, [string]$Command, [string[]]$Arguments) {
    Write-Host "> $Command $Arguments"
    $path = Join-Path $run $Log
    & $Command @Arguments 2>&1 | ForEach-Object { "$_" } | Tee-Object -FilePath $path |
        Where-Object { $Log -eq 'build.log' -or $_ -match 'library `std`|^kernel:|^checked:|^passed$|^PASS$' } | Out-Host
    if ($LASTEXITCODE -ne 0) {
        Get-Content -LiteralPath $path -Tail 16 | Out-Host
        throw "$Command завершився з кодом $LASTEXITCODE. Журнал у $path"
    }
    Get-Content -LiteralPath $path -Raw -Encoding utf8
}

# Кількість усіх модулів std і тих, що завантажені з кешу.
function Get-StdSummary([string]$Output) {
    if ($Output -match 'cannot tell which build it is') { throw 'antt не визначив свою збірку, кеш вимкнено' }
    $m = [regex]::Match($Output, 'library `std`: (\d+) module\(s\)(?: \((\d+) unchanged, loaded from the cache \(elaboration taken from it\)\))?, (\d+) declaration\(s\) admitted, 0 not\b')
    if (-not $m.Success -or [int]$m.Groups[1].Value -eq 0 -or [int]$m.Groups[3].Value -eq 0) {
        throw 'Немає підсумку успішної перевірки непорожньої бібліотеки std.'
    }
    [pscustomobject]@{
        Modules = [int]$m.Groups[1].Value
        Loaded = [int]$m.Groups[2].Value
        Declarations = [int]$m.Groups[3].Value
    }
}

Push-Location -LiteralPath $antt
try {
    New-Item -ItemType Directory -Path $cache | Out-Null
    Write-Host "Журнали у $run"

    # Під час першої спроби Git зберіг шлях до hash.rs як звичайний текст.
    $link = 'antt/crates/antt-bytes/src/hash.rs'
    $item = Get-Item -LiteralPath (Join-Path $repo $link)
    $expected = git -C $repo cat-file blob "HEAD:$link"
    if ($LASTEXITCODE -ne 0) { throw "git не прочитав ціль лінка $link" }
    if ($item.LinkType -ne 'SymbolicLink' -or ($item.Target -replace '\\', '/') -cne $expected -or
        -not $item.ResolveLinkTarget($true).Exists) {
        throw "$link не є робочим символічним лінком на $expected (потрібен checkout із core.symlinks=true)"
    }

    # Явно вказуємо каталог результатів на випадок стороннього CARGO_TARGET_DIR.
    $null = Invoke-Logged 'build.log' 'cargo' @('build', '--locked', '--release', '-p', 'antt', '-p', 'antt-core', '--target-dir', 'target')

    $exe = Join-Path $antt 'target\release\antt.exe'
    $core = Join-Path $antt 'target\release\antt-core.exe'
    foreach ($path in $exe, $core) {
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "немає $path" }
    }

    $env:ANTT_CACHE_DIR = $cache   # новий абсолютний каталог, спільний для обох check
    $first = Get-StdSummary (Invoke-Logged 'check1.log' $exe @('check', 'lib'))
    $second = Get-StdSummary (Invoke-Logged 'check2.log' $exe @('check', 'lib'))
    if ($first.Loaded -ne 0 -or $second.Modules -ne $first.Modules -or
        $second.Declarations -ne $first.Declarations -or $second.Loaded -ne $second.Modules) {
        throw "Перевірки std не збіглися. Перший запуск $first. Другий запуск $second."
    }

    # Перевіряємо дані з цього запуску обома ядрами й вимагаємо конкретну теорему.
    $verdict = Invoke-Logged 'kernels.log' $core @('--kernel', 'both', '--show', 'std.Nat.add_comm', $cache)
    if ($verdict -notmatch '(?m)^kernel: new\r?$' -or $verdict -notmatch '(?m)^kernel: proved\r?$' -or
        $verdict -notmatch 'std\.Nat\.add_comm' -or $verdict.TrimEnd() -notmatch '(?m)^passed\z') {
        throw 'Не підтверджено результат обох ядер для std.Nat.add_comm.'
    }
    $smoke = Join-Path $PSScriptRoot 'proof-smoke\run.ps1'
    $null = Invoke-Logged 'proofs.log' (Join-Path $PSHOME 'pwsh.exe') @('-NoProfile', '-File', $smoke, '-Antt', $exe)
    [ordered]@{
        commit = git rev-parse HEAD
        rustc = rustc --version
        files = Get-FileHash -LiteralPath $exe, $core -Algorithm SHA256 | Select-Object Path, Hash
        cold = $first
        warm = $second
        theorem = 'std.Nat.add_comm'
        kernels = @('new', 'proved')
        smoke = 'passed'
    } | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $run 'result.json') -Encoding utf8
    Write-Host "Готово. Перевірено $($first.Declarations) декларацій std. Повторно завантажено з кешу $($second.Loaded) із $($second.Modules) модулів."
}
finally {
    $env:ANTT_CACHE_DIR = $oldCache
    Pop-Location
}
