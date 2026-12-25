#!/usr/bin/env bash
# Taps the first on-screen element whose text contains $2 (uiautomator dump).
#   scripts/adb-tap.sh <serial> "<text>"   ·   scripts/adb-tap.sh <serial> --dump
set -euo pipefail
s="$1"; want="$2"
adb -s "$s" shell uiautomator dump /sdcard/ui.xml >/dev/null
xml="$(adb -s "$s" exec-out cat /sdcard/ui.xml)"
if [ "$want" = "--dump" ]; then
  echo "$xml" | grep -o 'text="[^"]*"' | grep -v 'text=""'
  exit 0
fi
b="$(echo "$xml" | python3 -c '
import re,sys
x=sys.stdin.read(); w=sys.argv[1]
for m in re.finditer(r"<node [^>]*>", x):
    n=m.group(0)
    t=re.search(r"text=\"([^\"]*)\"", n)
    if t and w in t.group(1):
        print(re.search(r"bounds=\"([^\"]*)\"", n).group(1)); break
' "$want")"
[ -n "$b" ] || { echo "não achei: $want" >&2; exit 1; }
read -r x1 y1 x2 y2 < <(echo "$b" | tr -d '[]' | tr ',' ' ')
adb -s "$s" shell input tap $(( (x1+x2)/2 )) $(( (y1+y2)/2 ))
