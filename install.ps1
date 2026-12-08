[CmdletBinding()]
param(
    [switch]$Uninstall,
    [switch]$NoAutostart,
    [switch]$NoLaunch
)

$ErrorActionPreference = "Stop"

$installDir = Join-Path $env:LOCALAPPDATA "Printshot"
$destExe = Join-Path $installDir "printshot.exe"
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$valueName = "Printshot"
$shortcutPath = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Printshot.lnk"

function Stop-RunningPrintshot {
    $procs = Get-Process -Name "printshot" -ErrorAction SilentlyContinue
    if ($procs) {
        Write-Host "Deteniendo instancias previas de Printshot..."
        $procs | Stop-Process -Force
        Start-Sleep -Milliseconds 400
    }
}

if ($Uninstall) {
    Stop-RunningPrintshot

    if (Test-Path $runKey) {
        $existing = Get-ItemProperty -Path $runKey -Name $valueName -ErrorAction SilentlyContinue
        if ($null -ne $existing) {
            Remove-ItemProperty -Path $runKey -Name $valueName
            Write-Host "Inicio automatico con Windows eliminado."
        }
    }

    if (Test-Path $shortcutPath) {
        Remove-Item $shortcutPath -Force
        Write-Host "Acceso directo del Menu Inicio eliminado."
    }

    if (Test-Path $installDir) {
        Remove-Item $installDir -Recurse -Force
        Write-Host "Carpeta $installDir eliminada."
    }

    Write-Host "Printshot desinstalado correctamente."
    exit 0
}

$scriptDir = $PSScriptRoot
if (-not $scriptDir) {
    $scriptDir = (Get-Location).Path
}

$cargoToml = Join-Path $scriptDir "Cargo.toml"
$adjacentExe = Join-Path $scriptDir "printshot.exe"
$releaseAssetExe = Join-Path $scriptDir "printshot-windows-x64.exe"
$sourceExe = $null

if (Test-Path $cargoToml) {
    Write-Host "Compilando Printshot en modo release..."
    Push-Location $scriptDir
    try {
        & cargo build --release
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release fallo con codigo $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
    $sourceExe = Join-Path $scriptDir "target\release\printshot.exe"
} elseif (Test-Path $adjacentExe) {
    $sourceExe = $adjacentExe
} elseif (Test-Path $releaseAssetExe) {
    $sourceExe = $releaseAssetExe
}

if (-not $sourceExe -or -not (Test-Path $sourceExe)) {
    throw "No se encontro printshot.exe. Ejecuta este script desde el repositorio o desde el ZIP de la release."
}

Stop-RunningPrintshot

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Copy-Item -Path $sourceExe -Destination $destExe -Force
Write-Host "Instalado en: $destExe"

$wsh = New-Object -ComObject WScript.Shell
$shortcut = $wsh.CreateShortcut($shortcutPath)
$shortcut.TargetPath = $destExe
$shortcut.WorkingDirectory = $installDir
$shortcut.Description = "Printshot - Capturas de pantalla (F1 capturar, F3 pegar)"
$shortcut.Save()
Write-Host "Acceso directo creado en el Menu Inicio."

if (-not $NoAutostart) {
    if (-not (Test-Path $runKey)) {
        New-Item -Path $runKey -Force | Out-Null
    }
    Set-ItemProperty -Path $runKey -Name $valueName -Value "`"$destExe`""
    Write-Host "Inicio automatico con Windows activado (HKCU\...\Run)."
}

if (-not $NoLaunch) {
    Start-Process -FilePath $destExe -WorkingDirectory $installDir
    Write-Host "Printshot iniciado en segundo plano (bandeja del sistema). Usa F1 para capturar y F3 para pegar."
}
