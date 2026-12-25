# Installs the latest sharp-search release for Windows x64.
#   irm https://raw.githubusercontent.com/akshatchoksi8/sharp-search-rs/main/scripts/install.ps1 | iex
# Options: -Version 0.1.0  -Dir C:\Tools\sharp-search
param(
    [string]$Version = "latest",
    [string]$Dir = "$env:LOCALAPPDATA\sharp-search\bin"
)
$ErrorActionPreference = "Stop"
$repo = if ($env:SHARP_SEARCH_REPO) { $env:SHARP_SEARCH_REPO } else { "akshatchoksi8/sharp-search-rs" }
$asset = "sharp-search-x86_64-pc-windows-msvc.exe"
if ($Version -eq "latest") {
    $url = "https://github.com/$repo/releases/latest/download/$asset"
} else {
    $v = $Version.TrimStart("v")
    $url = "https://github.com/$repo/releases/download/v$v/$asset"
}
New-Item -ItemType Directory -Force -Path $Dir | Out-Null
$target = Join-Path $Dir "sharp-search.exe"
Write-Host "Downloading $url"
Invoke-WebRequest -Uri $url -OutFile $target -UseBasicParsing
Write-Host "Installed $target"
Write-Host "Version: $(& $target --version)"
if (($env:PATH -split ';') -notcontains $Dir) {
    Write-Host ""
    Write-Host "Add this folder to your PATH to run 'sharp-search' from any terminal:"
    Write-Host "  $Dir"
}
Write-Host ""
Write-Host "Register with Claude Code:  claude mcp add -s user sharp-search -- '$target'"
