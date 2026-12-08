#!/usr/bin/env sh
# Ejecuta las pruebas del workspace dentro de Docker. No hace falta Rust en el
# equipo.
#
#   sh scripts/test.sh
#
# Variables:
#   ESTUDIAR_BUILDER  nombre de la imagen constructora (por defecto estudiar-rust-builder)
#   ESTUDIAR_RUST_IMAGE  imagen base (por defecto rust:latest, ya descargada)
set -eu

IMAGE="${ESTUDIAR_BUILDER:-estudiar-rust-builder}"
RUST_IMAGE="${ESTUDIAR_RUST_IMAGE:-rust:latest}"

docker build --build-arg "RUST_IMAGE=$RUST_IMAGE" -f Dockerfile -t "$IMAGE" .

docker run --rm \
  -v "$(pwd)":/app \
  -v estudiar-cargo-registry:/usr/local/cargo/registry \
  -v estudiar-cargo-git:/usr/local/cargo/git \
  -v estudiar-target:/app/target \
  -w /app \
  "$IMAGE" cargo test --workspace --release --locked
