#!/bin/bash
# Genera dist/eSign.app y dist/eSign-macOS.dmg para Apple Silicon, con firma local (ad hoc).
# Uso: macos/empaquetar.sh [versión]. Necesita .venv con Python 3.11 para arm64.

set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=${1:-$(tr -d '[:space:]' < VERSION)}
[[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "VERSION debe tener el formato X.Y.Z."; exit 1; }
PYTHON=.venv/bin/python
APP=dist/eSign.app
PLIST=$APP/Contents/Info.plist
TRABAJO=build/macos

"$PYTHON" -m pip install --disable-pip-version-check --quiet --require-hashes -r requirements-empaquetar.txt
mkdir -p "$TRABAJO"
printf '{"version": "%s"}\n' "$VERSION" > "$TRABAJO/distribucion.json"
rm -rf "$APP" dist/eSign dist/eSign-macOS.dmg

"$PYTHON" -m PyInstaller --noconfirm --windowed --onedir --name eSign --target-arch arm64 \
    --osx-bundle-identifier com.reiterstahl.esign --icon "$PWD/macos/eSign.icns" \
    --distpath dist --workpath "$TRABAJO" --specpath "$TRABAJO" \
    --add-data "$PWD/certificados/raiz-nacional-cr.pem:certificados" \
    --add-data "$PWD/datos:datos" --add-data "$PWD/web:web" --add-data "$PWD/$TRABAJO/distribucion.json:." \
    --collect-all pypdfium2_raw --collect-data pyhanko --collect-data tzdata \
    --copy-metadata pypdfium2 --copy-metadata Pillow --copy-metadata pyHanko \
    inicio_macos.py

plutil -replace CFBundleShortVersionString -string "$VERSION" "$PLIST"
plutil -replace CFBundleVersion -string "$VERSION" "$PLIST"
plutil -replace LSMinimumSystemVersion -string 15.0 "$PLIST"
plutil -replace LSApplicationCategoryType -string public.app-category.productivity "$PLIST"
plutil -replace NSHighResolutionCapable -bool true "$PLIST"
plutil -replace NSHumanReadableCopyright -string "Copyright © 2026 Rolando QR. Licencia GNU GPL 3.0." "$PLIST"
cp LICENSE "$APP/Contents/Resources/LICENSE.txt"

# Firma local: macOS la exige para ejecutar código en Apple Silicon, pero no reemplaza la notarización.
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"

IMAGEN=$TRABAJO/dmg
rm -rf "$IMAGEN"
mkdir -p "$IMAGEN"
cp -R "$APP" "$IMAGEN/"
ln -s /Applications "$IMAGEN/Aplicaciones"
cp macos/LEEME.txt "$IMAGEN/LEEME - primera apertura.txt"
hdiutil create -volname "eSign $VERSION" -srcfolder "$IMAGEN" -ov -format UDZO dist/eSign-macOS.dmg >/dev/null
echo "$PWD/dist/eSign-macOS.dmg"
