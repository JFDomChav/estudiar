# Arranca Estudiar en Windows.
#
#   powershell -ExecutionPolicy Bypass -File scripts/start.ps1
#   powershell -ExecutionPolicy Bypass -File scripts/start.ps1 -Port 8080
#   powershell -ExecutionPolicy Bypass -File scripts/start.ps1 -Cli
#   powershell -ExecutionPolicy Bypass -File scripts/start.ps1 -NoBrowser
#   powershell -ExecutionPolicy Bypass -File scripts/start.ps1 -Address 0.0.0.0
#
# Usa dist\estudiar.exe si existe; si no, target\release\estudiar.exe. Si el
# puerto ya está escuchando, solo abre el navegador y no lanza otra copia.
param(
    [switch]$Cli,
    [switch]$NoBrowser,
    [string]$Port,
    [string]$Address = "",
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$ExtraArgs
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

Push-Location $root
try {
    # Si hay copia en dist\ y en target\, usa la más reciente.
    $exe = @(
        (Join-Path $root "dist\estudiar.exe"),
        (Join-Path $root "target\release\estudiar.exe")
    ) | Where-Object { Test-Path $_ } |
        Sort-Object { (Get-Item $_).LastWriteTime } -Descending |
        Select-Object -First 1

    if (-not $exe) {
        throw "No hay binario. Ejecuta antes: powershell -ExecutionPolicy Bypass -File scripts/build-native.ps1"
    }

    if (-not $Port) {
        $Port = if ($env:ESTUDIAR_PORT) { $env:ESTUDIAR_PORT } else { "7373" }
    }

    if (-not $Cli -and $Port -ne "0") {
        $listening = Get-NetTCPConnection -LocalPort ([int]$Port) -State Listen -ErrorAction SilentlyContinue
        if ($listening) {
            $url = "http://127.0.0.1:$Port"
            Write-Host "Estudiar ya está escuchando en $url; abro el navegador." -ForegroundColor Yellow
            if (-not $NoBrowser) { Start-Process $url }
            return
        }
    }

    $arguments = @()
    if ($Cli) { $arguments += "--cli" }
    if ($NoBrowser) { $arguments += "--no-browser" }
    $arguments += @("--port", $Port)
    if ($Address) { $arguments += @("--host", $Address) }
    if ($ExtraArgs) { $arguments += $ExtraArgs }

    Write-Host "Iniciando $exe" -ForegroundColor Cyan
    & $exe @arguments
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
