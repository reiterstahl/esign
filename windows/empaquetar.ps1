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
    # Versiones y hashes fijos: pip rechaza cualquier paquete que no coincida con el lockfile.
    & $python -m pip install --disable-pip-version-check --require-hashes -r requirements-empaquetar.txt
    if ($LASTEXITCODE -ne 0) { throw 'No se pudieron instalar las dependencias.' }

    # El arranque precompilado de PyInstaller es idéntico en miles de programas, incluido malware, y pesa en las
    # detecciones automáticas de los antivirus (por ejemplo Bearfoos.A!ml). Se compila acá desde el código fuente,
    # con el hash del código fuente que trae el lockfile.
    $pyinstaller = [regex]::Match((Get-Content -LiteralPath requirements-empaquetar.txt -Raw),
        '(?ims)^pyinstaller==6\.22\.3\b.*?(?=^\S|\z)').Value
    if (!$pyinstaller) { throw 'requirements-empaquetar.txt no fija PyInstaller 6.22.3.' }
    $requisito = Join-Path $env:TEMP 'esign-pyinstaller.txt'
    Set-Content -LiteralPath $requisito -Value $pyinstaller -Encoding ascii
    $env:PYINSTALLER_COMPILE_BOOTLOADER = '1'
    try {
        & $python -m pip install --disable-pip-version-check --require-hashes --force-reinstall --no-deps --no-cache-dir `
            --no-binary=PyInstaller -r $requisito
        if ($LASTEXITCODE -ne 0) { throw 'No se pudo compilar el arranque de PyInstaller. Hace falta el compilador de C++ de Visual Studio.' }
    } finally {
        Remove-Item Env:PYINSTALLER_COMPILE_BOOTLOADER
        Remove-Item -LiteralPath $requisito -ErrorAction SilentlyContinue
    }
    $arranque = & $python -c "import pathlib, PyInstaller; print(pathlib.Path(PyInstaller.__file__).parent / 'bootloader' / 'Windows-64bit-intel' / 'runw.exe')"
    $huellaArranque = (Get-FileHash -LiteralPath $arranque).Hash
    # Huella del runw.exe que trae la rueda oficial de PyInstaller 6.22.3.
    if ($huellaArranque -eq '2291F269C3A3804FDE1079462239E09A8B32FFFBEEAA8F628A531FAF5BE77D41') {
        throw 'Quedó instalado el arranque precompilado de PyInstaller.'
    }
    Write-Output "Arranque de PyInstaller compilado en este equipo: $huellaArranque"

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
