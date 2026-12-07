#!/bin/bash
# Prueba el .dmg: lo monta, copia eSign.app fuera de la imagen y comprueba el paquete y que abra con un PDF.
# Uso: macos/probar-app.sh [ruta del .dmg]

set -euo pipefail
cd "$(dirname "$0")/.."

DMG=${1:-dist/eSign-macOS.dmg}
TEMPORAL=$(mktemp -d)
PUNTO=$(hdiutil attach -nobrowse -readonly "$DMG" | awk -F'\t' '/\/Volumes\// {print $NF}' | tail -1)
trap 'hdiutil detach "$PUNTO" -quiet || true' EXIT

test -d "$PUNTO/eSign.app"
test -f "$PUNTO/LEEME - primera apertura.txt"
test "$(readlink "$PUNTO/Aplicaciones")" = /Applications
cp -R "$PUNTO/eSign.app" "$TEMPORAL/"
APP=$TEMPORAL/eSign.app
PLIST=$APP/Contents/Info.plist

codesign --verify --deep --strict "$APP"
codesign -dv "$APP" 2>&1 | grep -q "Signature=adhoc"
test "$(lipo -archs "$APP/Contents/MacOS/eSign")" = arm64
test "$(plutil -extract CFBundleIdentifier raw "$PLIST")" = com.reiterstahl.esign
test "$(plutil -extract LSMinimumSystemVersion raw "$PLIST")" = 15.0
for archivo in web/index.html certificados/raiz-nacional-cr.pem datos/cielo.json distribucion.json LICENSE.txt; do
    test -e "$APP/Contents/Resources/$archivo" || { echo "Falta $archivo en el paquete."; exit 1; }
done
test "$("$APP/Contents/MacOS/eSign" --version)" = "$(tr -d '[:space:]' < VERSION)"

# eSign tiene que seguir abierto unos segundos después de cargar un PDF, sin errores de Python.
.venv/bin/python -c "import pypdfium2, sys; d = pypdfium2.PdfDocument.new(); d.new_page(612, 792).close(); d.save(sys.argv[1])" \
    "$TEMPORAL/contrato.pdf"
"$APP/Contents/MacOS/eSign" "$TEMPORAL/contrato.pdf" > "$TEMPORAL/registro.txt" 2>&1 &
PROCESO=$!
sleep 20
if ! kill -0 "$PROCESO" 2>/dev/null; then
    cat "$TEMPORAL/registro.txt"
    echo "eSign se cerró al abrirse."
    exit 1
fi
kill "$PROCESO"
wait "$PROCESO" 2>/dev/null || true
if grep -q Traceback "$TEMPORAL/registro.txt"; then
    cat "$TEMPORAL/registro.txt"
    exit 1
fi

# Sin notarización, Gatekeeper rechaza la app descargada hasta que la persona la autoriza (LEEME).
xattr -w com.apple.quarantine "0081;$(printf %x "$(date +%s)");Safari;" "$APP"
if spctl --assess --type execute "$APP" 2>/dev/null; then
    echo "Gatekeeper aceptó la app descargada."
else
    echo "Gatekeeper pide autorizar la primera apertura, como explica el LEEME."
fi
echo "eSign.app abrió con un PDF y se cerró sin errores."
