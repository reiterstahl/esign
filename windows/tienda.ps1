# Arma el paquete MSIX que se sube a la Microsoft Store. Va sin firmar: lo firma Microsoft al aprobarlo.
# Uso: tienda.ps1 -Salida eSign.msix [-Programa dist\eSign] [-Pruebas]
# La carpeta del programa es la que deja empaquetar.ps1, más esign_explorador.dll. El nombre y el editor salen de
# tienda\identidad.json: son los que da Partner Center al reservar el nombre.
param([Parameter(Mandatory)][string]$Salida, [string]$Programa = "$PSScriptRoot\..\dist\eSign", [switch]$Pruebas)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot
$de = Get-Content "$raiz\tienda\identidad.json" -Raw -Encoding utf8 | ConvertFrom-Json
$version = (Get-Content "$raiz\VERSION" -Raw).Trim()

$programas = 'eSign.exe', 'esign_explorador.dll', 'pdfium.dll'
if (-not $Pruebas) {
  $contenido = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Resolve-Path "$Programa\eSign.exe")))
  if ($contenido.Contains('ESIGN_PRUEBA_')) { throw 'No se puede distribuir una compilación de pruebas.' }
}

$sdk = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\10.*\x64\makeappx.exe' |
  Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1).DirectoryName
$c = Join-Path ([IO.Path]::GetTempPath()) "tienda-$([guid]::NewGuid())"
New-Item $c -ItemType Directory | Out-Null
try {
  foreach ($a in $programas + 'LICENSE.txt', 'LICENCIAS-DE-TERCEROS.txt') { Copy-Item "$Programa\$a" "$c\$a" }
  Copy-Item "$raiz\tienda\logos" $c -Recurse
  $m = Get-Content "$raiz\tienda\AppxManifest.xml" -Raw -Encoding utf8
  foreach ($v in @{ NOMBRE = $de.nombre; EDITOR = $de.editor; AUTOR = $de.autor; TITULO = $de.titulo; MENU = $de.menu; VERSION = $version }.GetEnumerator()) {
    $m = $m.Replace("@$($v.Key)@", [Security.SecurityElement]::Escape($v.Value)) }
  [IO.File]::WriteAllText("$c\AppxManifest.xml", $m)
  # El índice de los textos y de los logos de cada tamaño. Los textos van adentro; las carpetas de idioma, no.
  Copy-Item "$raiz\tienda\textos" "$c\Strings" -Recurse
  $config = "$c.xml"
  & "$sdk\makepri.exe" createconfig /cf $config /dq en-US /o | Out-Null; if ($LASTEXITCODE) { throw "makepri createconfig: $LASTEXITCODE" }
  # Sin esto, separa los idiomas en otros paquetes.
  $x = [xml](Get-Content $config -Raw); $p = $x.SelectSingleNode('//packaging'); if ($p) { [void]$p.ParentNode.RemoveChild($p) }; $x.Save($config)
  & "$sdk\makepri.exe" new /pr $c /cf $config /mn "$c\AppxManifest.xml" /of "$c\resources.pri" /o | Out-Null; if ($LASTEXITCODE) { throw "makepri new: $LASTEXITCODE" }
  Remove-Item "$c\Strings" -Recurse
  $dijo = & "$sdk\makeappx.exe" pack /o /d $c /p $Salida; if ($LASTEXITCODE) { throw "makeappx: $LASTEXITCODE`n$($dijo -join "`n")" }
} finally { Remove-Item $c, "$c.xml" -Recurse -Force -ErrorAction Ignore }
# Mira los que quedaron adentro.
& "$PSScriptRoot\comprobar-identidad.ps1" -Archivos $Salida -Version $version
Get-FileHash $Salida | Format-List Path, Hash
