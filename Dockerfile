# Entorno de compilación de Estudiar.
#
# Reutiliza la imagen de Rust que ya está en la máquina (rust:latest, Debian 12
# bookworm, rustc 1.99.x) y solo añade lo imprescindible para compilar SQLCipher
# y OpenSSL:
#   - make        : lo necesita el build de SQLCipher.
#   - pkg-config  : para localizar OpenSSL.
#   - libssl-dev  : cabeceras de OpenSSL que usan SQLCipher y reqwest/native-tls.
#
#   docker build --build-arg RUST_IMAGE=rust:latest -t estudiar-rust-builder .
#   docker run --rm -v "$PWD":/app -w /app estudiar-rust-builder cargo build --release
#
# Para fijar una versión concreta sin descargar otra imagen base, la etiqueta
# local debe existir (por ejemplo `rust:1.99.1-bookworm`). Si no existe, Docker
# la descargará.
ARG RUST_IMAGE=rust:latest
FROM ${RUST_IMAGE}

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        make \
        pkg-config \
        libssl-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
