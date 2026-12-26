#!/usr/bin/env bash
# The summary of what run.sh has put in results/ so far: results/summary.md, printed and added
# to the job's summary page. Works on a run that failed or was cancelled part way.
# For bash 3.2 and BWK awk too (macOS).
set -u -o pipefail
cd "$(dirname "$0")" || exit 1
out=results
S=$out/summary.md
if [ ! -f "$out/header.md" ]; then
  echo "wasm_bench: run.sh left no results"
  exit 0
fi

# the logs that are there; /dev/null keeps awk off stdin when there is none
logs=/dev/null
for f in "$out"/native-?.txt "$out"/host-?.txt "$out"/rack-?.txt "$out/slow.txt"; do
  [ -f "$f" ] && logs="$logs $f"
done

part() { [ ! -f "$out/$1" ] || cat "$out/$1"; }
{
  cat "$out/header.md"
  if [ -f "$out/loads.txt" ]; then
    awk '{ all = all (NR > 1 ? "; " : "") $0 }
      END { print "- Load before each round: " all }' "$out/loads.txt"
  fi
  part failures.md
  # shellcheck disable=SC2086 # the names have no spaces
  awk -F'|' '
    # sorts the numbers of the space-separated list s into a[1..n]
    function sorted(s, a,    n, i, j, v) {
      n = split(s, a, " ")
      for (i = 2; i <= n; i++) {
        v = a[i]
        for (j = i - 1; j >= 1 && a[j] + 0 > v + 0; j--) a[j + 1] = a[j]
        a[j + 1] = v
      }
      return n
    }
    function mid(s,    a, n) { n = sorted(s, a); return a[int(n / 2) + 1] + 0 }
    function span(s,    a, n) {
      n = sorted(s, a)
      if (n == 0) return "not measured"
      return a[int(n / 2) + 1] " [" a[1] "-" a[n] "]"
    }
    function row(k) { if (!(k in seen)) { seen[k] = 1; order[++rows] = k } }
    $1 == "R" { row($2); med[$2] = med[$2] " " $3; p99[$2] = p99[$2] " " $4
                allocs[$2] += $5; group[$2] = $7 }
    $1 == "T" { t[$2] = t[$2] " " $3 }
    $1 == "F" { guest = $3 }
    $1 == "H" { p = FILENAME; sub(/.*\//, "", p); sub(/-.*/, "", p); k = p "," $2
                if (index(hash[k], $3) == 0) hash[k] = hash[k] " " $3 }
    $1 == "C" { if (!($2 in check)) check[$2] = $4; if ($3 != "true") bad[$2]++ }
    $1 == "B" { bulk[$2] = $3 " | " $4 " [" $5 "-" $6 "]" }
    $1 == "S" { short[$2] = $3 "; nothing written: " $4 }
    $1 == "L" { slow[++slows] = "| " $2 " | " $3 " [" $4 "-" $5 "] |" }
    END {
      print "\n### Per block of 64 frames, us (the rack rows: per call of 1024)\n"
      print "Median of the rounds run [range]. Group: blocks timed together."
      print "\n| Program | median | p99 | rounds | allocs | group |"
      print "|---|---|---|---|---|---|"
      for (i = 1; i <= rows; i++) {
        k = order[i]
        v = med[k]; sub(/^ /, "", v); gsub(/ /, ", ", v)
        printf "| %s | %s | %s |", k, span(med[k]), span(p99[k])
        printf " %s | %d | %d |\n", v, allocs[k], group[k]
      }
      if (("rack empty" in seen) && ("rack ORB-EQ1" in seen)) {
        eq = (mid(med["rack ORB-EQ1"]) - mid(med["rack empty"])) / 16
        printf "\nORB-EQ1 in the rack, per 64 frames: %.2f us", eq
        print " (difference of the medians / 16)"
      }
      print "\n### wasmtime\n"
      print "- guest.wasm: " guest
      print "- Compile, ms: " span(t["compile"])
      print "- New instance and init, ms: " span(t["instance"])
      print "\n| Hash | native | wasmtime |\n|---|---|---|"
      print "| eq |" hash["native,eq"] " |" hash["host,eq"] " |"
      print "| delay |" hash["native,delay"] " |" hash["host,delay"] " |"
      print "\n| Check | first round | failed rounds |\n|---|---|---|"
      for (c in check) print "| " c " | " check[c] " | " bad[c] + 0 " |"
      print "\n### Slow loops: us until the trap with 650,000 units\n"
      print "| Loop of | median of 3 runs [range of 303 calls] |\n|---|---|"
      for (i = 1; i <= slows; i++) print slow[i]
      print "\n| 16 MiB | fuel | us, warm | us until the trap with 650,000 |"
      print "|---|---|---|---|"
      for (b in bulk) print "| " b " | " bulk[b] " | " short[b] " |"
    }
  ' $logs
  part sizes.md
  part mac.md
} >"$S"

cat "$S"
[ -z "${GITHUB_STEP_SUMMARY:-}" ] || cat "$S" >>"$GITHUB_STEP_SUMMARY"
