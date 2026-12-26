#!/usr/bin/env bash
# Prueba el binario de Linux contra una autoridad propia. Con --sinpe, los sellos los da el servicio real de SINPE.
set -euo pipefail
cd "$(dirname "$0")/.."
docker build -q -t esign-fase0-pruebas -f pruebas/Dockerfile .. >/dev/null
exec docker run --rm --memory=1500m --cpus=2 --user "$(id -u):$(id -g)" -e HOME=/tmp -e PYTHONDONTWRITEBYTECODE=1 \
  -v "$(dirname "$PWD"):/src:ro" -v "$PWD/target:/salida" esign-fase0-pruebas python -W ignore /src/rust/pruebas/firma.py "$@"
