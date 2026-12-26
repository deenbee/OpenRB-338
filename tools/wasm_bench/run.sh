#!/usr/bin/env bash
# The benchmark of the WebAssembly runtime (task-247): run.sh [LABEL]. Builds with the dist
# profile, takes the sizes, runs the hardened runtime on macOS, then five rounds (native,
# wasmtime and orb's rack in turns, none dropped) and the slow loops. Everything goes to files
# in results/ as it is measured; report.sh makes the summary of what is there. In CI the
# workflow runs report.sh itself, after a failure or a cancel too. Needs the
# wasm32-unknown-unknown target. About 4 minutes of measuring after the build.
# For bash 3.2 and BSD tools too (macOS).
set -u -o pipefail
cd "$(dirname "$0")" || exit 1

case "$(uname -s)" in
  Linux)
    cpu=$(lscpu | awk -F': *' '/^Model name/ { print $2; exit }')
    # some ARM machines have no name there, or "-"
    case "$cpu" in
      '' | -) cpu=$(awk -F': *' '/^model name/ { print $2; exit }' /proc/cpuinfo) ;;
    esac
    [ -n "$cpu" ] || cpu=$(awk -F': *' '
      /^CPU implementer/ { implementer = $2 }
      /^CPU part/ { print "implementer " implementer ", part " $2; exit }' /proc/cpuinfo)
    cores=$(nproc)
    load() { cut -d' ' -f1-3 /proc/loadavg; } ;;
  Darwin)
    cpu=$(sysctl -n machdep.cpu.brand_string)
    cores=$(sysctl -n hw.ncpu)
    load() { sysctl -n vm.loadavg | tr -d '{}'; } ;;
  *)
    cim() {
      powershell -NoProfile -Command "(Get-CimInstance Win32_Processor).$1" | tr -d '\r'
    }
    cpu=$(cim Name)
    cores=$(nproc)
    # Windows leaves the figure empty at times
    load() { local l; l=$(cim LoadPercentage); echo "${l:-?}%"; } ;;
esac
read -r cpu <<<"$cpu" # without the padding some names have

label=${1:-$(rustc -vV | awk '/^host:/ { print $2 }')}
T=${CARGO_TARGET_DIR:-target}
out=results
rm -rf "$out" && mkdir "$out" || exit 1
status=0
[ -n "${GITHUB_ACTIONS:-}" ] || trap ./report.sh EXIT

{
  echo "## wasm_bench: $label"
  echo ""
  echo "- CPU: $cpu ($cores logical)"
  echo "- OS: image ${ImageOS:-none} ${ImageVersion:-}; $(uname -sr)"
  echo "- Load at the start, before the build: $(load)"
  echo "- $(rustc -V), commit $(git rev-parse --short HEAD)"
} >"$out/header.md"

build() { cargo build --locked --profile dist "$@" >>"$out/build.log" 2>&1; }
flags="-C link-arg=--initial-memory=4194304 -C link-arg=--max-memory=4194304"
flags="$flags -C link-arg=-zstack-size=65536"
if ! { RUSTFLAGS="$flags" build -p guest --target wasm32-unknown-unknown &&
  build -p native && build -p host && build -p rack && build -p slow; }; then
  {
    echo ""
    echo "**The build failed.** The end of its log:"
    echo '```'
    tail -n 40 "$out/build.log"
    echo '```'
  } >"$out/failures.md"
  exit 1
fi
guest=$T/wasm32-unknown-unknown/dist/guest.wasm
x=""
[ -f "$T/dist/host.exe" ] && x=.exe
bin=$T/dist

size() { wc -c <"$1" | tr -d ' '; }
packed() { gzip -9 -c "$1" | wc -c | tr -d ' '; }
n=$(size "$bin/native$x")
h=$(size "$bin/host$x")
ng=$(packed "$bin/native$x")
hg=$(packed "$bin/host$x")
{
  echo ""
  echo "### Size, bytes"
  echo ""
  echo "| | stripped | $(gzip --version 2>&1 | head -n 1) -9 |"
  echo "|---|---|---|"
  echo "| native | $n | $ng |"
  echo "| wasmtime host | $h | $hg |"
  echo "| added | $((h - n)) | $((hg - ng)) |"
} >"$out/sizes.md"

# The hardened runtime, signed ad hoc: without the entitlement a failure is expected.
if [ "$(uname -s)" = Darwin ]; then
  {
    echo ""
    echo "### macOS hardened runtime (the same host binary, --check)"
    echo ""
    echo "| entitlement | codesign flags | exit status | output |"
    echo "|---|---|---|---|"
  } >"$out/mac.md"
  cat >"$T/entitlements.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>com.apple.security.cs.allow-unsigned-executable-memory</key><true/>
</dict></plist>
EOF
  for mode in without with; do
    copy=$T/host-$mode
    cp "$bin/host" "$copy"
    if [ "$mode" = with ]; then
      codesign --force -s - --options runtime --entitlements "$T/entitlements.plist" "$copy"
    else
      codesign --force -s - --options runtime "$copy"
    fi || status=1
    signed=$(codesign -d -vv "$copy" 2>&1 | grep -o 'flags=[^ ]*')
    "$copy" "$guest" --check >"$out/mac-$mode.txt" 2>&1
    code=$?
    # the first error, else the checks that ran
    text=$(grep -m 3 -i -E 'error|panic|caused|denied' "$out/mac-$mode.txt" ||
      grep -E '^(H|C)\|' "$out/mac-$mode.txt")
    text=$(printf '%s' "$text" | tr '|\n' '/ ' | cut -c 1-400)
    echo "| $mode | $signed | $code | $text |" >>"$out/mac.md"
    [ "$mode" = with ] && [ "$code" != 0 ] && status=1
  done
fi

# A program into its log; a failure is noted for the summary and fails the run at the end.
go() {
  local log=$1
  shift
  if ! "$@" >"$out/$log" 2>&1; then
    status=1
    {
      echo ""
      echo "**FAILED: $log**"
      echo '```'
      tail -n 15 "$out/$log"
      echo '```'
    } >>"$out/failures.md"
  fi
}
for r in 1 2 3 4 5; do
  load >>"$out/loads.txt"
  go "native-$r.txt" "$bin/native$x"
  go "host-$r.txt" "$bin/host$x" "$guest"
  go "rack-$r.txt" "$bin/rack$x"
done
go slow.txt "$bin/slow$x"

exit "$status"
