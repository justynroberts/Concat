#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Justyn Roberts
#
# Cuts a signed, notarised macOS release of this fork, locally.
#
#   fork/release-macos.sh [--dry-run | --local] <release-number>
#
# --local is for trying a build before it is a candidate: built, bundled,
# signed and smoke-tested as a release is, then installed over
# /Applications/FinCut.app. No notarisation, no image, nothing published;
# the tree need not be clean.
#
# The fork ships under its own name and icon (TRADEMARK.md): the bundle is
# FinCut.app, a fork of Concat, with the engine's version and a release
# number of its own. Built for this machine's architecture. --dry-run stops
# after the image is verified: nothing is tagged or published.
set -euo pipefail

NAME=FinCut
BUNDLE_ID=com.fintonlabs.fincut
REPO=justynroberts/FinCut
# The fork's development history, and where releases before 0.2.13.6 live:
# builds from then look for updates here, so each release goes here too.
OLD_REPO=justynroberts/Concat
PROFILE=notarytool
export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-12.0}

dry=0
local_only=0
if [ "${1:-}" = "--dry-run" ]; then dry=1; shift; fi
if [ "${1:-}" = "--local" ]; then local_only=1; shift; fi
[ $# -eq 1 ] || { echo "usage: $0 [--dry-run] <release-number>" >&2; exit 2; }
release=$1

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
say() { printf '\n== %s\n' "$*"; }
die() { echo "release: $*" >&2; exit 1; }

engine=$(sed -n 's/^version = "\(.*\)"/\1/p' src/Cargo.toml | head -1)
version="$engine.$release"
tag="fincut-$version"
arch=$(uname -m)
out="$root/dist"
app="$out/$NAME.app"
dmg="$out/$NAME-$version-macos-$arch.dmg"

# ── Refuse first ─────────────────────────────────────────────────────────
say "preflight: $NAME $version ($tag)"
if [ "$local_only" = 0 ]; then
  [ -z "$(git status --porcelain --untracked-files=no)" ] || die "the tree has uncommitted changes"
  git fetch --quiet --tags fork
  if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then die "tag $tag exists"; fi
fi
identity=$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: [^"]*\)".*/\1/p' | head -1)
[ -n "$identity" ] || die "no Developer ID Application identity in the keychain"
if [ "$local_only" = 0 ]; then
  xcrun notarytool history --keychain-profile "$PROFILE" >/dev/null 2>&1 \
    || die "the notarytool keychain profile '$PROFILE' does not answer"
fi
for tool in dylibbundler rsvg-convert iconutil swiftc; do
  command -v "$tool" >/dev/null || die "$tool is not installed"
done
echo "signing as: ${identity%% (*}"

# ── Build ────────────────────────────────────────────────────────────────
say "build"
ffmpeg="$root/src/vendor/ffmpeg/macos"
[ -f "$ffmpeg/lib/libavcodec.dylib" ] || src/scripts/ffmpeg-macos.sh
export FFMPEG_DIR="$ffmpeg" PKG_CONFIG_PATH="$ffmpeg/lib/pkgconfig"
# The release number is built in: it is how the app knows which release it
# is, and so whether a newer one is out (concat-host's updates.rs).
(cd src && FINCUT_RELEASE="$release" cargo build --profile app -p concat)

# ── Bundle ───────────────────────────────────────────────────────────────
say "bundle"
rm -rf "$out"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/Frameworks"
cp src/target/app/concat "$app/Contents/MacOS/concat"
# The screen recorder: a helper beside the app's own program, where the
# app looks for it (concat-host's capture.rs).
fork/recorder/build.sh "$app/Contents/MacOS/fincut-recorder" >/dev/null

iconset="$out/$NAME.iconset"; mkdir "$iconset"
for size in 16 32 128 256 512; do
  rsvg-convert -w "$size" -h "$size" fork/icon.svg -o "$iconset/icon_${size}x${size}.png"
  rsvg-convert -w $((size * 2)) -h $((size * 2)) fork/icon.svg -o "$iconset/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/$NAME.icns"
rm -rf "$iconset"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$NAME</string>
  <key>CFBundleDisplayName</key><string>$NAME</string>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleExecutable</key><string>concat</string>
  <key>CFBundleIconFile</key><string>$NAME</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.video</string>
  <key>NSHumanReadableCopyright</key><string>A remix of Concat. AGPL-3.0-or-later. See THIRD_PARTY_NOTICES.md.</string>
  <key>NSMicrophoneUsageDescription</key><string>$NAME records voiceovers and narration from your microphone.</string>
  <key>NSCameraUsageDescription</key><string>$NAME records your camera beside the screen when you choose one.</string>
</dict>
</plist>
PLIST
cp LICENSE THIRD_PARTY_NOTICES.md "$app/Contents/Resources/"

dylibbundler -od -b -x "$app/Contents/MacOS/concat" \
  -d "$app/Contents/Frameworks" -p @executable_path/../Frameworks >/dev/null
if otool -L "$app/Contents/MacOS/concat" | grep -E '/opt/homebrew|/usr/local'; then
  die "the binary still loads libraries from outside the bundle"
fi
scripts/ci/check-min-os.sh "$app" "$MACOSX_DEPLOYMENT_TARGET" || true

# ── Sign ─────────────────────────────────────────────────────────────────
say "sign"
entitlements="$out/entitlements.plist"
cat > "$entitlements" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>com.apple.security.device.audio-input</key><true/><key>com.apple.security.device.camera</key><true/></dict></plist>
PLIST
find "$app/Contents/Frameworks" -name '*.dylib' -exec \
  codesign --force --options runtime --timestamp -s "$identity" {} \;
codesign --force --options runtime --timestamp --entitlements "$entitlements" -s "$identity" "$app/Contents/MacOS/fincut-recorder"
codesign --force --options runtime --timestamp --entitlements "$entitlements" -s "$identity" "$app/Contents/MacOS/concat"
codesign --force --options runtime --timestamp --entitlements "$entitlements" -s "$identity" "$app"
codesign --verify --deep --strict "$app"

# ── Smoke: a copy, with nothing of the build machine to lean on ──────────
# A launched bundle picks up com.apple.provenance and will not staple, so
# the copy is what runs. The vendored FFmpeg is moved aside for the run.
say "smoke"
probe=$(mktemp -d)
ditto "$app" "$probe/$NAME.app"
mv "$ffmpeg" "$ffmpeg.aside"
restore() { [ -d "$ffmpeg.aside" ] && mv "$ffmpeg.aside" "$ffmpeg"; rm -rf "$probe"; }
trap restore EXIT
scripts/ci/smoke-macos.sh "$probe/$NAME.app"
restore; trap - EXIT

if [ "$local_only" = 1 ]; then
  say "install"
  osascript -e "tell application id \"$BUNDLE_ID\" to quit" >/dev/null 2>&1 || true
  sleep 2
  pkill -f "/Applications/$NAME.app/Contents/MacOS/concat" 2>/dev/null || true
  rm -rf "/Applications/$NAME.app"
  ditto "$app" "/Applications/$NAME.app"
  say "local: /Applications/$NAME.app is $version, signed, not notarised; nothing published"
  exit 0
fi

notarise() {
  local what=$1 log
  log=$(xcrun notarytool submit "$what" --keychain-profile "$PROFILE" --wait 2>&1) || { echo "$log"; die "notarytool failed on $what"; }
  echo "$log" | tail -4
  grep -q 'status: Accepted' <<< "$log" || die "Apple did not accept $what"
}

# ── Notarise the app, staple it, then the image ──────────────────────────
say "notarise the app"
ditto -c -k --keepParent "$app" "$out/app.zip"
notarise "$out/app.zip"
rm "$out/app.zip"
xcrun stapler staple "$app"

say "image"
stage="$out/stage"; mkdir "$stage"
ditto "$app" "$stage/$NAME.app"
ln -s /Applications "$stage/Applications"
hdiutil create -volname "$NAME $version" -srcfolder "$stage" -ov -format UDZO "$dmg" >/dev/null
rm -rf "$stage"
codesign --force --timestamp -s "$identity" "$dmg"
say "notarise the image"
notarise "$dmg"
xcrun stapler staple "$dmg"

# ── Verify the artifact ──────────────────────────────────────────────────
say "verify"
xcrun stapler validate "$dmg"
spctl -a -vvv -t open --context context:primary-signature "$dmg" 2>&1 | tee "$out/spctl-dmg.txt"
grep -q 'source=Notarized Developer ID' "$out/spctl-dmg.txt" || die "the image is not Notarized Developer ID"
mnt=$(hdiutil attach -nobrowse -readonly "$dmg" | grep Volumes | awk -F'\t' '{print $NF}')
spctl -a -vvv -t exec "$mnt/$NAME.app" 2>&1 | tee "$out/spctl-app.txt"
xcrun stapler validate "$mnt/$NAME.app"
hdiutil detach "$mnt" >/dev/null
grep -q 'source=Notarized Developer ID' "$out/spctl-app.txt" || die "the app is not Notarized Developer ID"
shasum -a 256 "$dmg" | tee "$dmg.sha256"

# What the app's updater reads: this release's package for this machine,
# its size and its digest, checked before anything is put in place.
manifest="$out/manifest.json"
cat > "$manifest" <<MANIFEST
{
  "schema": 2,
  "version": "$version",
  "tag": "$tag",
  "binaries": {
    "macos": {
      "$arch": {
        "dmg": {
          "file": "$(basename "$dmg")",
          "url": "https://github.com/$REPO/releases/download/$tag/$(basename "$dmg")",
          "bytes": $(stat -f %z "$dmg"),
          "sha256": "$(shasum -a 256 "$dmg" | cut -d' ' -f1)"
        }
      }
    }
  }
}
MANIFEST

if [ "$dry" = 1 ]; then
  say "dry run: $dmg is verified; nothing tagged or published"
  exit 0
fi

# ── Publish ──────────────────────────────────────────────────────────────
say "publish"
branch=$(git rev-parse --abbrev-ref HEAD)
git push fork "$branch"
git tag "$tag"
git push fork "$tag"
# $REPO holds the source as snapshots, one commit per release, each the
# exact tree this build came from; the working history stays in $OLD_REPO.
git remote get-url fincut >/dev/null 2>&1 || git remote add fincut "https://github.com/$REPO.git"
prev=$(git ls-remote fincut refs/heads/main | cut -f1)
if [ -n "$prev" ]; then git fetch --quiet fincut main; fi
snap=$(git commit-tree "HEAD^{tree}" ${prev:+-p "$prev"} -m "$NAME $version")
git push fincut "$snap:refs/heads/main" "$snap:refs/tags/$tag"
notes="$out/notes.md"
cat > "$notes" <<NOTES
$NAME is a remix of [Concat](https://github.com/jub0t/Concat) $engine, the open-source video editor: a fork. It is not an official Concat build; please report problems with it here, not upstream.

**What differs from Concat $engine**

- The built-in MCP server covers the whole API: transcription, text-to-speech, speech-model downloads, reverse, freeze frame, replace media, saving templates, a video contact sheet and a sound outline, plus \`job_status\` and \`job_wait\` for any job. See \`docs/MCP.md\`.
- The macOS build is signed with a Developer ID and notarised, so it opens without a Gatekeeper warning.
- It updates itself from this repository: it looks for a newer release at launch and says when there is one, and Settings, then Version, downloads it, checks its digest and puts it in place.
- It is FinCut throughout: its own name in the window and its messages, its own icon, its own settings folder (\`~/Library/Application Support/$BUNDLE_ID\`), and it reads this repository's releases, not Concat's.
- It records the screen. A take is the picture with no pointer in it and the pointer's path beside it, and it lands on the timeline already edited: a zoom shot wherever you clicked, scrolled or came to rest, the pointer redrawn and smoothed, a ring at each click, all as ordinary clips and keyframes. From an agent: \`capture_sources\`, \`capture_start\`, \`capture_stop\`, \`take_import\`. macOS 14 or later, and macOS asks for Screen Recording the first time.
- \`fork/video/\` has scripts that drive it over MCP: an incident recap video from a PagerDuty incident id, built on a template you can restyle in the window, and a promo laid out by hand.

**Install**

Download the disk image, open it and drag $NAME to Applications. macOS $MACOSX_DEPLOYMENT_TARGET or later, $arch.

To use it from an AI agent: \`claude mcp add fincut -- /Applications/$NAME.app/Contents/MacOS/concat --mcp\`

Licence: AGPL-3.0-or-later. Source for this build is this repository at tag \`$tag\`.
NOTES
gh release create "$tag" "$dmg" "$dmg.sha256" "$manifest" --repo "$REPO" --title "$NAME $version" --notes-file "$notes"
# Builds before 0.2.13.6 update from $OLD_REPO; this release there moves them here.
old_notes="$out/old-notes.md"
printf '%s has moved to https://github.com/%s. This release is the same build; once installed, it updates from there.\n' "$NAME" "$REPO" > "$old_notes"
gh release create "$tag" "$dmg" "$dmg.sha256" "$manifest" --repo "$OLD_REPO" --title "$NAME $version" --notes-file "$old_notes"
