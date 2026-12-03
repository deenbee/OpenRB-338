#!/usr/bin/env bash
# Builds dist/<target>/OpenRB-F38-<YYYY.MMDD.HHMM>-<amd64|arm64>.snap, the Snap package of
# OpenRB-F38 and orb (the version is the UTC build time, scripts/version.sh).
#
#   scripts/package-snap.sh x86_64-unknown-linux-gnu|aarch64-unknown-linux-gnu
#
# Uses the binaries already in dist/<target>/bin/ (release.yml downloads them from the package
# jobs; scripts/build.sh makes them locally). The snap is packed by `snapcraft pack
# --destructive-mode` on an Ubuntu 22.04 host of the target's architecture (base core22, the
# glibc the binaries are built for), so no LXD or Multipass is needed; SNAPCRAFT names the
# command to run (default `sudo snapcraft`). The icons come from `ui-art iconset`, which needs
# cargo on the host.
#
# The snap is strictly confined with the gnome extension (GTK, Wayland/X11 and the GL/Vulkan
# libraries come from the gnome-42-2204 content snap). Audio: cpal opens ALSA, which the snap
# routes to the PulseAudio/PipeWire server through the alsa-pulse plugin (audio-playback plug,
# auto-connected). The `orb` command is `openrb-f38.orb`.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
target=${1:?usage: scripts/package-snap.sh x86_64-unknown-linux-gnu|aarch64-unknown-linux-gnu}
dist=${DIST:-$root/dist}
case $target in
    x86_64-unknown-linux-gnu) arch=amd64 ;;
    aarch64-unknown-linux-gnu) arch=arm64 ;;
    *) echo "not a Linux target: $target" >&2; exit 2 ;;
esac
snapcraft=${SNAPCRAFT:-sudo snapcraft}

export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(date +%s)}
version=$("$root/scripts/version.sh")

bin=$dist/$target/bin
for f in OpenRB-F38 orb; do
    [ -f "$bin/$f" ] || { echo "missing $bin/$f (run scripts/build.sh $target)" >&2; exit 1; }
done

work=$dist/$target/snap-build
rm -rf "$work"
mkdir -p "$work/snap/gui" "$work/root/usr/bin" "$work/root/usr/share/applications" \
    "$work/root/usr/share/doc/OpenRB-F38" "$work/root/etc"
cp "$bin/OpenRB-F38" "$bin/orb" "$work/root/usr/bin/"
chmod 755 "$work/root/usr/bin/OpenRB-F38" "$work/root/usr/bin/orb"
cp "$root/LICENSE" "$work/root/usr/share/doc/OpenRB-F38/LICENSE"

# ALSA in the snap: everything goes to the sound server through the pulse plugin
cat > "$work/root/etc/asound.conf" <<'EOF'
pcm.!default { type pulse fallback "sysdefault" }
ctl.!default { type pulse fallback "sysdefault" }
EOF

# the desktop entry and the icon (snapcraft copies snap/gui/ to meta/gui/)
sed -e 's|@EXEC@|openrb-f38|' -e 's|@ICON@|${SNAP}/meta/gui/openrb-f38.png|' \
    "$root/scripts/OpenRB-F38.desktop.in" > "$work/snap/gui/openrb-f38.desktop"
icons=$(mktemp -d)
trap 'rm -rf "$icons"' EXIT
cargo run --manifest-path "$root/Cargo.toml" --release --locked -q -p orb-ui-art --bin ui-art \
    -- iconset "$icons" >/dev/null
cp "$icons/icon_256x256.png" "$work/snap/gui/openrb-f38.png"

cat > "$work/snap/snapcraft.yaml" <<EOF
name: openrb-f38
base: core22
version: '$version'
summary: Bass line and drum machine (ReBirth RB-338 engine)
description: |
  OpenRB-F38 is a reimplementation in Rust of the audio engine of Propellerhead ReBirth RB-338
  2.01: two TB-303 bass lines, a TR-808 and a TR-909, with a panel to play and edit songs.
  The orb command renders .rbs songs to WAV, FLAC or Ogg (openrb-f38.orb).
grade: stable
confinement: strict
license: MIT
architectures:
  - build-on: [$arch]
    build-for: [$arch]

layout:
  /usr/lib/\$CRAFT_ARCH_TRIPLET/alsa-lib:
    bind: \$SNAP/usr/lib/\$CRAFT_ARCH_TRIPLET/alsa-lib
  /usr/share/alsa:
    bind: \$SNAP/usr/share/alsa

apps:
  openrb-f38:
    command: usr/bin/OpenRB-F38
    desktop: meta/gui/openrb-f38.desktop
    extensions: [gnome]
    environment:
      ALSA_CONFIG_PATH: \$SNAP/etc/asound.conf
    plugs: [home, removable-media, audio-playback, opengl, wayland, x11, desktop]
  orb:
    command: usr/bin/orb
    plugs: [home, removable-media]

parts:
  openrb-f38:
    plugin: dump
    source: root/
    stage-packages:
      - libasound2
      - libasound2-plugins
      - libxkbcommon-x11-0
      # the binary is built with cpal's native PipeWire and PulseAudio hosts
      - libpipewire-0.3-0
      - libpulse0
EOF

# the license field must be an SPDX id: take it from the workspace's Cargo.toml
lic=$(sed -n 's/^license *= *"\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)
if [ -n "$lic" ]; then
    sed -i "s|^license: .*|license: $lic|" "$work/snap/snapcraft.yaml"
else
    sed -i '/^license: /d' "$work/snap/snapcraft.yaml"
fi

out=$dist/$target/OpenRB-F38-$version-$arch.snap
rm -f "$out"
(cd "$work" && $snapcraft pack --destructive-mode --output "$out")
rm -rf "$work"
ls -l "$out"
