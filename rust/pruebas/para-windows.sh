#!/usr/bin/env bash
# Compila la ventana para Windows y la deja lista en target/programa.   para-windows.sh [--release]
set -euo pipefail
cd "$(dirname "$0")/.."
./en-docker.sh cargo build -q -p esign --target x86_64-pc-windows-gnu "$@"
perfil=debug; [ "${1:-}" = --release ] && perfil=release
mkdir -p target/programa
cp "target/x86_64-pc-windows-gnu/$perfil/esign.exe" target/programa/
[ -f target/programa/pdfium.dll ] || { echo "Falta target/programa/pdfium.dll" >&2; exit 1; }
