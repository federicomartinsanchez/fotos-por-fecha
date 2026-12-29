#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=14.0
./build.sh
swiftc -DUI_TEST -parse-as-library -import-objc-header macos/Bridge.h macos/Organizer.swift macos/App.swift tests/Smoke.swift \
    target/release/libfotos_por_fecha.a -framework ImageIO -framework CoreFoundation -o target/smoke
target/smoke
