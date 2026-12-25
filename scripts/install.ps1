# Installs the latest sharpsight release for Windows x64.
#   irm https://raw.githubusercontent.com/Akshat190/sharpsight/main/scripts/install.ps1 | iex
# Options: -Version 0.1.0  -Dir C:\Tools\sharpsight
param(
    [string]$Version = "latest",
    [string]$Dir = "$env:LOCALAPPDATA\sharpsight\bin"
)
$ErrorActionPreference = "Stop"
$repo = if ($env:SHARPSIGHT_REPO) { $env:SHARPSIGHT_REPO } else { "Akshat190/sharpsight" }
$asset = "sharpsight-x86_64-pc-windows-msvc.exe"
if ($Version -eq "latest") {
    $url = "https://github.com/$repo/releases/latest/download/$asset"
} else {
    $v = $Version.TrimStart("v")
    $url = "https://github.com/$repo/releases/download/v$v/$asset"
}
New-Item -ItemType Directory -Force -Path $Dir | Out-Null
$target = Join-Path $Dir "sharpsight.exe"
Write-Host "Downloading $url"
Invoke-WebRequest -Uri $url -OutFile $target -UseBasicParsing
Write-Host "Installed $target"
Write-Host "Version: $(& $target --version)"
if (($env:PATH -split ';') -notcontains $Dir) {
    Write-Host ""
    Write-Host "Add this folder to your PATH to run 'sharpsight' from any terminal:"
    Write-Host "  $Dir"
}
Write-Host ""
Write-Host "Register with Claude Code:  claude mcp add -s user sharpsight -- '$target'"
