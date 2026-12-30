#!/usr/bin/env bash
# Usa la ventana con Wine como una persona y guarda capturas en target/ventana. Los tiempos de Wine no dicen nada de Windows.
#   [ESCENAS="editor temas"] pruebas/ventana.sh carpeta-con-esign.exe-y-pdfium.dll
set -uo pipefail
programa=$(realpath -e "$1") || exit 1
cd "$(dirname "$0")"
salida=$(realpath -m ../target/ventana); mkdir -p "$salida"
read -ra escenas <<<"${ESCENAS:-inicio editor ingles chica pagina temas rechazos lote gaudi firma office instalada}"
una() {
  timeout -k 5 75 docker run --rm --init --memory=1500m --cpus=2 --user "$(id -u):$(id -g)" -e HOME=/tmp/casa \
    -e WINEDEBUG=-all -v "$programa:/programa:ro" -v "$salida:/salida" -v "$PWD:/pruebas:ro" pidi-probar \
    bash /pruebas/escenas.sh "$1" >"$salida/$1.txt" 2>&1
}
# De a cuatro: cada una levanta su propio Wine.
for ((i = 0; i < ${#escenas[@]}; i += 4)); do
  for e in "${escenas[@]:i:4}"; do una "$e" & done; wait
done
fallo=0
for e in "${escenas[@]}"; do
  if grep -q '^LISTO$' "$salida/$e.txt" && ! grep -q '^FALLA' "$salida/$e.txt"; then echo "✔ $e"
  else echo "✘ $e"; tail -15 "$salida/$e.txt"; fallo=1; fi
done
exit $fallo
