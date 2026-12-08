# Ejecuta la interfaz web en un contenedor.
#
#   $env:ESTUDIAR_PROVIDER = "mock"; powershell -ExecutionPolicy Bypass -File scripts/run.ps1
#
# La aplicación queda en http://127.0.0.1:7373 (o el puerto de ESTUDIAR_PORT).
param(
    [string]$Image = "estudiar-rust-builder"
)

$ErrorActionPreference = "Stop"

$port = if ($env:ESTUDIAR_PORT) { $env:ESTUDIAR_PORT } else { "7373" }

$envArgs = @(
    "-e", "ESTUDIAR_DB=/data/estudiar.db",
    "-e", "ESTUDIAR_NO_BROWSER=1"
)
foreach ($name in @(
    "ESTUDIAR_PROVIDER",
    "ESTUDIAR_PASSPHRASE",
    "ESTUDIAR_API_KEY",
    "ESTUDIAR_BASE_URL",
    "ESTUDIAR_MODEL",
    "ESTUDIAR_MODALITY"
)) {
    $value = [Environment]::GetEnvironmentVariable($name)
    if ($value) { $envArgs += @("-e", "$name=$value") }
}

docker run --rm -it `
    -p "127.0.0.1:${port}:${port}" `
    -v "${PWD}:/app" `
    -v estudiar-cargo-registry:/usr/local/cargo/registry `
    -v estudiar-cargo-git:/usr/local/cargo/git `
    -v estudiar-target:/app/target `
    -v estudiar-data:/data `
    -w /app `
    @envArgs `
    $Image cargo run --release --locked --bin estudiar -- --host 0.0.0.0 --port $port
