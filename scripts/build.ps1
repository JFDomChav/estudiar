# Compila el proyecto dentro de una imagen de Rust con las dependencias
# necesarias para SQLCipher. No hace falta Rust en el equipo.
#
#   powershell -ExecutionPolicy Bypass -File scripts/build.ps1
#
# La imagen parte de la que ya está descargada (rust:latest) y las cachés viven
# en volúmenes de Docker, no en el disco del proyecto.
param(
    [string]$Image = "estudiar-rust-builder",
    [string]$RustImage = "rust:latest"
)

$ErrorActionPreference = "Stop"

docker build --build-arg "RUST_IMAGE=$RustImage" -f Dockerfile -t $Image .

# El target va a un volumen: evita mezclar artefactos Linux con el target de
# Windows y mantiene limpio el directorio del proyecto.
docker run --rm `
    -v "${PWD}:/app" `
    -v estudiar-cargo-registry:/usr/local/cargo/registry `
    -v estudiar-cargo-git:/usr/local/cargo/git `
    -v estudiar-target:/app/target `
    -w /app `
    $Image cargo build --release --locked
