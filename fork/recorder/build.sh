#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Justyn Roberts
#
# Builds fincut-recorder, the screen-capture helper, with plain swiftc.
#
#   fork/recorder/build.sh [out-file]
#
# The sources are DemoDog's recorder (MIT, fintonlabs.com). ScreenCaptureKit
# as it is used here needs macOS 14; on an older system FinCut says so and
# offers no recording.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here/../../dist/fincut-recorder}
mkdir -p "$(dirname "$out")"
command -v swiftc >/dev/null || { echo "swiftc not found: xcode-select --install" >&2; exit 1; }
swiftc -swift-version 5 -O -target "$(uname -m)-apple-macosx14.0" \
  -framework ScreenCaptureKit -framework AVFoundation -framework AppKit \
  -framework CoreMedia -framework CoreGraphics \
  "$here/Sources/Support.swift" "$here/Sources/Globals.swift" "$here/Sources/Sources.swift" \
  "$here/Sources/InputTracker.swift" "$here/Sources/CaptureSession.swift" "$here/Sources/Extras.swift" "$here/Sources/Overlay.swift" \
  "$here/Sources/main.swift" \
  -o "$out"
echo "built $out"
