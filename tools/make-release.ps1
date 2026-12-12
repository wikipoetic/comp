<#
.SYNOPSIS
    Packs a comp release zip from a built repository.

.DESCRIPTION
    Collects Program\comp.exe and its DLLs, the game data folders, the
    licences and the docs into dist\comp-<version>-win64.zip.

    Never included: Save (profiles, settings), Songs, Cache, Logs, custom
    noteskins (only the stock ones in the repository), Etterna.exe, and
    local debug files.

    Build first:
        cmake --build build --config Release --target Etterna

.EXAMPLE
    .\tools\make-release.ps1
    .\tools\make-release.ps1 -Version 0.1.0
#>
[CmdletBinding()]
param(
    # defaults to the version in Themes\comp\Scripts\00 ThemeInfo.lua
    [string]$Version = ""
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot

if ($Version -eq "") {
    $info = Get-Content (Join-Path $repo "Themes\comp\Scripts\00 ThemeInfo.lua") -Raw
    if ($info -match 'Version\s*=\s*"([^"]+)"') { $Version = $Matches[1] } else { throw "No version found; pass -Version" }
}

$exe = Join-Path $repo "Program\comp.exe"
if (-not (Test-Path $exe)) { throw "Program\comp.exe not found. Build first." }

$name = "comp-$Version-win64"
$dist = Join-Path $repo "dist"
$stage = Join-Path $dist $name
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null

function Copy-Tree([string]$from, [string]$to, [string[]]$excludeFiles = @(), [string[]]$excludeDirs = @()) {
    $args = @($from, $to, "/E", "/NFL", "/NDL", "/NJH", "/NJS", "/NP", "/R:1", "/W:1")
    if ($excludeFiles.Count -gt 0) { $args += "/XF"; $args += $excludeFiles }
    if ($excludeDirs.Count -gt 0) { $args += "/XD"; $args += $excludeDirs }
    robocopy @args | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE): $from" }
}

# the game
New-Item -ItemType Directory -Force (Join-Path $stage "Program") | Out-Null
Copy-Item $exe (Join-Path $stage "Program")
Get-ChildItem (Join-Path $repo "Program") -Filter *.dll | Copy-Item -Destination (Join-Path $stage "Program")

# data
$dataFolders = "Announcers", "Assets", "BGAnimations", "BackgroundEffects",
               "BackgroundTransitions", "Data", "NoteSkins", "Scripts"
foreach ($folder in $dataFolders) {
    $src = Join-Path $repo $folder
    if (Test-Path $src) { Copy-Tree $src (Join-Path $stage $folder) }
}
# shipped themes: comp and the two it builds on
foreach ($theme in "comp", "Rebirth", "_fallback") {
    Copy-Tree (Join-Path $repo "Themes\$theme") (Join-Path $stage "Themes\$theme") @("_comp debug.lua")
}
# empty folders the game expects
foreach ($folder in "Songs", "Save", "Cache", "Logs") {
    New-Item -ItemType Directory -Force (Join-Path $stage $folder) | Out-Null
}

# docs and licences
Copy-Item (Join-Path $repo "README.md"), (Join-Path $repo "LICENSE"), (Join-Path $repo "THIRD_PARTY.md"), (Join-Path $repo "STEPMANIA.TXT") $stage
New-Item -ItemType Directory -Force (Join-Path $stage "tools\lib") | Out-Null
Copy-Item (Join-Path $repo "tools\install-comp.ps1"), (Join-Path $repo "tools\import-etterna-layout.ps1") (Join-Path $stage "tools")
Copy-Item (Join-Path $repo "tools\lib\*.ps1") (Join-Path $stage "tools\lib")

$licenses = Join-Path $stage "Licenses"
New-Item -ItemType Directory -Force $licenses | Out-Null
$licenseFiles = @{
    "LuaJIT.txt" = "extern\luajit\COPYRIGHT"
    "SQLiteCpp.txt" = "extern\SQLiteCpp\LICENSE.txt"
    "fmt.txt" = "extern\fmt\LICENSE"
    "plog.txt" = "extern\plog\LICENSE"
    "filesystem.txt" = "extern\filesystem\LICENSE"
    "RapidJSON.txt" = "extern\rapidjson\license.txt"
    "jwt-cpp.txt" = "extern\jwt-cpp-0.6.0\LICENSE"
    "curl.txt" = "extern\curl\COPYING"
    "PCRE.txt" = "extern\pcre\COPYING"
    "libogg.txt" = "extern\newogg\COPYING"
    "libvorbis.txt" = "extern\newvorbis\COPYING"
    "libmad-GPL2.txt" = "extern\mad-0.15.1b\COPYING"
    "muFFT.txt" = "extern\muFFT\COPYING"
    "GLEW.txt" = "extern\glew-1.5.8\LICENSE.txt"
    "Discord-SDK.txt" = "extern\discord\License-Notices.txt"
    "Inter-OFL.txt" = "tools\fonts\inter\LICENSE.txt"
    "Manrope-OFL.txt" = "tools\fonts\manrope\OFL.txt"
    "Montserrat-OFL.txt" = "tools\fonts\montserrat\OFL.txt"
    "PlusJakartaSans-OFL.txt" = "tools\fonts\plusjakartasans\OFL.txt"
    "mania-tracker.txt" = "extern\mania-tracker\LICENSE"
    "dan-calc-LeoBlack.txt" = "extern\mania-tracker\algorithms\dan-calc\LICENSE-LEOBLACK"
}
foreach ($entry in $licenseFiles.GetEnumerator()) {
    $src = Join-Path $repo $entry.Value
    if (Test-Path $src) { Copy-Item $src (Join-Path $licenses $entry.Key) }
    else { Write-Warning "licence file missing: $($entry.Value)" }
}

# nothing personal may end up in the zip
$bad = Get-ChildItem $stage -Recurse -File | Where-Object {
    $_.FullName -match '\\Save\\.+|\\Songs\\.+|\\Logs\\.+|\\Cache\\.+|_comp debug\.lua$|Etterna\.exe$|\.db$|Preferences\.ini$|Keymaps\.ini'
}
if ($bad) { $bad | ForEach-Object { Write-Error "unexpected file in release: $($_.FullName)" }; throw "release check failed" }

$zip = Join-Path $dist "$name.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
# entries are written one by one so names use forward slashes (the zip
# standard; Windows PowerShell 5 would write backslashes) and empty
# folders the game expects are kept
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$stream = [IO.File]::Open($zip, [IO.FileMode]::CreateNew)
$archive = New-Object IO.Compression.ZipArchive($stream, [IO.Compression.ZipArchiveMode]::Create)
try {
    $root = (Resolve-Path $stage).Path.TrimEnd('\') + '\'
    foreach ($item in Get-ChildItem $stage -Recurse) {
        $rel = $item.FullName.Substring($root.Length).Replace('\', '/')
        if ($item.PSIsContainer) {
            if (-not (Get-ChildItem $item.FullName -Force | Select-Object -First 1)) {
                $archive.CreateEntry("$rel/") | Out-Null
            }
        } else {
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $item.FullName, $rel, [IO.Compression.CompressionLevel]::Optimal) | Out-Null
        }
    }
} finally {
    $archive.Dispose()
    $stream.Dispose()
}
$size = [math]::Round((Get-Item $zip).Length / 1MB, 1)
"Release: $zip ($size MB)"
