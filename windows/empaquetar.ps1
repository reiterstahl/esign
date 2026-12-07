param(
    [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+$')][string]$Version,
    [string]$OrigenActualizaciones = $env:ESIGN_UPDATE_SOURCE
)

$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot
Push-Location $raiz
try {
    if (!$Version) { $Version = (Get-Content -LiteralPath VERSION -Raw).Trim() }
    if ($Version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') { throw 'VERSION debe tener el formato X.Y.Z.' }
    $python = Join-Path $raiz '.venv/Scripts/python.exe'
    & $python -m pip install --disable-pip-version-check -r requirements.txt 'PyInstaller==6.22.3'
    if ($LASTEXITCODE -ne 0) { throw 'No se pudieron instalar las dependencias.' }

    $certificado = Join-Path $raiz 'certificados/raiz-nacional-cr.pem'
    $web = Join-Path $raiz 'web'
    $datos = Join-Path $raiz 'datos'
    $icono = Join-Path $raiz 'windows/firma.ico'
    $distribucion = Join-Path $raiz 'build/windows/distribucion.json'
    New-Item -ItemType Directory -Path (Split-Path $distribucion) -Force | Out-Null
    @{ version = $Version; actualizaciones = $OrigenActualizaciones } |
        ConvertTo-Json -Compress | Set-Content -LiteralPath $distribucion -Encoding utf8
    $opciones = @(
        '--noconfirm', '--windowed', '--onedir', '--name', 'eSign'
        '--distpath', 'dist', '--workpath', 'build/windows', '--specpath', 'build/windows'
        '--add-data', "${certificado}:certificados"
        '--add-data', "${datos}:datos"
        '--add-data', "${web}:web", '--add-data', "${distribucion}:.", '--icon', $icono
        '--collect-all', 'pypdfium2_raw', '--collect-data', 'pyhanko', '--collect-data', 'sigstore', '--collect-data', 'tzdata'
        '--copy-metadata', 'pypdfium2', '--copy-metadata', 'Pillow', '--copy-metadata', 'pyHanko'
        'inicio_firma.py'
    )
    & $python -m PyInstaller @opciones
    if ($LASTEXITCODE -ne 0) { throw 'No se pudo generar eSign.exe.' }

    Copy-Item -LiteralPath 'LICENSE' -Destination 'dist/eSign/LICENSE.txt'
    Compress-Archive -Path 'dist/eSign' -DestinationPath 'dist/eSign-Windows.zip' -Force
    Write-Output (Join-Path $raiz 'dist/eSign-Windows.zip')
} finally {
    Pop-Location
}
