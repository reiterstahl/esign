# Prueba la instalación desde un canal local y la descarga desde el canal público configurado.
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
$preferencia = Join-Path $perfil 'actualizaciones.json'

New-Item -ItemType Directory -Path $pruebas -Force | Out-Null
function Comprobar-Menu($momento) {
    $comando = '"{0}" "%1"' -f [IO.Path]::GetFullPath($exe)
    $clases = 'HKCU:\Software\Classes'
    foreach ($clave in 'SystemFileAssociations\.pdf\shell\eSign.Firmar\command', 'eSign.PDF\shell\open\command') {
        $valor = (Get-ItemProperty -LiteralPath (Join-Path $clases $clave) -ErrorAction SilentlyContinue).'(default)'
        if ($valor -ine $comando) { throw "Falta «Firmar con eSign» $momento ($clave = $valor)." }
    }
    if ((Get-Item -LiteralPath (Join-Path $clases '.pdf\OpenWithProgids')).GetValueNames() -notcontains 'eSign.PDF') {
        throw "Falta eSign en «Abrir con» $momento."
    }
    Write-Output "«Firmar con eSign» y «Abrir con» quedaron registrados $momento."
}

Copy-Item -LiteralPath (Join-Path $raiz 'dist/eSign') -Destination $aplicacion -Recurse
$distribucion = Join-Path $aplicacion '_internal/distribucion.json'
$canalPublico = (Get-Content -LiteralPath $distribucion -Raw | ConvertFrom-Json).actualizaciones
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
Comprobar-Menu 'al instalar'

New-Item -ItemType Directory -Path $perfil -Force | Out-Null
Set-Content -LiteralPath $aviso -Value '{"version":1,"nombre":"Prueba local"}' -Encoding utf8
$huellaAviso = (Get-FileHash -LiteralPath $aviso).Hash

$proceso = Start-Process -FilePath $exe -ArgumentList '--comprobar-actualizaciones' -PassThru -Wait
if ($proceso.ExitCode -ne 0) { throw "eSign no indicó que estaba al día ($($proceso.ExitCode))." }

Crear-Version '1.0.1' $canal
Set-Content -LiteralPath $preferencia -Value '{"automaticas":false}' -Encoding ascii
$proceso = Start-Process -FilePath $exe -ArgumentList '--consultar-actualizaciones' -PassThru -Wait
if ($proceso.ExitCode -ne 5) { throw 'Acerca de debe detectar la actualización con las automáticas desactivadas.' }
$proceso = Start-Process -FilePath $exe -ArgumentList '--comprobar-actualizaciones' -PassThru -Wait
if ($proceso.ExitCode -ne 5 -or (Test-Path (Join-Path $instalado 'packages/Reiterstahl.eSign-1.0.1-full.nupkg'))) {
    throw 'Se descargó una actualización con las automáticas desactivadas.'
}
# «Descargar e instalar» en Acerca de descarga aunque las automáticas estén desactivadas, y la versión descargada se
# ofrece para instalar.
$proceso = Start-Process -FilePath $exe -ArgumentList '--descargar-actualizacion' -PassThru -Wait
if ($proceso.ExitCode -ne 2) { throw "La descarga pedida no bajó la actualización ($($proceso.ExitCode))." }
$proceso = Start-Process -FilePath $exe -ArgumentList '--consultar-actualizaciones' -PassThru -Wait
if ($proceso.ExitCode -ne 2) { throw "Acerca de no ofreció instalar la actualización descargada ($($proceso.ExitCode))." }
Set-Content -LiteralPath $preferencia -Value '{"automaticas":true}' -Encoding ascii
$proceso = Start-Process -FilePath $exe -ArgumentList '--comprobar-actualizaciones' -PassThru -Wait
if ($proceso.ExitCode -ne 2) { throw "eSign no descargó la actualización ($($proceso.ExitCode))." }
if (Test-Path -LiteralPath (Join-Path $perfil 'actualizacion-avance.json')) {
    throw 'Quedó el archivo de avance después de terminar la descarga.'
}
$proceso = Start-Process -FilePath $exe -ArgumentList '--comprobar-actualizaciones' -PassThru -Wait
if ($proceso.ExitCode -ne 2) { throw "eSign no reconoció la actualización descargada ($($proceso.ExitCode))." }
$version = (Get-Content -LiteralPath $configuracion -Raw | ConvertFrom-Json).version
if ($version -ne '1.0.0') { throw 'La descarga reemplazó la versión antes de volver a abrir la app.' }

Start-Process -FilePath $exe
$limite = (Get-Date).AddSeconds(45)
$actualizado = $false
while ((Get-Date) -lt $limite) {
    try {
        $version = (Get-Content -LiteralPath $configuracion -Raw | ConvertFrom-Json).version
    } catch {
        # Velopack mueve el directorio actual mientras instala la versión siguiente.
        $version = $null
    }
    if ($version -eq '1.0.1') {
        if ((Get-FileHash -LiteralPath $aviso).Hash -ne $huellaAviso) {
            throw 'La actualización cambió el archivo del aviso personal.'
        }
        Write-Output 'eSign descargó la actualización y la aplicó al volver a abrirse.'
        $actualizado = $true
        break
    }
    Start-Sleep -Seconds 1
}
if (!$actualizado) { throw 'No se aplicó la actualización en el siguiente arranque.' }

# Velopack termina de aplicar y relanza la ventana de 1.0.1 por su cuenta. Se espera al actualizador y se cierra
# la ventana para que no interrumpan la prueba siguiente.
function Procesos-Instalados {
    Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($instalado, 'OrdinalIgnoreCase') }
}
$limite = (Get-Date).AddSeconds(60)
while ((Procesos-Instalados | Where-Object Name -eq 'Update') -and (Get-Date) -lt $limite) { Start-Sleep -Seconds 1 }
Procesos-Instalados | ForEach-Object {
    Write-Host "Cerrando $($_.Name) ($($_.Id)) antes de probar el canal público."
    Stop-Process -Id $_.Id -Force
    $_.WaitForExit()
}
Comprobar-Menu 'después de actualizar'

# Con eSign abierto, el arranque que lanza el Explorador debe pasarle el PDF a esa ventana y terminar. Si no lo
# logra, muestra un aviso modal y no termina: el límite de tiempo lo detecta.
$clave = Join-Path $perfil 'instancia.clave'
Remove-Item -LiteralPath $clave -Force -ErrorAction SilentlyContinue
$ventana = Start-Process -FilePath $exe -PassThru
$limite = (Get-Date).AddSeconds(60)
while (!(Test-Path -LiteralPath $clave) -and (Get-Date) -lt $limite) { Start-Sleep -Milliseconds 500 }
if (!(Test-Path -LiteralPath $clave)) { throw 'La ventana de eSign no abrió el canal para recibir PDF.' }
$segundo = Start-Process -FilePath $exe -ArgumentList ('"{0}"' -f (Join-Path $pruebas 'recibido.pdf')) -PassThru
if (!$segundo.WaitForExit(30000)) {
    $segundo.Kill()
    throw 'El segundo arranque no pudo pasarle el PDF a la ventana abierta.'
}
if ($segundo.ExitCode -ne 0 -or $ventana.HasExited) {
    throw "El segundo arranque terminó con $($segundo.ExitCode) o cerró la ventana abierta."
}
Write-Output 'El segundo arranque le pasó el PDF a la ventana abierta.'
Procesos-Instalados | ForEach-Object { Stop-Process -Id $_.Id -Force; $_.WaitForExit() }

# La ventana instalada tiene que mostrar la interfaz aunque otro programa tenga el puerto fijo de pywebview.
Get-Process -Name msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
$lectura = & (Join-Path $PSScriptRoot 'leer-ventana.ps1') -Ejecutable $exe -OcuparPuerto
$lectura | Format-List | Out-String -Width 400 | Write-Host
if (!$lectura.Cargada) { throw 'La ventana instalada no mostro la interfaz con el puerto 42001 ocupado.' }
if ($lectura.Puertos) { throw "eSign no debe escuchar en ningun puerto ($($lectura.Puertos -join ', '))." }
Write-Output 'La ventana instalada carga la interfaz desde el disco, sin abrir puertos.'

if ($canalPublico -match '^https?://') {
    $manifiesto = Join-Path $pruebas 'releases-publico.json'
    Invoke-WebRequest -UseBasicParsing -Uri ($canalPublico.TrimEnd('/') + '/releases.win.json') -OutFile $manifiesto
    $publicado = (Get-Content -LiteralPath $manifiesto -Raw | ConvertFrom-Json).Assets | Where-Object {
        $_.PackageId -eq 'Reiterstahl.eSign' -and $_.Type -eq 'Full'
    } | Select-Object -First 1
    if (!$publicado) { throw 'El canal público debe ofrecer un paquete completo de eSign.' }

    $config = Get-Content -LiteralPath $configuracion -Raw | ConvertFrom-Json
    $config.actualizaciones = $canalPublico
    $config | ConvertTo-Json -Compress | Set-Content -LiteralPath $configuracion -Encoding utf8

    $manifiestoFirmado = $canalPublico.TrimEnd('/') + '/releases.win.json.sigstore.json'
    $tieneFirma = $true
    try {
        Invoke-WebRequest -UseBasicParsing -Uri $manifiestoFirmado | Out-Null
    } catch {
        if ($null -eq $_.Exception.Response -or [int]$_.Exception.Response.StatusCode -ne 404) { throw }
        $tieneFirma = $false
    }
    $limite = (Get-Date).AddSeconds(20)
    do {
        $proceso = Start-Process -FilePath $exe -ArgumentList '--comprobar-actualizaciones' -PassThru -Wait
        if ($proceso.ExitCode -ne 4) { break }
        Start-Sleep -Seconds 1
    } while ((Get-Date) -lt $limite)
    if (!$tieneFirma) {
        if ($proceso.ExitCode -ne 1 -or (Test-Path (Join-Path (Join-Path $instalado 'packages') $publicado.FileName))) {
            throw 'Se aceptó una actualización pública sin firma.'
        }
        Write-Output 'eSign rechazó la versión pública sin firma.'
        return
    }
    if ($proceso.ExitCode -ne 2) {
        $registro = Join-Path $perfil 'actualizaciones.log'
        Get-ChildItem -LiteralPath $perfil -Force -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "perfil: $($_.Name)" }
        if (Test-Path -LiteralPath $registro) { Get-Content -LiteralPath $registro -Encoding utf8 | ForEach-Object { Write-Host "registro: $_" } }
        throw "eSign no descargó el paquete publicado en GitHub ($($proceso.ExitCode))."
    }
    $paquete = Join-Path (Join-Path $instalado 'packages') $publicado.FileName
    if ((Get-FileHash -LiteralPath $paquete).Hash -ne $publicado.SHA256) {
        throw 'La descarga no coincide con el paquete anunciado por GitHub.'
    }
    Write-Output "eSign descargó y verificó la versión pública $($publicado.Version) por HTTPS."
}
