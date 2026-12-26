#!/usr/bin/env bash
# Prueba el motor de Linux contra las bibliotecas de la versión en Python.
#   correr.sh firma [--sinpe]   Firma con una autoridad propia. Con --sinpe, los sellos los da el servicio real.
#   correr.sh avisos            Compara cada diseño del aviso.
set -euo pipefail
cd "$(dirname "$0")/.."
docker build -q -t esign-motor-pruebas -f pruebas/Dockerfile .. >/dev/null
exec docker run --rm --memory=2g --cpus=4 --user "$(id -u):$(id -g)" -e HOME=/tmp -e PYTHONDONTWRITEBYTECODE=1 \
  -v "$(dirname "$PWD"):/src:ro" -v "$PWD/target:/salida" esign-motor-pruebas \
  python -W ignore "/src/rust/pruebas/$1.py" "${@:2}"
