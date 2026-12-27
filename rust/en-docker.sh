#!/usr/bin/env bash
# Corre cargo en el entorno de compilación de pidi, que ya trae mingw para generar el .exe desde Linux.
cd "$(dirname "$0")" && mkdir -p target/cache && exec docker run --rm --memory=4g --memory-swap=4g --cpus=4 \
  --user "$(id -u):$(id -g)" -e CARGO_BUILD_JOBS=3 -e CARGO_HOME=/src/rust/target/cache \
  -e CARGO_TARGET_DIR=/src/rust/target -v "$(dirname "$PWD"):/src" -w /src/rust pidi-compilar "$@"
