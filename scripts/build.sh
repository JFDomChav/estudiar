#!/usr/bin/env sh
# Compila el proyecto dentro de una imagen de Rust con las dependencias
# necesarias para SQLCipher (make, pkg-config, libssl-dev). No hace falta Rust
# en el equipo.
#
#   sh scripts/build.sh
#
# Variables:
#   ESTUDIAR_BUILDER  nombre de la imagen constructora (por defecto estudiar-rust-builder)
#   ESTUDIAR_RUST_IMAGE  imagen base (por defecto rust:latest, ya descargada)
set -eu

IMAGE="${ESTUDIAR_BUILDER:-estudiar-rust-builder}"
RUST_IMAGE="${ESTUDIAR_RUST_IMAGE:-rust:latest}"

docker build --build-arg "RUST_IMAGE=$RUST_IMAGE" -f Dockerfile -t "$IMAGE" .

# El target va a un volumen: evita mezclar artefactos Linux con el target del
# equipo y mantiene limpio el directorio del proyecto.
docker run --rm \
  -v "$(pwd)":/app \
  -v estudiar-cargo-registry:/usr/local/cargo/registry \
  -v estudiar-cargo-git:/usr/local/cargo/git \
  -v estudiar-target:/app/target \
  -w /app \
  "$IMAGE" cargo build --release --locked
