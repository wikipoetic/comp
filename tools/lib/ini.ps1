# Shared helpers for comp's install scripts.

# Sets key=value in [section] of an INI file, keeping everything else as it is.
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

# Reads key from [section] of an INI file, or $null.
function Get-IniValue([string]$path, [string]$section, [string]$key) {
    if (-not (Test-Path $path)) { return $null }
    $inSection = $false
    foreach ($line in Get-Content -LiteralPath $path -Encoding UTF8) {
        $t = $line.Trim()
        if ($t.StartsWith("[")) { $inSection = ($t -eq "[$section]"); continue }
        if ($inSection -and $t -match "^$([regex]::Escape($key))\s*=(.*)$") { return $Matches[1] }
    }
    return $null
}
