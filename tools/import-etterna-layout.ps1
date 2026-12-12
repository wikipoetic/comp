<#
.SYNOPSIS
    Turns the playfield of one Etterna profile into a comp playfield preset.

.DESCRIPTION
    Reads, from an Etterna profile (never changing anything in Etterna):
      - <theme>_settings\playerConfig.lua: HUD layout, notefield position,
        element sizes and HUD toggles (Rebirth or Til Death)
      - Etterna.xml: the profile's 4K modifiers (noteskin, scroll speed,
        Reverse, ...)

    and hands them to comp as a pending import in
    comp\Save\comp_settings\import\. The next time a comp profile starts the
    game (Game Start on the title screen), comp turns it into the preset
    <PresetName>.compreset and, unless -NoApply, makes it the active preset.

    Login fields in playerConfig.lua (UserName, PasswordToken) are not copied.
    Scores, replays and the rest of the profile are never touched.

    -WithGameSettings also copies the global game settings that go with a
    playfield: resolution, fullscreen/windowed, frame limit, vsync, background
    brightness, global offset, visual delay and judge scale.
    -WithKeymaps also copies Etterna's key bindings (Keymaps.ini).

    Everything is written under comp\Save, which is never part of the comp
    repository, so the preset stays on this PC.

.EXAMPLE
    .\tools\import-etterna-layout.ps1 -EtternaProfile 00000003 -PresetName Seth -WithGameSettings
#>
[CmdletBinding()]
param(
    # Folder name under Etterna\Save\LocalProfiles, e.g. 00000003
    [Parameter(Mandatory)] [string]$EtternaProfile,
    [Parameter(Mandatory)] [string]$PresetName,
    [string]$Destination = "C:\Games\comp",
    [string]$EtternaPath = "C:\Games\Etterna",
    # Which Etterna theme's layout to take
    [ValidateSet("Rebirth", "Til Death")] [string]$Theme = "Rebirth",
    [switch]$WithGameSettings,
    [switch]$WithKeymaps,
    # Add the preset without switching to it
    [switch]$NoApply
)

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "lib\ini.ps1")
$utf8NoBom = New-Object System.Text.UTF8Encoding $false

$profileDir = Join-Path $EtternaPath "Save\LocalProfiles\$EtternaProfile"
$playerConfig = Join-Path $profileDir "$Theme`_settings\playerConfig.lua"
if (-not (Test-Path $playerConfig)) { throw "Not found: $playerConfig" }
if (-not (Test-Path (Join-Path $Destination "Program\comp.exe"))) {
    throw "comp is not installed in $Destination. Run tools\install-comp.ps1 first."
}
if (Get-Process -Name comp -ErrorAction SilentlyContinue) {
    throw "comp is running. Close it first, so it doesn't overwrite the settings on exit."
}

$name = ($PresetName.Trim() -replace '[\\/:*?"<>|]', '_')
if ($name -eq "") { throw "PresetName is empty." }

$importDir = Join-Path $Destination "Save\comp_settings\import"
New-Item -ItemType Directory -Force -Path $importDir | Out-Null

# 1. layout, without login fields
$config = [System.IO.File]::ReadAllText($playerConfig)
$config = $config -replace '(UserName\s*=\s*)"(?:[^"\\]|\\.)*"', '$1""'
$config = $config -replace '(PasswordToken\s*=\s*)"(?:[^"\\]|\\.)*"', '$1""'
[System.IO.File]::WriteAllText((Join-Path $importDir "$name.playerConfig.lua"), $config, $utf8NoBom)

# 2. 4K modifiers
$mods = ""
$xmlPath = Join-Path $profileDir "Etterna.xml"
if (Test-Path $xmlPath) {
    $xml = [xml](Get-Content -LiteralPath $xmlPath -Raw -Encoding UTF8)
    $node = $xml.SelectSingleNode("//DefaultModifiers/dance")
    if ($node) { $mods = $node.InnerText.Trim() }
}
[System.IO.File]::WriteAllText((Join-Path $importDir "$name.mods.txt"), $mods, $utf8NoBom)

$applyFile = Join-Path $importDir "$name.apply"
if ($NoApply) {
    Remove-Item -LiteralPath $applyFile -ErrorAction SilentlyContinue
} else {
    [System.IO.File]::WriteAllText($applyFile, "", $utf8NoBom)
}

Write-Host "Preset '$name' ready for import"
Write-Host "  layout: $playerConfig"
Write-Host "  mods:   $(if ($mods) { $mods } else { '(none)' })"

# 3. game settings
$etternaPrefs = Join-Path $EtternaPath "Save\Preferences.ini"
$compPrefs = Join-Path $Destination "Save\Preferences.ini"
if ($WithGameSettings) {
    $keys = "DisplayWidth", "DisplayHeight", "DisplayAspectRatio", "Windowed",
            "FullscreenIsBorderlessWindow", "RefreshRate", "FrameLimit",
            "FrameLimitGameplay", "Vsync", "BGBrightness", "GlobalOffsetSeconds",
            "VisualDelaySeconds", "TimingWindowScale"
    foreach ($key in $keys) {
        $value = Get-IniValue $etternaPrefs "Options" $key
        if ($null -ne $value) {
            Set-IniValue $compPrefs "Options" $key $value
            Write-Host "  setting: $key=$value"
        }
    }
}

# 4. key bindings
if ($WithKeymaps) {
    $src = Join-Path $EtternaPath "Save\Keymaps.ini"
    $dst = Join-Path $Destination "Save\Keymaps.ini"
    if (Test-Path $src) {
        if (Test-Path $dst) { Copy-Item -LiteralPath $dst "$dst.bak" -Force }
        Copy-Item -LiteralPath $src $dst -Force
        Write-Host "  keymaps: copied"
    }
}

Write-Host "Start comp and press Game Start; the preset is added then."
