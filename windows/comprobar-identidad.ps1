# Falla si a un programa de los que se publican le falta alguno de los datos que Windows y los antivirus usan para saber de quién es.
param(
    [Parameter(Mandatory)][string[]]$Archivos,
    [Parameter(Mandatory)][string]$Version
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$datos = 'CompanyName', 'FileDescription', 'LegalCopyright', 'ProductName', 'OriginalFilename', 'FileVersion', 'ProductVersion'
# De otros autores: van con su propia identidad. Al actualizador de Velopack le falta OriginalFilename y no se lo cambiamos.
$ajenos = @{ 'pdfium.dll' = @(); 'Squirrel.exe' = @('OriginalFilename') }
$copia = Join-Path ([IO.Path]::GetTempPath()) ('eSign-identidad-' + [Guid]::NewGuid())
$fallas = @()
try {
    $programas = foreach ($archivo in $Archivos) {
        $ruta = (Resolve-Path -LiteralPath $archivo).Path
        if ($ruta -like '*.exe') { Get-Item -LiteralPath $ruta; continue }
        $carpeta = Join-Path $copia ([IO.Path]::GetFileName($ruta))
        [IO.Compression.ZipFile]::ExtractToDirectory($ruta, $carpeta)
        $dentro = @(Get-ChildItem -LiteralPath $carpeta -Recurse -File | Where-Object Extension -in '.exe', '.dll')
        if (!$dentro) { throw "$archivo no trae ningún programa." }
        $dentro
    }
    foreach ($programa in $programas) {
        $info = $programa.VersionInfo
        $ajeno = $ajenos.ContainsKey($programa.Name)
        $faltan = @($datos | Where-Object { !"$($info.$_)".Trim() -and !($ajeno -and $_ -in $ajenos[$programa.Name]) })
        if ($faltan) { $fallas += "$($programa.Name): falta $($faltan -join ', ')" }
        if (!$ajeno) {
            if ($info.CompanyName -cne 'Reiterstahl' -or $info.ProductName -cne 'eSign') { $fallas += "$($programa.Name): dice ser de $($info.CompanyName), $($info.ProductName)" }
            if ($info.LegalCopyright -cne 'Copyright © 2026 Rolando QR. Licencia GNU GPL 3.0.') { $fallas += "$($programa.Name): los derechos dicen «$($info.LegalCopyright)»" }
            if ($info.ProductVersion -cne $Version -or $info.FileVersion -cne $Version) { $fallas += "$($programa.Name): dice ser la $($info.ProductVersion) y es la $Version" }
        }
        Write-Host "$($programa.Name): $($info.CompanyName) | $($info.FileDescription) | $($info.ProductVersion) | $($info.OriginalFilename)"
    }
    if ($fallas) { throw "Hay programas sin identidad completa. $($fallas -join '; ')." }
} finally {
    if (Test-Path -LiteralPath $copia) { Remove-Item -LiteralPath $copia -Recurse -Force }
}
