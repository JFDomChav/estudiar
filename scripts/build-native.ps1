# Compila Estudiar de forma nativa en Windows.
#
#   powershell -ExecutionPolicy Bypass -File scripts/build-native.ps1
#
# Usa el toolchain GNU que ya está instalado (rustc x86_64-pc-windows-gnu) y un
# gcc de MinGW-w64 que tenga libgcc_eh.a. SQLCipher exige OpenSSL en Windows: se
# enlazan las bibliotecas estáticas de vendor\openssl-mingw, así que no hace
# falta instalar OpenSSL en el sistema.
#
# El binario queda en target\release\estudiar.exe y se copia a dist\estudiar.exe.
param(
    [switch]$NoCopy,
    [string]$Mingw
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

function Resolve-MingwGcc {
    param([string]$Preferred)

    $candidates = @()
    if ($Preferred) { $candidates += $Preferred }
    if ($env:ESTUDIAR_MINGW) { $candidates += $env:ESTUDIAR_MINGW }
    $candidates += "C:\mingw64"

    $gccOnPath = Get-Command gcc -ErrorAction SilentlyContinue
    if ($gccOnPath) {
        $candidates += (Split-Path -Parent (Split-Path -Parent $gccOnPath.Source))
    }

    foreach ($dir in $candidates) {
        if (-not $dir -or -not (Test-Path $dir)) { continue }
        foreach ($name in @("x86_64-w64-mingw32-gcc.exe", "gcc.exe")) {
            $gcc = Join-Path $dir "bin\$name"
            if (-not (Test-Path $gcc)) { continue }
            $libgccEh = (& $gcc "-print-file-name=libgcc_eh.a" 2>$null)
            if ($libgccEh -and (Test-Path $libgccEh)) { return $gcc }
        }
    }
    return $null
}

Push-Location $root
try {
    foreach ($tool in @("cargo", "rustc")) {
        if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
            throw "Falta '$tool' en PATH. Instala el toolchain GNU de Rust."
        }
    }

    $hostTriple = (& rustc -vV |
        Select-String '^host:' |
        ForEach-Object { $_.Line.Split(':')[1].Trim() })
    if ($hostTriple -notlike '*windows*') {
        throw "El toolchain activo no es de Windows ($hostTriple)."
    }

    $mingwGcc = Resolve-MingwGcc -Preferred $Mingw
    if (-not $mingwGcc) {
        throw "No se encontró un gcc de MinGW-w64 con libgcc_eh.a. Indica su carpeta con -Mingw C:\ruta\a\mingw64."
    }
    $mingwBin = Split-Path -Parent $mingwGcc
    $mingwAr = Join-Path $mingwBin "x86_64-w64-mingw32-ar.exe"
    if (-not (Test-Path $mingwAr)) { $mingwAr = Join-Path $mingwBin "ar.exe" }

    $openssl = Join-Path $root "vendor\openssl-mingw"
    $libDir = Join-Path $openssl "lib"
    $incDir = Join-Path $openssl "include"
    if (-not (Test-Path (Join-Path $libDir "liblibcrypto.a")) -or
        -not (Test-Path (Join-Path $incDir "openssl\evp.h"))) {
        throw "Faltan las bibliotecas de OpenSSL en vendor\openssl-mingw (lib\liblibcrypto.a e include\openssl)."
    }

    $running = Get-Process -Name estudiar -ErrorAction SilentlyContinue
    if ($running) {
        throw "Estudiar está en ejecución (PID $($running.Id -join ', ')). Ciérralo antes de recompilar."
    }

    $env:OPENSSL_LIB_DIR = $libDir
    $env:OPENSSL_INCLUDE_DIR = $incDir
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $mingwGcc
    $env:CC_x86_64_pc_windows_gnu = $mingwGcc
    if (Test-Path $mingwAr) {
        $env:AR_x86_64_pc_windows_gnu = $mingwAr
    }

    # libcrypto se enlaza estática y usa APIs de Windows. Hay que pasar estas
    # librerías DESPUÉS del archivo .a (link-arg las coloca al final); si se
    # pasan antes, el enlazador no resuelve los símbolos.
    $linkArgs = @(
        "-C", "link-arg=-ladvapi32",
        "-C", "link-arg=-lcrypt32",
        "-C", "link-arg=-lgdi32",
        "-C", "link-arg=-lbcrypt",
        "-C", "link-arg=-lws2_32"
    )

    Write-Host "Compilando con $hostTriple (gcc: $mingwGcc) ..." -ForegroundColor Cyan
    & cargo rustc -p estudiar-app --release --locked --bin estudiar -- @linkArgs
    if ($LASTEXITCODE -ne 0) {
        throw "cargo rustc falló con código $LASTEXITCODE."
    }

    $exe = Join-Path $root "target\release\estudiar.exe"
    if (-not (Test-Path $exe)) {
        throw "No se generó $exe."
    }

    if ($NoCopy) {
        Write-Host "Listo: target\release\estudiar.exe" -ForegroundColor Green
    } else {
        $dist = Join-Path $root "dist"
        New-Item -ItemType Directory -Force -Path $dist | Out-Null
        Copy-Item $exe (Join-Path $dist "estudiar.exe") -Force
        Write-Host "Listo: dist\estudiar.exe" -ForegroundColor Green
    }
} finally {
    Pop-Location
}
