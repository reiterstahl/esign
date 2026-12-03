# Prueba con dos versiones ficticias y un canal local. No usa credenciales ni publica paquetes.
$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot
$pruebas = Join-Path $env:RUNNER_TEMP 'eSign-actualizacion'
$aplicacion = Join-Path $pruebas 'eSign'
$canal = Join-Path $pruebas 'canal'
$primera = Join-Path $pruebas 'primera'
$instalado = Join-Path $env:LOCALAPPDATA 'Reiterstahl.eSign'
$vpk = Join-Path $raiz 'build/herramientas/vpk.exe'
$exe = Join-Path $instalado 'current/eSign.exe'
$configuracion = Join-Path $instalado 'current/_internal/distribucion.json'
$perfil = Join-Path $env:LOCALAPPDATA 'eSign'
$aviso = Join-Path $perfil 'aviso-personal.json'

New-Item -ItemType Directory -Path $pruebas -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $raiz 'dist/eSign') -Destination $aplicacion -Recurse
function Crear-Version($version, $salida) {
    @{ version = $version; actualizaciones = $canal } | ConvertTo-Json -Compress |
        Set-Content -LiteralPath (Join-Path $aplicacion '_internal/distribucion.json') -Encoding utf8
    & $vpk pack --packId Reiterstahl.eSign --packTitle 'eSign' --packVersion $version --packDir $aplicacion `
        --mainExe eSign.exe --runtime win10-x64 --outputDir $salida
    if ($LASTEXITCODE -ne 0) { throw "No se pudo preparar la versión de prueba $version." }
}

Crear-Version '1.0.0' $primera
New-Item -ItemType Directory -Path $canal -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $primera 'releases.win.json'), (Join-Path $primera 'Reiterstahl.eSign-1.0.0-full.nupkg') `
    -Destination $canal
$setup = Join-Path $primera 'Reiterstahl.eSign-win-Setup.exe'
$proceso = Start-Process -FilePath $setup -ArgumentList '--silent' -PassThru -Wait
if ($proceso.ExitCode -ne 0 -or !(Test-Path -LiteralPath $exe)) {
    throw "Falló la instalación de la primera versión ($($proceso.ExitCode))."
}

New-Item -ItemType Directory -Path $perfil -Force | Out-Null
Set-Content -LiteralPath $aviso -Value '{"version":1,"nombre":"Prueba local"}' -Encoding utf8
$huellaAviso = (Get-FileHash -LiteralPath $aviso).Hash

$proceso = Start-Process -FilePath $exe -ArgumentList '--comprobar-actualizaciones' -PassThru -Wait
if ($proceso.ExitCode -ne 0) { throw "eSign no indicó que estaba al día ($($proceso.ExitCode))." }

Crear-Version '1.0.1' $canal
$proceso = Start-Process -FilePath $exe -ArgumentList '--comprobar-actualizaciones' -PassThru -Wait
if ($proceso.ExitCode -ne 2) { throw "eSign no descargó la actualización ($($proceso.ExitCode))." }
$proceso = Start-Process -FilePath $exe -ArgumentList '--comprobar-actualizaciones' -PassThru -Wait
if ($proceso.ExitCode -ne 2) { throw "eSign no reconoció la actualización descargada ($($proceso.ExitCode))." }
$version = (Get-Content -LiteralPath $configuracion -Raw | ConvertFrom-Json).version
if ($version -ne '1.0.0') { throw 'La descarga reemplazó la versión antes de volver a abrir la app.' }

Start-Process -FilePath $exe
$limite = (Get-Date).AddSeconds(45)
while ((Get-Date) -lt $limite) {
    if (Test-Path -LiteralPath $configuracion) {
        $version = (Get-Content -LiteralPath $configuracion -Raw | ConvertFrom-Json).version
        if ($version -eq '1.0.1') {
            if ((Get-FileHash -LiteralPath $aviso).Hash -ne $huellaAviso) {
                throw 'La actualización cambió el archivo del aviso personal.'
            }
            Write-Output 'eSign descargó la actualización y la aplicó al volver a abrirse.'
            exit 0
        }
    }
    Start-Sleep -Seconds 1
}
throw 'No se aplicó la actualización en el siguiente arranque.'
