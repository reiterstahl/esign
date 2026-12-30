# Las capturas de la ficha de la Store, en español y en inglés: eSign instalado desde su paquete, sobre un fondo con el título.
# Va después de probar-tienda.ps1, en el mismo equipo descartable: firma con la tarjeta de mentira.
# Uso: fotos-tienda.ps1 -Carpeta capturas\ficha -Paquete eSign.msix -Modulo tarjeta_falsa.dll
param([string]$Carpeta, [string]$Paquete, [string]$Modulo)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot
$de = Get-Content "$raiz\tienda\identidad.json" -Raw -Encoding utf8 | ConvertFrom-Json
if (-not (Get-AppxPackage $de.nombre)) { Add-AppxPackage $Paquete }
. "$PSScriptRoot\manos.ps1"
$env:ESIGN_PRUEBA_MODULO = $Modulo
$titulos = Get-Content "$raiz\tienda\ficha\titulos.json" -Raw -Encoding utf8 | ConvertFrom-Json
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$docs = "$env:USERPROFILE\Documents"; New-Item $docs -ItemType Directory -Force | Out-Null
$fuentes = "file:///$("$raiz\web\fuentes".Replace('\', '/'))"
try {
  (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 1
  foreach ($t in @{ i = 'es'; de = "$raiz\rust\pruebas\contrato-014.pdf"; doc = 'contrato-014'
                    otros = 'Propuesta de identidad visual-firmado-gaudi.pdf', 'Planilla de honorarios-firmado.xlsx', 'Orden de compra 0382-firmado.pdf', 'Acta de entrega, etapa 1-firmado.pdf' },
                 @{ i = 'en'; de = "$raiz\tienda\ficha\documentos\agreement-014.pdf"; doc = 'agreement-014'
                    otros = 'Visual identity proposal-firmado-gaudi.pdf', 'Fee schedule-firmado.xlsx', 'Purchase order 0382-firmado.pdf', 'Delivery record, stage 1-firmado.pdf' }) {
    $i = $t.i; $doc = "$docs\$($t.doc).pdf"; Copy-Item $t.de $doc -Force
    # El aviso, sobre la línea de la firma.
    function Coloca { Arrastra (420, 772) (455, 730); [void][W]::SetCursorPos(1900, 20); Start-Sleep -Milliseconds 400 }
    Prefiere @{ tema = 'claro'; estilo = 'roseta'; modo = 'tarjeta'; idioma = $i }
    Abre $doc; Coloca; Foto "$i-crudo-1"
    Clic $CONTINUAR 2500; Teclas '123456{ENTER}' 200
    Exige (Espera 300 { Test-Path "$docs\$($t.doc)-firmado.pdf" }) "$i`: firma"; Start-Sleep 2
    [void][W]::SetCursorPos(1900, 20); Start-Sleep -Milliseconds 400; Foto "$i-crudo-2"; Cierra
    # Lo que se firmó hace un rato, y los días anteriores.
    $ahora = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds(); $horas = 3, 27, 51, 98; $n = 0
    $lista = @(@{ ruta = "$docs\$($t.doc)-firmado.pdf"; cuando = $ahora - 700; metodo = 'tarjeta' }) + @($t.otros | ForEach-Object {
      Set-Content "$docs\$_" '-'; @{ ruta = "$docs\$_"; cuando = $ahora - $horas[$n] * 3600; metodo = ('gaudi', 'gaudi', 'tarjeta', 'tarjeta')[$n] }; $n++ })
    Prefiere @{ tema = 'claro'; estilo = 'roseta'; modo = 'tarjeta'; idioma = $i } $lista
    Abre; [void][W]::SetCursorPos(1900, 20); Start-Sleep 1; Foto "$i-crudo-3"; Cierra
    Prefiere @{ tema = 'oscuro'; estilo = 'cielo'; modo = 'tarjeta'; idioma = $i }
    Abre $doc; Coloca; Foto "$i-crudo-4"; Cierra

    foreach ($n in 1..4) {
      $titulo, $renglon = $titulos.$i[$n - 1]; $pagina = "$Carpeta\pagina.html"
      [IO.File]::WriteAllText($pagina, @"
<!doctype html><meta charset=utf-8><style>
@font-face{font-family:H;src:url($fuentes/HankenGrotesk-Regular.ttf)}@font-face{font-family:H;font-weight:700;src:url($fuentes/HankenGrotesk-Bold.ttf)}
*{margin:0;box-sizing:border-box}body{width:1920px;height:1080px;background:#1f5138;color:#fff;font-family:H;display:flex;align-items:center;overflow:hidden}
header{width:560px;padding:0 48px 0 72px}h1{font-size:52px;line-height:1.12;letter-spacing:-1px}p{font-size:27px;line-height:1.4;color:#d5e3db;margin-top:22px}
/* Por el borde de la ventana, de un píxel, se ve el fondo de pantalla. */
div{overflow:hidden;border-radius:9px;box-shadow:0 24px 70px #0007}img{display:block;margin:-1px}
</style><header><h1>$titulo</h1><p>$renglon</p></header><div><img src="$i-crudo-$n.png"></div>
"@)
      $foto = "$Carpeta\$i-$n.png"
      $e = Start-Process $edge "--headless=new --disable-gpu --hide-scrollbars --no-first-run --allow-file-access-from-files --user-data-dir=`"$Carpeta\perfil`" --window-size=1920,1080 --screenshot=`"$foto`" `"file:///$($pagina.Replace('\', '/'))`"" -PassThru
      if (-not $e.WaitForExit(40000)) { $e.Kill(); throw "Edge no termina con $i-$n" }
      if (-not (Test-Path $foto)) { throw "falta $i-$n" }
    }
  }
} catch { Anota "FALLA: $_ $($_.ScriptStackTrace)"; $script:fallas++; if ($h) { Foto 'falla' } } finally { if ($p -and -not $p.HasExited) { $p.Kill() } }
Remove-Item "$Carpeta\pagina.html", "$Carpeta\perfil" -Recurse -Force -ErrorAction Ignore
Anota "Fallas: $script:fallas"; exit [int]($script:fallas -gt 0)
