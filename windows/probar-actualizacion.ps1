# Prueba en un Windows limpio lo que le va a pasar a quien tiene eSign instalado: parte de la versión publicada en Python,
# se actualiza a la versión en Rust, y esa versión se actualiza a la siguiente, abre su ventana y se desinstala.
param(
    [string]$Aplicacion = 'dist/eSign',
    [string]$Capturas = 'dist/capturas',
    [string]$EjecutablePruebas = (Join-Path $env:RUNNER_TEMP 'esign-pruebas.exe')
)

$ErrorActionPreference = 'Stop'
$EjecutablePruebas = (Resolve-Path -LiteralPath $EjecutablePruebas).Path
$raiz = Split-Path -Parent $PSScriptRoot
$pruebas = Join-Path $env:RUNNER_TEMP 'eSign-actualizacion'
$canal = Join-Path $pruebas 'canal'
$instalado = Join-Path $env:LOCALAPPDATA 'Reiterstahl.eSign'
$actual = Join-Path $instalado 'current'
$exe = Join-Path $actual 'eSign.exe'
$perfil = Join-Path $env:LOCALAPPDATA 'eSign'
$vpk = Join-Path $raiz 'build/herramientas/vpk.exe'
$clases = 'HKCU:\Software\Classes'
$verbo = "$clases\SystemFileAssociations\.pdf\shell\eSign.Firmar\command"
$partes = (Get-Content -LiteralPath (Join-Path $raiz 'VERSION') -Raw).Trim().Split('.')
# Más altas que cualquier publicada, para que el canal público no ofrezca nada durante la prueba.
$primera, $segunda = "$([int]$partes[0] + 1).0.0", "$([int]$partes[0] + 1).0.1"
New-Item -ItemType Directory -Path $canal, $perfil, $Capturas -Force | Out-Null
$Aplicacion = (Resolve-Path -LiteralPath $Aplicacion).Path
$Capturas = (Resolve-Path -LiteralPath $Capturas).Path

function Procesos {
    Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($instalado, 'OrdinalIgnoreCase') }
}
function Cerrar-Todo {
    $limite = (Get-Date).AddSeconds(60)
    while ((Procesos | Where-Object Name -eq 'Update') -and (Get-Date) -lt $limite) { Start-Sleep -Milliseconds 500 }
    Procesos | ForEach-Object { Stop-Process -Id $_.Id -Force; $_.WaitForExit() }
}
function Orden($argumento, $esperado, $que) {
    $proceso = Start-Process -FilePath $exe -ArgumentList $argumento -PassThru -Wait
    if ($proceso.ExitCode -ne $esperado) {
        $registro = Join-Path $perfil 'actualizaciones.log'
        if (Test-Path -LiteralPath $registro) { Get-Content -LiteralPath $registro -Encoding utf8 | ForEach-Object { Write-Host "registro: $_" } }
        throw "$que ($argumento terminó con $($proceso.ExitCode) y se esperaba $esperado)."
    }
    Write-Output "OK: $que."
}
function Empaquetar($version) {
    # El canal de verdad anuncia una sola versión.
    Get-ChildItem -LiteralPath $canal | Remove-Item -Recurse -Force
    & $vpk pack --packId Reiterstahl.eSign --packTitle eSign --packVersion $version --packDir $Aplicacion --mainExe eSign.exe `
        --runtime win10-x64 --icon windows/firma.ico --outputDir $canal
    if ($LASTEXITCODE -ne 0) { throw "No se pudo empaquetar la $version." }
}
function Version { ([xml](Get-Content -LiteralPath (Join-Path $actual 'sq.version') -Raw -ErrorAction Stop)).package.metadata.version }
function Esperar-Version($version) {
    $limite = (Get-Date).AddSeconds(90)
    while ((Get-Date) -lt $limite) {
        # Mientras Velopack cambia la carpeta, el archivo no está.
        try { if ((Version) -eq $version) { return } } catch { }
        Start-Sleep -Milliseconds 500
    }
    throw "No se instaló la $version."
}
function Comprobar-Menu($momento) {
    $comando = '"{0}" "%1"' -f $exe
    foreach ($clave in $verbo, "$clases\eSign.PDF\shell\open\command", "$clases\Applications\eSign.exe\shell\open\command") {
        $valor = (Get-ItemProperty -LiteralPath $clave -ErrorAction SilentlyContinue).'(default)'
        if ($valor -ine $comando) { throw "Falta el clic derecho $momento ($clave = $valor)." }
    }
    if ((Get-Item -LiteralPath "$clases\.pdf\OpenWithProgids").GetValueNames() -notcontains 'eSign.PDF') { throw "Falta «Abrir con» $momento." }
    Write-Output "OK: clic derecho y «Abrir con» $momento."
}
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace eSign -Name Marco -MemberDefinition '[StructLayout(LayoutKind.Sequential)] public struct Zona { public int Izquierda, Arriba, Derecha, Abajo; }
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr ventana, out Zona zona);'
function Abrir-Ventana($nombre, $argumentos) {
    $reloj = [Diagnostics.Stopwatch]::StartNew()
    $proceso = if ($argumentos) { Start-Process -FilePath $exe -ArgumentList $argumentos -PassThru } else { Start-Process -FilePath $exe -PassThru }
    while ($reloj.Elapsed.TotalSeconds -lt 40 -and !$proceso.HasExited) {
        $proceso.Refresh()
        if ($proceso.MainWindowHandle -ne 0) { break }
        Start-Sleep -Milliseconds 5
    }
    $tiempo = $reloj.ElapsedMilliseconds
    if ($proceso.HasExited -or $proceso.MainWindowHandle -eq 0) { throw "La ventana no abrió ($nombre)." }
    Start-Sleep -Seconds 3
    $libre = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
    $marco = New-Object eSign.Marco+Zona
    if (![eSign.Marco]::GetWindowRect($proceso.MainWindowHandle, [ref]$marco)) { throw 'No se pudo medir la ventana.' }
    if ($marco.Izquierda -lt $libre.Left -or $marco.Arriba -lt $libre.Top -or $marco.Derecha -gt $libre.Right -or $marco.Abajo -gt $libre.Bottom) {
        throw "La ventana se sale del monitor ($($marco.Izquierda), $($marco.Arriba), $($marco.Derecha), $($marco.Abajo) en $libre)."
    }
    $zona = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $foto = New-Object Drawing.Bitmap $zona.Width, $zona.Height
    $lienzo = [Drawing.Graphics]::FromImage($foto)
    $lienzo.CopyFromScreen($zona.Location, [Drawing.Point]::Empty, $zona.Size)
    $foto.Save((Join-Path $Capturas "$nombre.png"))
    $lienzo.Dispose(); $foto.Dispose()
    Write-Host "OK: la ventana abrió en $tiempo ms ($nombre)."
    return $proceso
}

# 1. La versión publicada en Python. Su instalador pide el software de firma, que acá no está: se usa el que lleva dentro.
$publico = Join-Path $pruebas 'Instalar-eSign.exe'
Invoke-WebRequest -UseBasicParsing -OutFile $publico -Uri 'https://github.com/reiterstahl/esign/releases/download/v1.3.8/Instalar-eSign.exe'
if ((Get-FileHash -LiteralPath $publico -Algorithm SHA256).Hash -ne 'd3fbe5a3a652b0c763a0df71c635ad0b0e02ebe53b0f71e18a58b84821c691b9') {
    throw 'El instalador descargado no coincide con el publicado para la 1.3.8.'
}
$setup = Join-Path $pruebas 'Setup.exe'
$recurso = [Reflection.Assembly]::Load([IO.File]::ReadAllBytes($publico)).GetManifestResourceStream('SetupVelopack')
$salida = [IO.File]::Create($setup); $recurso.CopyTo($salida); $salida.Dispose(); $recurso.Dispose()
$proceso = Start-Process -FilePath $setup -ArgumentList '--silent' -PassThru -Wait
if ($proceso.ExitCode -ne 0 -or (Version) -ne '1.3.8') { throw "No se instaló la 1.3.8 ($($proceso.ExitCode))." }
Write-Output 'OK: instalada la 1.3.8 publicada.'
$preferencias = '{"estilo":"sello","fondo":"claro","tema":"claro","modo":"tarjeta"}'
Set-Content -LiteralPath (Join-Path $perfil 'preferencias.json') -Value $preferencias -Encoding ascii

# 2. El salto a la versión en Rust, con el actualizador de la 1.3.8 y sin hacer nada más que volver a abrir eSign.
Empaquetar $primera
$configuracion = Join-Path $actual '_internal/distribucion.json'
$valores = Get-Content -LiteralPath $configuracion -Raw | ConvertFrom-Json
$valores.actualizaciones = $canal
$valores | ConvertTo-Json -Compress | Set-Content -LiteralPath $configuracion -Encoding utf8
Orden '--comprobar-actualizaciones' 2 'la 1.3.8 descargó la versión en Rust'
Start-Process -FilePath $exe
Esperar-Version $primera
Cerrar-Todo
if (Test-Path -LiteralPath (Join-Path $actual '_internal')) { throw 'Quedaron archivos de la versión en Python.' }
if ((Get-Content -LiteralPath (Join-Path $perfil 'preferencias.json') -Raw).Trim() -ne $preferencias) { throw 'Cambiaron las preferencias.' }
Write-Output 'OK: la 1.3.8 se actualizó sola a la versión en Rust y conservó las preferencias.'
Comprobar-Menu 'después del salto'

# 3. La ventana, en Windows de verdad.
$pdf = Join-Path $pruebas 'contrato de prueba.pdf'
Copy-Item -LiteralPath (Join-Path $raiz 'rust/pruebas/contrato.pdf') -Destination $pdf
1..3 | ForEach-Object { Stop-Process -Id (Abrir-Ventana "inicio-$_").Id -Force; Start-Sleep -Milliseconds 500 }
$ventana = Abrir-Ventana 'contrato' ('"{0}"' -f $pdf)
$segundo = Start-Process -FilePath $exe -ArgumentList ('"{0}"' -f $pdf) -PassThru
if (!$segundo.WaitForExit(30000)) { $segundo.Kill(); throw 'El segundo arranque no le pasó el PDF a la ventana abierta.' }
if ($segundo.ExitCode -ne 0 -or $ventana.HasExited) { throw 'El segundo arranque falló o cerró la ventana abierta.' }
Write-Output 'OK: una sola ventana recibe los PDF del Explorador.'
if (Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | Where-Object OwningProcess -eq $ventana.Id) { throw 'eSign no debe escuchar en ningún puerto.' }
Cerrar-Todo
Remove-Item -LiteralPath (Join-Path $perfil 'preferencias.json')
$personalizar = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
New-Item -Path $personalizar -Force -ErrorAction SilentlyContinue | Out-Null
Set-ItemProperty -LiteralPath $personalizar -Name AppsUseLightTheme -Value 0 -Type DWord
Abrir-Ventana 'sistema-oscuro' ('"{0}"' -f $pdf) | Out-Null
Cerrar-Todo
Set-ItemProperty -LiteralPath $personalizar -Name AppsUseLightTheme -Value 1 -Type DWord

# 4. El canal público: comprueba la firma de verdad, por HTTPS. La 1.3.8 es más vieja, así que no hay nada que bajar.
Orden '--comprobar-actualizaciones' 0 'el canal público se verificó y no ofrece una versión más vieja'

# 5. El ejecutable distribuido debe ignorar el canal local aun si ofrece una versión más nueva.
Empaquetar $segunda
Set-Content -LiteralPath (Join-Path $actual 'canal-de-prueba.txt') -Value $canal -Encoding ascii
$preferencia = Join-Path $perfil 'actualizaciones.json'
Set-Content -LiteralPath $preferencia -Value '{"automaticas":false}' -Encoding ascii
Orden '--consultar-actualizaciones' 0 'el programa publicado ignora el canal local'

# Con el canal local usamos el ejecutable de pruebas. El paquete que instala es el original.
Copy-Item -LiteralPath $EjecutablePruebas -Destination $exe -Force
Orden '--consultar-actualizaciones' 5 'detecta la versión nueva con las automáticas desactivadas'
Orden '--comprobar-actualizaciones' 5 'no la descarga con las automáticas desactivadas'
if (Test-Path -LiteralPath (Join-Path $instalado "packages/Reiterstahl.eSign-$segunda-full.nupkg")) { throw 'La descargó sin permiso.' }
Orden '--descargar-actualizacion' 2 'la descarga cuando la persona la pide'
Orden '--consultar-actualizaciones' 2 'ofrece instalar la descargada'
Copy-Item -LiteralPath (Join-Path $Aplicacion 'eSign.exe') -Destination $exe -Force
Orden '--consultar-actualizaciones' 0 'el programa publicado descarta una descarga sin firma'
Copy-Item -LiteralPath $EjecutablePruebas -Destination $exe -Force
if ((Version) -ne $primera) { throw 'Se instaló antes de tiempo.' }
Set-Content -LiteralPath $preferencia -Value '{"automaticas":true}' -Encoding ascii
Start-Process -FilePath $exe
Esperar-Version $segunda
Cerrar-Todo
Write-Output 'OK: la versión en Rust se actualizó al volver a abrirla.'
Comprobar-Menu 'después de actualizar'

# 6. Un manifiesto cambiado no pasa.
$falso = Join-Path $pruebas 'falso'
Copy-Item -LiteralPath (Join-Path $raiz 'rust/pruebas/canal') -Destination $falso -Recurse
Orden ('--verificar-canal "{0}"' -f $falso) 0 'verifica el manifiesto publicado'
$manifiesto = Join-Path $falso 'releases.win.json'
[IO.File]::WriteAllText($manifiesto, [IO.File]::ReadAllText($manifiesto).Replace('1.3.8', '9.9.9'))
Orden ('--verificar-canal "{0}"' -f $falso) 1 'rechaza el manifiesto cambiado'

# 7. Al quitarla no deja el clic derecho.
$proceso = Start-Process -FilePath (Join-Path $instalado 'Update.exe') -ArgumentList '--uninstall', '--silent' -PassThru -Wait
if ($proceso.ExitCode -ne 0) { throw "No se pudo desinstalar ($($proceso.ExitCode))." }
if (Test-Path -LiteralPath $verbo) { throw 'Quedó el clic derecho después de desinstalar.' }
Write-Output 'OK: se desinstaló sin dejar el clic derecho.'

# 8. El instalador que se publica, sobre un equipo sin eSign. Se usa el que lleva dentro, porque acá no está el software de firma.
$publicable = Join-Path $raiz 'dist/velopack/Instalar-eSign.exe'
$setup = Join-Path $pruebas 'Setup-nuevo.exe'
$recurso = [Reflection.Assembly]::Load([IO.File]::ReadAllBytes($publicable)).GetManifestResourceStream('SetupVelopack')
$salida = [IO.File]::Create($setup); $recurso.CopyTo($salida); $salida.Dispose(); $recurso.Dispose()
$proceso = Start-Process -FilePath $setup -ArgumentList '--silent' -PassThru -Wait
if ($proceso.ExitCode -ne 0 -or (Version) -ne ($partes -join '.')) { throw "No se instaló la versión nueva ($($proceso.ExitCode))." }
if ((Get-FileHash -LiteralPath $exe).Hash -ne (Get-FileHash -LiteralPath (Join-Path $Aplicacion 'eSign.exe')).Hash) { throw 'Se instaló otro eSign.exe.' }
Comprobar-Menu 'después de instalar'
Cerrar-Todo
Stop-Process -Id (Abrir-Ventana 'recien-instalada').Id -Force
Write-Output 'OK: el instalador que se publica instala y abre eSign.'
