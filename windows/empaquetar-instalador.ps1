param(
    [string]$Aplicacion = 'dist/eSign',
    [string]$Salida = 'dist/velopack'
)

$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot
Push-Location $raiz
try {
    $configuracion = Join-Path $Aplicacion '_internal/distribucion.json'
    $Version = (Get-Content -LiteralPath $configuracion -Raw | ConvertFrom-Json).version
    if ($Version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') {
        throw 'La aplicación empaquetada no tiene una versión válida.'
    }
    $herramientas = Join-Path $raiz 'build/herramientas'
    $vpk = Join-Path $herramientas 'vpk.exe'
    if (!(Test-Path -LiteralPath $vpk)) {
        & dotnet tool install vpk --tool-path $herramientas --version 1.2.161
        if ($LASTEXITCODE -ne 0) { throw 'No se pudo instalar la herramienta Velopack.' }
    }

    $packId = 'Reiterstahl.eSign'
    & $vpk pack --packId $packId --packTitle 'eSign' --packVersion $Version --packDir $Aplicacion `
        --mainExe eSign.exe --runtime win10-x64 --framework webview2 --icon windows/firma.ico --outputDir $Salida
    if ($LASTEXITCODE -ne 0) { throw 'Velopack no pudo generar el instalador.' }

    $setup = Join-Path (Resolve-Path -LiteralPath $Salida) "$packId-win-Setup.exe"
    $destino = Join-Path (Split-Path -Parent $setup) 'Instalar-eSign.exe'
    $compilador = Join-Path $env:WINDIR 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
    Push-Location $PSScriptRoot
    try {
        & $compilador /nologo /target:winexe /platform:x64 /optimize+ /reference:System.Windows.Forms.dll `
            /reference:Microsoft.CSharp.dll /win32icon:firma.ico "/resource:$setup,SetupVelopack" `
            "/out:$destino" InstalarESign.cs
        if ($LASTEXITCODE -ne 0) { throw 'No se pudo compilar la comprobación de Firma Digital.' }
    } finally {
        Pop-Location
    }
    Write-Output $destino
} finally {
    Pop-Location
}
