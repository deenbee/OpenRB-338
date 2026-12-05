#!/usr/bin/env bash
# Checks the packages of a release and writes SHA256SUMS.txt over them (task-113):
#
#   scripts/release-assets.sh DIR v2026.1028.1930 [MISSING]
#
# DIR holds the downloaded artifacts of release.yml, flat. First the app of each Windows .zip
# is copied out of it, beside it, as OpenRB-F38-<version>-<x64|arm64>.exe (the bare program,
# for those who want no installer and no archive). Then it checks DIR against the 16 files a
# release has. A missing one is a warning, not a failure: the release ships with the packages
# that were built (a platform whose runner GitHub could not provide must not hold back the
# others), and the names of the missing ones go to the file MISSING (one per line, empty when
# none) for the release notes. It fails when none of the 16 is there, or on any other file:
#   OpenRB-F38-<version>-<target>.tar.gz   x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu,
#                                          x86_64-apple-darwin, aarch64-apple-darwin
#   OpenRB-F38-<version>-<target>.zip      x86_64-pc-windows-msvc, aarch64-pc-windows-msvc
#   OpenRB-F38-<version>-<target>.dmg     x86_64-apple-darwin, aarch64-apple-darwin
#   OpenRB-F38-<version>-<x64|arm64>-setup.exe
#   OpenRB-F38-<version>-<x64|arm64>.exe       from the .zip above
#   OpenRB-F38-<version>-<x86_64|aarch64>.AppImage
#   OpenRB-F38-<version>-<amd64|arm64>.snap
# SHA256SUMS.txt lists the ones there by name, sorted, in the format of `sha256sum -c`.
set -euo pipefail

dir=${1:?usage: scripts/release-assets.sh DIR TAG [MISSING]}
tag=${2:?usage: scripts/release-assets.sh DIR TAG [MISSING]}
missing_out=${3:-/dev/null}
[[ $tag =~ ^v[0-9]{4}\.[0-9]{4}\.[0-9]{4}$ ]] || {
    echo "not a release tag: $tag" >&2
    exit 1
}
version=${tag#v}
p=OpenRB-F38-$version

expected=(
    "$p-x86_64-unknown-linux-gnu.tar.gz"
    "$p-aarch64-unknown-linux-gnu.tar.gz"
    "$p-x86_64-apple-darwin.tar.gz"
    "$p-aarch64-apple-darwin.tar.gz"
    "$p-x86_64-pc-windows-msvc.zip"
    "$p-aarch64-pc-windows-msvc.zip"
    "$p-x86_64-apple-darwin.dmg"
    "$p-aarch64-apple-darwin.dmg"
    "$p-x64-setup.exe"
    "$p-arm64-setup.exe"
    "$p-x64.exe"
    "$p-arm64.exe"
    "$p-x86_64.AppImage"
    "$p-aarch64.AppImage"
    "$p-amd64.snap"
    "$p-arm64.snap"
)

# the bare app out of each Windows zip (<name>/OpenRB-F38.exe inside it, scripts/package.sh)
for pair in x86_64-pc-windows-msvc:x64 aarch64-pc-windows-msvc:arm64; do
    target=${pair%%:*}
    zip=$dir/$p-$target.zip
    [ -f "$zip" ] || continue
    unzip -p "$zip" "$p-$target/OpenRB-F38.exe" >"$dir/$p-${pair##*:}.exe" || {
        echo "no OpenRB-F38.exe in $zip" >&2
        rm -f "$dir/$p-${pair##*:}.exe"
    }
done

fail=0
present=()
missing=()
for f in "${expected[@]}"; do
    if [ -f "$dir/$f" ]; then
        present+=("$f")
    else
        missing+=("$f")
        # a warning on the run's page, as GitHub Actions shows it
        echo "::warning::missing from the release: $f" >&2
    fi
done
if [ ${#missing[@]} -gt 0 ]; then printf '%s\n' "${missing[@]}"; fi >"$missing_out"
[ ${#present[@]} -gt 0 ] || {
    echo "no package of $tag in $dir" >&2
    fail=1
}
# anything else in DIR (an old SHA256SUMS.txt aside) is a package of another version
for f in "$dir"/*; do
    [ -e "$f" ] || continue # an empty DIR
    name=${f##*/}
    [ "$name" = SHA256SUMS.txt ] && continue
    found=0
    for e in "${expected[@]}"; do [ "$name" = "$e" ] && found=1; done
    [ $found = 1 ] || {
        echo "unexpected: $name" >&2
        fail=1
    }
done
[ $fail = 0 ] || exit 1

if command -v sha256sum >/dev/null; then
    sum() { sha256sum "$@"; }
else
    sum() { shasum -a 256 "$@"; }
fi
cd "$dir"
sorted=$(printf '%s\n' "${present[@]}" | LC_ALL=C sort)
: >SHA256SUMS.txt
while read -r f; do sum "$f" >>SHA256SUMS.txt; done <<<"$sorted"
echo "wrote $dir/SHA256SUMS.txt: $(wc -l <SHA256SUMS.txt | tr -d ' ') files, ${#missing[@]} missing"
