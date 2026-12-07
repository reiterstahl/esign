#!/bin/bash
# Abre eSign desde el código en macOS. Se puede abrir con doble clic en el Finder.
# Prepara un entorno de Python en .venv la primera vez. Los argumentos pasan a firma_app.py.

set -u
cd "$(dirname "$0")/.." || exit 1

fallar() {
    echo "$1"
    [ -n "${CI:-}" ] || read -r -p "Pulsá Retorno para cerrar. " _
    exit 1
}

PYTHON=""
for candidato in python3.11 /Library/Frameworks/Python.framework/Versions/3.11/bin/python3.11 /opt/homebrew/bin/python3.11; do
    if command -v "$candidato" >/dev/null 2>&1; then
        PYTHON=$(command -v "$candidato")
        break
    fi
done
[ -n "$PYTHON" ] || fallar "Hace falta Python 3.11. Descargalo de https://www.python.org/downloads/macos/"

# En Apple Silicon, un Python para Intel correría con Rosetta y no podría cargar el controlador nativo.
if [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ] && [ "$("$PYTHON" -c 'import platform; print(platform.machine())')" != arm64 ]; then
    fallar "El Python encontrado ($PYTHON) es para Intel. Instalá la versión universal de python.org."
fi

if [ ! -x .venv/bin/python ]; then
    "$PYTHON" -m venv .venv || fallar "No se pudo crear el entorno de Python en .venv."
fi

echo "Preparando las dependencias de eSign..."
.venv/bin/python -m pip install --disable-pip-version-check --quiet -r requirements.txt \
    || fallar "No se pudieron instalar las dependencias."

exec .venv/bin/python firma_app.py "$@"
