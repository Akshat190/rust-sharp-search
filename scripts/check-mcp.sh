#!/usr/bin/env bash
# End-to-end stdio + HTTP smoke test for a built sharp-search binary (needs curl).
set -u
EXE=${1:-./target/release/sharp-search}
PASS=0; FAIL=0

check() {
  local name=$1 out=$2; shift 2
  local ok=0 p
  for p in "$@"; do
    if grep -qF -- "$p" <<<"$out"; then ok=1; break; fi
  done
  if [ "$ok" = 1 ]; then
    PASS=$((PASS + 1)); echo "  ok    $name"
  else
    FAIL=$((FAIL + 1)); echo "  FAIL  $name"
    cut -c1-300 <<<"$out" | tail -3 | sed 's/^/        /'
  fi
}

call() { printf '{"jsonrpc":"2.0","id":%s,"method":"tools/call","params":{"name":"%s","arguments":%s}}' "$1" "$2" "$3"; }
INIT='{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}'
SEARCHED=('<untrusted-web-content>' 'No results found')

echo "stdio"
out=$( {
  printf '%s\n' "$INIT"
  printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/initialized"}'
  call 1 search '{"query":"wikipedia","limit":3}'; printf '\n'
  call 2 fetch '{"url":"https://example.com/"}'; printf '\n'
  call 3 fetch '{"url":"http://192.168.1.1/"}'; printf '\n'
  call 4 search '{"query":"!!w wikipedia"}'; printf '\n'
} | "$EXE" 2>/dev/null )
check "initialize" "$(grep '"id":0' <<<"$out")" '"name":"sharp-search"'
check "stdout has only JSON-RPC" "lines=$(grep -cvE '^\{"(jsonrpc|id)":' <<<"$out")" "lines=0"
check "search" "$(grep '"id":1' <<<"$out")" "${SEARCHED[@]}"
check "fetch" "$(grep '"id":2' <<<"$out")" '# Example Domain'
check "fetch rejects private IPs" "$(grep '"id":3' <<<"$out")" 'is not a public address'
check "search rejects !! shortcuts" "$(grep '"id":4' <<<"$out")" 'shortcuts are not supported'

echo "http"
"$EXE" --http >/dev/null 2>&1 &
SERVER_PID=$!
cleanup() { kill "$SERVER_PID" 2>/dev/null || true; }
trap cleanup EXIT
post() { curl -s -X POST -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' "$@" "http://127.0.0.1:8080/mcp"; }
for _ in $(seq 50); do
  if post -d "$INIT" >/dev/null 2>&1; then break; fi
  sleep 0.2
done
check "http initialize" "$(post -d "$INIT")" '"protocolVersion":"2025-11-25"'
check "notification returns 202" "status=$(post -o /dev/null -w '%{http_code}' -d '{"jsonrpc":"2.0","method":"notifications/initialized"}')" "status=202"
check "http search" "$(post -d "$(call 1 search '{"query":"wikipedia","limit":3}')")" "${SEARCHED[@]}"
check "http fetch" "$(post -d "$(call 2 fetch '{"url":"https://example.com/"}')")" '# Example Domain'
check "GET returns 405" "status=$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:8080/mcp")" "status=405"
check "cross-origin returns 403" "status=$(post -o /dev/null -w '%{http_code}' -H 'origin: https://site.example' -d "$INIT")" "status=403"
cleanup
echo "$PASS passed, $FAIL failed"
[ "$FAIL" = 0 ]