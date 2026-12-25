# End-to-end stdio smoke test for a built sharp-search binary on Windows.
# Usage: ./scripts/check-mcp.ps1 [-Exe .\target\release\sharp-search.exe]
param([string]$Exe = "target\release\sharp-search.exe")
$ErrorActionPreference = "Continue"
$pass = 0; $fail = 0
function Check($name, $out, [string[]]$patterns) {
    $hit = $false
    foreach ($p in $patterns) { if ($out -and $out.Contains($p)) { $hit = $true; break } }
    if ($hit) { $script:pass++; Write-Host "  ok    $name" } else { $script:fail++; Write-Host "  FAIL  $name"; Write-Host ("        " + ($out -split "\n" | Select-Object -Last 3)) }
}
$init = '{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}'
$lines = @(
    $init,
    '{"jsonrpc":"2.0","method":"notifications/initialized"}',
    '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"query":"wikipedia","limit":3}}}',
    '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"fetch","arguments":{"url":"https://example.com/"}}}',
    '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"fetch","arguments":{"url":"http://192.168.1.1/"}}}',
    '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"search","arguments":{"query":"!!w wikipedia"}}}'
)
Write-Host "stdio"
$out = ($lines -join "`n") | & $Exe 2>$null
$raw = $out -join "`n"
Check "initialize" $raw '"name":"sharp-search"'
$nonjson = ($out | Where-Object { $_ -notmatch '^\{"(jsonrpc|id)":' }).Count
Check "stdout has only JSON-RPC" "lines=$nonjson" "lines=0"
Check "search" $raw '<untrusted-web-content>', 'No results found'
Check "fetch" $raw '# Example Domain'
Check "fetch rejects private IPs" $raw 'is not a public address'
Check "search rejects !! shortcuts" $raw 'shortcuts are not supported'
Write-Host "$pass passed, $fail failed"
if ($fail -ne 0) { exit 1 }
