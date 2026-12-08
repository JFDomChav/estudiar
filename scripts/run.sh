#!/usr/bin/env sh
# Ejecuta la interfaz web en un contenedor, guardando los datos cifrados en el
# volumen "estudiar-data". La aplicación queda en http://127.0.0.1:7373.
#
#   ESTUDIAR_PROVIDER=mock sh scripts/run.sh
#   ESTUDIAR_PROVIDER=openai ESTUDIAR_API_KEY=sk-... sh scripts/run.sh
set -eu

IMAGE="${ESTUDIAR_BUILDER:-estudiar-rust-builder}"
PORT="${ESTUDIAR_PORT:-7373}"

docker build -f Dockerfile -t "$IMAGE" .

docker run --rm -it \
  -p "127.0.0.1:${PORT}:${PORT}" \
  -v "$(pwd)":/app \
  -v estudiar-cargo-registry:/usr/local/cargo/registry \
  -v estudiar-cargo-git:/usr/local/cargo/git \
  -v estudiar-target:/app/target \
  -v estudiar-data:/data \
  -w /app \
  -e ESTUDIAR_DB=/data/estudiar.db \
  -e ESTUDIAR_NO_BROWSER=1 \
  ${ESTUDIAR_PROVIDER:+-e ESTUDIAR_PROVIDER="$ESTUDIAR_PROVIDER"} \
  ${ESTUDIAR_PASSPHRASE:+-e ESTUDIAR_PASSPHRASE="$ESTUDIAR_PASSPHRASE"} \
  ${ESTUDIAR_API_KEY:+-e ESTUDIAR_API_KEY="$ESTUDIAR_API_KEY"} \
  ${ESTUDIAR_BASE_URL:+-e ESTUDIAR_BASE_URL="$ESTUDIAR_BASE_URL"} \
  ${ESTUDIAR_MODEL:+-e ESTUDIAR_MODEL="$ESTUDIAR_MODEL"} \
  ${ESTUDIAR_MODALITY:+-e ESTUDIAR_MODALITY="$ESTUDIAR_MODALITY"} \
  "$IMAGE" cargo run --release --locked --bin estudiar -- --host 0.0.0.0 --port "$PORT"
