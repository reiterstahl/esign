#!/bin/bash
# Compila eSign y arma dist/eSign.app y dist/eSign-macOS.dmg para Apple Silicon, con firma local (ad hoc).
# Necesita Rust y Python 3 con pip, que baja PDFium.

set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(tr -d '[:space:]' < VERSION)
[[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "VERSION debe tener el formato X.Y.Z."; exit 1; }
DECLARADA=$(sed -n 's/^version = "\(.*\)"/\1/p' rust/ventana/Cargo.toml | head -1)
[[ $DECLARADA == "$VERSION" ]] || { echo "VERSION dice $VERSION y rust/ventana/Cargo.toml dice $DECLARADA."; exit 1; }
export MACOSX_DEPLOYMENT_TARGET=15.0
OBJETIVO=aarch64-apple-darwin
APP=dist/eSign.app
TRABAJO=build/macos

cargo build --manifest-path rust/Cargo.toml --locked --release -p esign --target "$OBJETIVO"

rm -rf "$APP" "$TRABAJO" dist/eSign-macOS.dmg
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$TRABAJO"
cp "rust/target/$OBJETIVO/release/esign" "$APP/Contents/MacOS/eSign"
# La app de pruebas admite una autoridad y una tarjeta simuladas. Comprobar antes de firmar el paquete.
if LC_ALL=C grep -aq ESIGN_PRUEBA_ "$APP/Contents/MacOS/eSign"; then
    echo "No se puede distribuir una compilación de pruebas."
    exit 1
fi
sed "s/VERSION/$VERSION/" macos/Info.plist > "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"
cp macos/eSign.icns "$APP/Contents/Resources/"
cp LICENSE "$APP/Contents/Resources/LICENSE.txt"

# PDFium sale de la rueda de pypdfium2 que fija el lockfile, con su hash.
awk '/^pypdfium2==/ {si = 1; print; next} /^[^ ]/ {si = 0} si' requirements-empaquetar.txt > "$TRABAJO/requisito.txt"
python3 -m pip download --disable-pip-version-check --quiet --no-deps --require-hashes --only-binary :all: \
    --platform macosx_15_0_arm64 -d "$TRABAJO" -r "$TRABAJO/requisito.txt"
RUEDA=$(ls "$TRABAJO"/*.whl)
unzip -q -j "$RUEDA" 'pypdfium2_raw/libpdfium.dylib' -d "$APP/Contents/MacOS"
python3 rust/licencias.py "$APP/Contents/Resources/LICENCIAS-DE-TERCEROS.txt" "$RUEDA" "$OBJETIVO"

# Firma local: macOS la exige para ejecutar código en Apple Silicon, pero no reemplaza la notarización.
codesign --force --sign - "$APP/Contents/MacOS/libpdfium.dylib"
codesign --force --sign - "$APP"
codesign --verify --deep --strict "$APP"

IMAGEN=$TRABAJO/dmg
mkdir -p "$IMAGEN"
cp -R "$APP" "$IMAGEN/"
ln -s /Applications "$IMAGEN/Aplicaciones"
cp macos/LEEME.txt "$IMAGEN/LEEME - primera apertura.txt"
# A veces macOS todavía está revisando la carpeta y dice «Resource busy».
for i in 1 2 3; do
    hdiutil create -quiet -volname "eSign $VERSION" -srcfolder "$IMAGEN" -ov -format ULFO dist/eSign-macOS.dmg && break
    [[ $i == 3 ]] && exit 1
    sleep 5
done
ls -l "$PWD/dist/eSign-macOS.dmg"
