# Fetches the pinned reference sources, for reading only, into the temp folder.
# Usage: .\scripts\fetch-refs.ps1 [name...]     (no names: all of scripts\pins.txt)
# Never run Cargo in them and never copy them into this repository.
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Names)

$ErrorActionPreference = 'Stop'
$root = if ($env:SABLE_REFS_DIR) { $env:SABLE_REFS_DIR } else { Join-Path $env:TEMP 'sable_sunrise_refs' }
New-Item -ItemType Directory -Force -Path $root | Out-Null

function Invoke-Git {
    & git @args
    if ($LASTEXITCODE -ne 0) { throw "git $args failed with exit code $LASTEXITCODE" }
}

$pins = Get-Content (Join-Path $PSScriptRoot 'pins.txt') |
    Where-Object { $_.Trim() -and -not $_.StartsWith('#') } |
    ForEach-Object {
        $name, $url, $sha = $_.Split('|').Trim()
        [pscustomobject]@{ Name = $name; Url = $url; Sha = $sha }
    }
if ($Names) {
    $unknown = $Names | Where-Object { $_ -notin $pins.Name }
    if ($unknown) { throw "Not in scripts\pins.txt: $unknown" }
    $pins = $pins | Where-Object { $_.Name -in $Names }
}

foreach ($pin in $pins) {
    $dir = Join-Path $root $pin.Name
    if (Test-Path (Join-Path $dir '.git')) {
        $head = Get-Content (Join-Path $dir '.git/HEAD') -TotalCount 1
        if ($head -eq $pin.Sha) {
            Write-Host "$($pin.Name): already at $($pin.Sha)"
            continue
        }
        Invoke-Git -C $dir remote set-url origin $pin.Url
    }
    else {
        Invoke-Git init --quiet $dir
        Invoke-Git -C $dir remote add origin $pin.Url
    }
    Write-Host "$($pin.Name): fetching $($pin.Sha)"
    # Fetch the commit itself: a shallow clone of a branch need not contain it.
    Invoke-Git -C $dir fetch --quiet --depth 1 origin $pin.Sha
    Invoke-Git -C $dir -c advice.detachedHead=false checkout --quiet FETCH_HEAD
}
Write-Host "References are in $root"
