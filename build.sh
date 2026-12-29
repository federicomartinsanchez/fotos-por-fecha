#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=14.0
app='dist/Fotos por Fecha.app'
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" target/Fotos.iconset
cargo build --release --locked --offline
if [[ ! -f "target/Fotos.icns" || macos/Icon.swift -nt target/Fotos.icns ]]; then
    swift macos/Icon.swift
    iconutil -c icns target/Fotos.iconset -o target/Fotos.icns
fi
cp target/Fotos.icns "$app/Contents/Resources/"
cp macos/Info.plist "$app/Contents/"
swiftc -O -parse-as-library -import-objc-header macos/Bridge.h macos/Organizer.swift macos/App.swift \
    target/release/libfotos_por_fecha.a -framework ImageIO -framework CoreFoundation \
    -o "$app/Contents/MacOS/FotosPorFecha"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
printf 'Aplicación lista en %s/%s\n' "$PWD" "$app"
