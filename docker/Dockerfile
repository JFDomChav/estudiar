# syntax=docker/dockerfile:1
#
# Imagen final de Estudiar: compila el binario y lo deja (solo él) junto a las
# bibliotecas de sistema que necesita en tiempo de ejecución (OpenSSL, para
# SQLCipher). El binario enlaza OpenSSL dinámicamente, de ahí libssl3.
#
#   docker build -f docker/Dockerfile -t estudiar .
#   docker run -d --name estudiar -p 127.0.0.1:7373:7373 \
#       -v estudiar-data:/data -e ESTUDIAR_PROVIDER=mock \
#       estudiar --host 0.0.0.0
#
# La interfaz web queda en http://127.0.0.1:7373. La primera vez se crea la
# contraseña desde la propia página.
#
# Nota: la compilación descarga y compila SQLCipher; la primera vez tarda.

# Se reutilizan las imágenes locales (rust:latest y debian:bookworm-slim, ambas
# Debian 12 bookworm) para no descargar capas extra. Si se quiere fijar versión,
# pasar --build-arg BUILDER_IMAGE=rust:1.99.1-bookworm.
ARG BUILDER_IMAGE=rust:latest
FROM ${BUILDER_IMAGE} AS builder

RUN apt-get update \
    && apt-get install -y --no-install-recommends make pkg-config libssl-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src

COPY Cargo.toml ./
COPY Cargo.lock ./
COPY crates ./crates

# Las cachés de Cargo aceleran las reconstrucciones sin engordar la imagen.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin estudiar

ARG RUNTIME_IMAGE=debian:bookworm-slim
FROM ${RUNTIME_IMAGE} AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends libssl3 ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /src/target/release/estudiar /usr/local/bin/estudiar

ENV ESTUDIAR_DB=/data/estudiar.db \
    ESTUDIAR_NO_BROWSER=1
VOLUME ["/data"]

ENTRYPOINT ["estudiar"]
