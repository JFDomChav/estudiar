# Ejecuta las pruebas del workspace dentro de Docker. No hace falta Rust en el
# equipo.
#
#   powershell -ExecutionPolicy Bypass -File scripts/test.ps1
param(
    [string]$Image = "estudiar-rust-builder",
    [string]$RustImage = "rust:latest"
)

$ErrorActionPreference = "Stop"

docker build --build-arg "RUST_IMAGE=$RustImage" -f Dockerfile -t $Image .

docker run --rm `
    -v "${PWD}:/app" `
    -v estudiar-cargo-registry:/usr/local/cargo/registry `
    -v estudiar-cargo-git:/usr/local/cargo/git `
    -v estudiar-target:/app/target `
    -w /app `
    $Image cargo test --workspace --release --locked
