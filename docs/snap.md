# The snap: out of the GitHub release

The Linux snaps (`OpenRB-F38-<version>-<amd64|arm64>.snap`) are no longer built by
`.github/workflows/release.yml` and no longer part of a GitHub release. The user decided it on
2026-12-05: the snap is not needed, and the release ships the other 14 packages. This note keeps
what is needed to bring it back.

## Why

- The `snap` job failed in every release run that reached it: `v2026.1204.0106` (run
  47244636789) and `v2026.1205.2333` (run 47583061873), on both runners (`ubuntu-22.04` for
  amd64, `ubuntu-22.04-arm` for arm64), in the step "Build the snap" (`scripts/package-snap.sh`).
  The cause is not known: the public check-run annotations only say "Process completed with exit
  code 1", and the job's log needs a signed-in GitHub account. `snapcraft` does not run on the
  Windows machine the work was done on, so it was not reproduced locally.
- Until 2026-12-05 a failed job held back the whole release (every later job needed all of
  them). Since commit 9e75651 a failed job only leaves its own files out, so a broken snap no
  longer blocks the release; it still turned the run red and added a "Not in this release"
  section.

## What is still there

- `scripts/package-snap.sh` (and its snapcraft.yaml generation) is unchanged and can still be
  run by hand on Linux: `scripts/package-snap.sh <x86_64|aarch64>-unknown-linux-gnu` after
  `scripts/package.sh` for that target (or `SKIP_BUILD=1` with `dist/<target>/bin/` filled).
- `docs/building.md` still describes the ALSA-only Linux builds "like the snap": the `.tar.gz`
  and the AppImage are built the same way.

## How to bring it back

1. Find the failure first: open the `snap (amd64)` job of run 47583061873 signed in, read the
   end of "Build the snap", fix `scripts/package-snap.sh` (or the job's setup), and check it with
   a `workflow_dispatch` run of `release.yml` on a branch (builds every artifact, no release).
2. Put the job back into `release.yml`, before `release:` (it was removed in the commit after
   9e75651; `git show 9e75651:.github/workflows/release.yml` has it):

   ```yaml
     snap:
       # The Linux snaps, one per architecture, from the Linux `bin-` artifacts of the package
       # jobs: `snapcraft pack --destructive-mode` on the Ubuntu 22.04 runner (base core22, so no
       # LXD). The snaps are uploaded to the release only, not to the Snap Store.
       name: snap (${{ matrix.arch }})
       needs: [prepare, package]
       if: ${{ !cancelled() && needs.prepare.result == 'success' }}
       runs-on: ${{ matrix.os }}
       strategy:
         fail-fast: false
         matrix:
           include:
             - { target: x86_64-unknown-linux-gnu, arch: amd64, os: ubuntu-22.04 }
             - { target: aarch64-unknown-linux-gnu, arch: arm64, os: ubuntu-22.04-arm }
       env:
         SOURCE_DATE_EPOCH: ${{ needs.prepare.outputs.source_date_epoch }}
       steps:
         - name: Refuse an empty build time
           run: '[ -n "$SOURCE_DATE_EPOCH" ] || { echo "empty SOURCE_DATE_EPOCH from prepare" >&2; exit 1; }'
         - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
           with:
             ref: ${{ env.BUILD_REF }}
         - name: Install the ALSA headers (ui-art links the workspace's cpal) and snapcraft
           run: |
             sudo apt-get update
             sudo apt-get install -y --no-install-recommends libasound2-dev
             sudo snap install snapcraft --classic
         - uses: actions/download-artifact@37930b1c2abaa49bbe596cd826c3c89aef350131 # v7.0.0
           with:
             name: bin-${{ matrix.target }}
             path: dist/${{ matrix.target }}/bin
         - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3
           with:
             key: snap-${{ matrix.arch }}
         - name: Build the snap
           run: |
             chmod +x "dist/${{ matrix.target }}/bin/"*
             SNAPCRAFT="sudo -E snapcraft" scripts/package-snap.sh "${{ matrix.target }}"
             sudo chown -R "$(id -u):$(id -g)" "dist/${{ matrix.target }}"
         - uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
           with:
             name: snap-${{ matrix.arch }}
             path: dist/${{ matrix.target }}/OpenRB-F38-*.snap
             if-no-files-found: error
   ```

3. In the `release` job add `snap` to `needs` and `snap-*` to the download `pattern`.
4. In `scripts/release-assets.sh` add `"$p-amd64.snap"` and `"$p-arm64.snap"` to `expected`
   (16 files again), and in `docs/building.md` ("Cutting a release") count them again.
