<#
.SYNOPSIS
    Installs (or updates) a built comp next to an Etterna install.

.DESCRIPTION
    - Copies the built game (Program\comp.exe and its DLLs) and the game data
      folders (Themes, NoteSkins, Data, ...) from this repository to the
      destination. Existing Save, Songs, Cache, Logs and Screenshots folders are
      never touched, so running it again only updates the game.
    - Copies the custom dance noteskins from the Etterna install: every folder in
      Etterna's NoteSkins\dance that is not one of comp's stock noteskins.
      They are copied, never moved; the Etterna install is only read.
    - Points comp at Etterna's Songs folder (AdditionalSongFolders) and makes
      pack downloads install there, so both games share one song library.
      Only these two preferences are written; everything else in
      Save\Preferences.ini is left as it is.

    Nothing from the Etterna profile (scores, settings, keybinds) is copied.

.EXAMPLE
    .\tools\install-comp.ps1
    .\tools\install-comp.ps1 -Destination D:\Games\comp -EtternaPath D:\Games\Etterna
#>
[CmdletBinding()]
param(
    [string]$Destination = "C:\Games\comp",
    [string]$EtternaPath = "C:\Games\Etterna",
    # Skip copying custom noteskins from Etterna
    [switch]$NoNoteskins,
    # Do not link Etterna's Songs folder or change where packs download
    [switch]$NoSongLink
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot

function Copy-Tree([string]$from, [string]$to) {
    # /E: subfolders, no deletes in the destination. Exit codes below 8 are success.
    robocopy $from $to /E /NFL /NDL /NJH /NJS /NP /R:1 /W:1 | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE): $from -> $to" }
}

function Set-IniValue([string]$path, [string]$section, [string]$key, [string]$value) {
    $lines = [System.Collections.Generic.List[string]]::new()
    if (Test-Path $path) { $lines.AddRange([string[]](Get-Content -LiteralPath $path -Encoding UTF8)) }

    $sectionStart = -1
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i].Trim() -eq "[$section]") { $sectionStart = $i; break }
    }
    if ($sectionStart -lt 0) {
        $lines.Add("[$section]")
        $lines.Add("$key=$value")
    } else {
        $end = $lines.Count
        for ($i = $sectionStart + 1; $i -lt $lines.Count; $i++) {
            if ($lines[$i].TrimStart().StartsWith("[")) { $end = $i; break }
        }
        $found = $false
        for ($i = $sectionStart + 1; $i -lt $end; $i++) {
            if ($lines[$i] -match "^\s*$([regex]::Escape($key))\s*=") {
                $lines[$i] = "$key=$value"; $found = $true; break
            }
        }
        if (-not $found) { $lines.Insert($end, "$key=$value") }
    }
    $utf8NoBom = New-Object System.Text.UTF8Encoding $false
    [System.IO.File]::WriteAllLines($path, $lines, $utf8NoBom)
}

# 1. The built game
$exe = Join-Path $repo "Program\comp.exe"
if (-not (Test-Path $exe)) {
    throw "Program\comp.exe not found. Build comp first (Release)."
}
if (Get-Process -Name comp -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($Destination, [StringComparison]::OrdinalIgnoreCase) }) {
    throw "comp is running from $Destination. Close it first."
}

Write-Host "Installing comp to $Destination"
New-Item -ItemType Directory -Force -Path $Destination | Out-Null

$programDest = Join-Path $Destination "Program"
New-Item -ItemType Directory -Force -Path $programDest | Out-Null
Get-ChildItem (Join-Path $repo "Program") -File |
    Where-Object { $_.Extension -in ".exe", ".dll" -and $_.Name -notlike "Etterna*" } |
    ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination $programDest -Force }

# 2. Game data folders (stock content only, from the repository)
$dataFolders = "Announcers", "Assets", "BGAnimations", "BackgroundEffects",
               "BackgroundTransitions", "Data", "NoteSkins", "Scripts", "Themes"
foreach ($folder in $dataFolders) {
    $src = Join-Path $repo $folder
    if (Test-Path $src) { Copy-Tree $src (Join-Path $Destination $folder) }
}
foreach ($folder in "Save", "Songs") {
    New-Item -ItemType Directory -Force -Path (Join-Path $Destination $folder) | Out-Null
}

# 3. Custom dance noteskins from Etterna
$etternaFound = Test-Path (Join-Path $EtternaPath "Program")
if (-not $NoNoteskins) {
    $etternaSkins = Join-Path $EtternaPath "NoteSkins\dance"
    if ($etternaFound -and (Test-Path $etternaSkins)) {
        $stock = Get-ChildItem (Join-Path $repo "NoteSkins\dance") -Directory | ForEach-Object Name
        $custom = Get-ChildItem $etternaSkins -Directory | Where-Object { $_.Name -notin $stock }
        foreach ($skin in $custom) {
            Copy-Tree $skin.FullName (Join-Path $Destination "NoteSkins\dance\$($skin.Name)")
            Write-Host "  noteskin: $($skin.Name)"
        }
        if (-not $custom) { Write-Host "  no custom noteskins found" }
    } else {
        Write-Host "  Etterna not found at $EtternaPath, skipping noteskins"
    }
}

# 4. Shared song library
$prefs = Join-Path $Destination "Save\Preferences.ini"
$etternaSongs = Join-Path $EtternaPath "Songs"
if (-not $NoSongLink -and (Test-Path $etternaSongs)) {
    Set-IniValue $prefs "Options" "AdditionalSongFolders" $etternaSongs
    Set-IniValue $prefs "Options" "downloadPacksToAdditionalSongs" "1"
    Write-Host "  songs: $etternaSongs (pack downloads go there too)"
} elseif (-not $NoSongLink) {
    Write-Host "  $etternaSongs not found; comp uses its own Songs folder"
}

Write-Host "Done. Start $programDest\comp.exe"
