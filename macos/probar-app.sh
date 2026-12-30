#!/bin/bash
# Prueba el .dmg: lo monta, copia eSign.app fuera de la imagen, revisa el paquete y lo usa con un PDF.
# Uso: macos/probar-app.sh [ruta del .dmg] [carpeta para las capturas]

set -euo pipefail
cd "$(dirname "$0")/.."

DMG=${1:-dist/eSign-macOS.dmg}
CAPTURAS=${2:-capturas}
mkdir -p "$CAPTURAS"
TEMPORAL=$(mktemp -d)
PUNTO=$(hdiutil attach -nobrowse -readonly "$DMG" | awk -F'\t' '/\/Volumes\// {print $NF}' | tail -1)
trap 'hdiutil detach "$PUNTO" -quiet || true' EXIT

test -d "$PUNTO/eSign.app"
test -f "$PUNTO/LEEME - primera apertura.txt"
test "$(readlink "$PUNTO/Aplicaciones")" = /Applications
cp -R "$PUNTO/eSign.app" "$TEMPORAL/"
APP=$TEMPORAL/eSign.app
PLIST=$APP/Contents/Info.plist
EJECUTABLE=$APP/Contents/MacOS/eSign

codesign --verify --deep --strict "$APP"
codesign -dv "$APP" 2>&1 | grep -q "Signature=adhoc"
test "$(plutil -extract CFBundleIdentifier raw "$PLIST")" = com.reiterstahl.esign
test "$(plutil -extract LSMinimumSystemVersion raw "$PLIST")" = 15.0
for archivo in "$EJECUTABLE" "$APP/Contents/MacOS/libpdfium.dylib"; do
    test "$(lipo -archs "$archivo")" = arm64
    MINIMO=$(vtool -show-build "$archivo" | awk '$1 == "minos" {print $2}')
    [[ ${MINIMO%%.*} -le 15 ]] || { echo "$archivo pide macOS $MINIMO."; exit 1; }
done
for archivo in eSign.icns LICENSE.txt LICENCIAS-DE-TERCEROS.txt; do
    test -s "$APP/Contents/Resources/$archivo" || { echo "Falta $archivo en el paquete."; exit 1; }
done
# La compilación de pruebas acepta una autoridad de mentira: nunca se publica.
if grep -q ESIGN_PRUEBA_ "$EJECUTABLE"; then echo "El ejecutable es una compilación de pruebas."; exit 1; fi
test "$("$EJECUTABLE" --version)" = "$(tr -d '[:space:]' < VERSION)"
du -sh "$APP"

# La consulta de versiones, contra GitHub de verdad: 0 al día o 5 disponible.
CODIGO=0; "$EJECUTABLE" --consultar-actualizaciones || CODIGO=$?
if [[ $CODIGO == 1 ]]; then
    # GitHub limita las consultas anónimas por dirección, y las Mac de Actions la comparten.
    QUEDAN=$(curl -sI https://api.github.com/repos/reiterstahl/esign/releases/latest | awk 'tolower($1) == "x-ratelimit-remaining:" {print $2 + 0}')
    [[ $QUEDAN == 0 ]] || { echo "La búsqueda de versiones falló y a GitHub le quedaban ${QUEDAN:-?} consultas."; exit 1; }
    echo "GitHub no admite más consultas desde esta dirección: la búsqueda de versiones quedó sin probar."
elif [[ $CODIGO != 0 && $CODIGO != 5 ]]; then
    echo "La búsqueda de versiones respondió $CODIGO."; exit 1
fi

# Como la abre una persona: desde Launch Services y con un PDF. Sigue el idioma que macOS tenga para eSign.
usar() {
    local idioma=$1 salir=$2
    defaults write com.reiterstahl.esign AppleLanguages -array "$idioma"
    : > "$TEMPORAL/errores.txt"
    open -n "$APP" --stderr "$TEMPORAL/errores.txt" --args "$PWD/rust/pruebas/contrato.pdf"
    sleep 8
    pgrep -x eSign >/dev/null || { cat "$TEMPORAL/errores.txt"; echo "eSign se cerró al abrirse ($idioma)."; exit 1; }
    screencapture -x "$CAPTURAS/app-$idioma.png"
    osascript -e 'tell application "System Events" to tell process "eSign" to get {name of windows, position of windows, size of windows, name of menu items of menu 1 of menu bar item 2 of menu bar 1}' || true
    # Salir desde el menú cierra la ventana y termina el programa.
    osascript -e "tell application \"System Events\" to tell process \"eSign\" to click menu item \"$salir\" of menu 1 of menu bar item 2 of menu bar 1"
    sleep 2
    if pgrep -x eSign >/dev/null; then echo "«$salir» no cerró el programa."; pkill -x eSign; exit 1; fi
    if [[ -s $TEMPORAL/errores.txt ]]; then cat "$TEMPORAL/errores.txt"; fi
}
usar es-CR "Salir de eSign"
usar en-US "Quit eSign"
defaults delete com.reiterstahl.esign AppleLanguages

# Sin notarización, Gatekeeper rechaza la app descargada hasta que la persona la autoriza (LEEME).
xattr -w com.apple.quarantine "0081;$(printf %x "$(date +%s)");Safari;" "$APP"
if spctl --assess --type execute "$APP" 2>/dev/null; then
    echo "Gatekeeper aceptó la app descargada."
else
    echo "Gatekeeper pide autorizar la primera apertura, como explica el LEEME."
fi
echo "eSign.app abrió con un PDF y se cerró desde el menú, en español y en inglés."
