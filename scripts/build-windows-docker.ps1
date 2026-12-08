# Cross-compila el .exe de Windows dentro de Docker.
#
#   powershell -ExecutionPolicy Bypass -File scripts/build-windows-docker.ps1
#
# Necesita:
#   - la imagen base estudiar-rust-builder (la crea scripts/build.ps1);
#   - las bibliotecas de vendor\openssl-mingw (no las borres).
#
# El binario se genera en el volumen estudiar-target-windows y se copia a
# dist\estudiar.exe. No hace falta Rust ni MinGW en el host.
param(
    [string]$Image = "estudiar-windows-builder",
    [string]$BaseImage = "estudiar-rust-builder"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

Push-Location $root
try {
    docker image inspect $BaseImage | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "Falta la imagen base '$BaseImage'. Ejecuta antes: powershell -ExecutionPolicy Bypass -File scripts/build.ps1"
    }

    $opensslLib = Join-Path $root "vendor\openssl-mingw\lib\liblibcrypto.a"
    if (-not (Test-Path $opensslLib)) {
        throw "Falta vendor\openssl-mingw. Es necesario para enlazar SQLCipher en Windows."
    }

    Write-Host "Construyendo $Image ..." -ForegroundColor Cyan
    docker build --build-arg "BUILDER_IMAGE=$BaseImage" -f docker/windows.Dockerfile -t $Image .
    if ($LASTEXITCODE -ne 0) {
        throw "docker build falló con código $LASTEXITCODE."
    }

    $dist = Join-Path $root "dist"
    New-Item -ItemType Directory -Force -Path $dist | Out-Null

    # libsqlite3-sys enlaza "-lcrypto" al cross-compilar (host Linux, target
    # Windows), así que creamos el alias libcrypto.a dentro del contenedor.
    # En el build nativo usa "-llibcrypto" y encuentra liblibcrypto.a.
    $buildCmd = @'
mkdir -p /tmp/openssl-lib
ln -sf /openssl-mingw/lib/liblibcrypto.a /tmp/openssl-lib/libcrypto.a
ln -sf /openssl-mingw/lib/liblibssl.a /tmp/openssl-lib/libssl.a
cargo rustc -p estudiar-app --release --locked --target x86_64-pc-windows-gnu -- -C link-arg=-ladvapi32 -C link-arg=-lcrypt32 -C link-arg=-lgdi32 -C link-arg=-lbcrypt -C link-arg=-lws2_32
cp /app/target-windows/x86_64-pc-windows-gnu/release/estudiar.exe /dist/estudiar.exe
'@

    Write-Host "Compilando para Windows (x86_64-pc-windows-gnu) ..." -ForegroundColor Cyan
    docker run --rm `
        -v "${root}:/app" `
        -v "estudiar-cargo-registry:/usr/local/cargo/registry" `
        -v "estudiar-cargo-git:/usr/local/cargo/git" `
        -v "estudiar-target-windows:/app/target-windows" `
        -v "${root}\dist:/dist" `
        -v "${root}\vendor\openssl-mingw:/openssl-mingw:ro" `
        -w /app `
        -e "CARGO_TARGET_DIR=/app/target-windows" `
        -e "OPENSSL_LIB_DIR=/tmp/openssl-lib" `
        -e "OPENSSL_INCLUDE_DIR=/openssl-mingw/include" `
        -e "CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc" `
        -e "AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar" `
        -e "CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc" `
        $Image sh -c $buildCmd
    if ($LASTEXITCODE -ne 0) {
        throw "La compilación falló con código $LASTEXITCODE."
    }

    $exe = Join-Path $dist "estudiar.exe"
    if (-not (Test-Path $exe)) {
        throw "No se generó dist\estudiar.exe."
    }
    Write-Host "Listo: dist\estudiar.exe" -ForegroundColor Green
} finally {
    Pop-Location
}
