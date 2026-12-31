#!/usr/bin/env bash
# Prueba el motor de Linux contra las bibliotecas de la versión en Python.
#   correr.sh firma [--sinpe]   Firma con una autoridad propia. Con --sinpe, los sellos los da el servicio real.
#   correr.sh avisos            Compara cada diseño del aviso.
#   correr.sh usar tarjeta      Firma usando la ventana, como una persona: monitor, inicio, tarjeta, gaudi, repetir, office, acerca o ingles.
#                               Antes: ./en-docker.sh cargo build -p esign --features pruebas
#   correr.sh capturas claro    Saca las capturas del README en target/capturas: claro, oscuro o demo. Usa la misma compilación.
set -euo pipefail
cd "$(dirname "$0")/.."
imagen=esign-motor-pruebas
docker build -q -t $imagen -f pruebas/Dockerfile .. >/dev/null
extra=()
if [ "$1" = usar ] || [ "$1" = capturas ]; then
  imagen=esign-ventana-pruebas; docker build -q -t $imagen - <pruebas/Dockerfile.ventana >/dev/null
fi
# La carpeta que se ve en las capturas.
[ "$1" = capturas ] && extra=(--tmpfs "/Users/andrea:uid=$(id -u)")
exec docker run --rm --init --memory=2g --cpus=3 --user "$(id -u):$(id -g)" -e HOME=/tmp -e PYTHONDONTWRITEBYTECODE=1 \
  -v "$(dirname "$PWD"):/src:ro" -v "$PWD/target:/salida" "${extra[@]}" $imagen \
  python -W ignore "/src/rust/pruebas/$1.py" "${@:2}"
