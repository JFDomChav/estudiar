# syntax=docker/dockerfile:1
#
# Extensión del builder de Estudiar para cross-compilar el .exe de Windows.
# Parte de estudiar-rust-builder (Rust + make + pkg-config + libssl-dev) y
# añade el compilador cruzado de MinGW-w64 y el target de Rust.
#
#   docker build -f docker/windows.Dockerfile -t estudiar-windows-builder .
#
# El binario se genera con scripts/build-windows-docker.ps1 y queda en
# dist\estudiar.exe. No hace falta instalar Rust ni MinGW en el host.
ARG BUILDER_IMAGE=estudiar-rust-builder
FROM ${BUILDER_IMAGE}

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        gcc-mingw-w64-x86-64 \
        binutils-mingw-w64-x86-64 \
    && rm -rf /var/lib/apt/lists/*

RUN rustup target add x86_64-pc-windows-gnu
