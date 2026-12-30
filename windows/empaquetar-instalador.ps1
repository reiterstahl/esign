param(
    [string]$Aplicacion = 'dist/eSign',
    [string]$Salida = 'dist/velopack'
)

$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot
Push-Location $raiz
try {
    $Version = (Get-Content -LiteralPath VERSION -Raw).Trim()
    $compilada = (Get-Item -LiteralPath (Join-Path $Aplicacion 'eSign.exe')).VersionInfo.ProductVersion
    if ($compilada -ne $Version) { throw "eSign.exe es la $compilada y VERSION dice $Version." }
    $herramientas = Join-Path $raiz 'build/herramientas'
    $vpk = Join-Path $herramientas 'vpk.exe'
    if (!(Test-Path -LiteralPath $vpk)) {
        & dotnet tool install vpk --tool-path $herramientas --version 1.2.161
        if ($LASTEXITCODE -ne 0) { throw 'No se pudo instalar la herramienta Velopack.' }
    }

    $packId = 'Reiterstahl.eSign'
    & $vpk pack --packId $packId --packTitle 'eSign' --packAuthors Reiterstahl --packVersion $Version --packDir $Aplicacion `
        --mainExe eSign.exe --runtime win10-x64 --icon windows/firma.ico --outputDir $Salida
    if ($LASTEXITCODE -ne 0) { throw 'Velopack no pudo generar el instalador.' }

    $setup = Join-Path (Resolve-Path -LiteralPath $Salida) "$packId-win-Setup.exe"
    $destino = Join-Path (Split-Path -Parent $setup) 'Instalar-eSign.exe'
    $datos = Join-Path $raiz 'build/version-instalador.cs'
    $modelo = Join-Path $raiz 'build/Setup.exe'
    Set-Content -LiteralPath $datos -Encoding ascii -Value @(
        "[assembly: System.Reflection.AssemblyVersion(`"$Version.0`")]"
        "[assembly: System.Reflection.AssemblyFileVersion(`"$Version`")]"
        "[assembly: System.Reflection.AssemblyInformationalVersion(`"$Version`")]"
    )
    # El compilador del SDK de .NET, con las bibliotecas de Windows: el de Windows pone una fecha y un identificador distintos cada vez.
    $sdk = & dotnet --version
    $compilador = & dotnet --list-sdks | Where-Object { $_.StartsWith("$sdk [") } | ForEach-Object { Join-Path $_.Split('[')[1].TrimEnd(']') "$sdk/Roslyn/bincore/csc.dll" }
    if (!$compilador -or !(Test-Path -LiteralPath $compilador)) { throw 'No se encontró el compilador del SDK de .NET.' }
    $marco = Join-Path $env:WINDIR 'Microsoft.NET/Framework64/v4.0.30319'
    $opciones = @('/nologo', '/noconfig', '/nostdlib+', '/deterministic+', '/debug-', '/optimize+', '/target:winexe', '/platform:x64') +
        ('mscorlib', 'System', 'System.Core', 'System.Windows.Forms', 'Microsoft.CSharp' | ForEach-Object { "/reference:$marco/$_.dll" })
    Push-Location $PSScriptRoot
    try {
        # El Setup.exe de Velopack recibe la misma identidad que el instalador que lo lleva adentro.
        & dotnet $compilador $opciones "/out:$modelo" InstalarESign.cs $datos
        if ($LASTEXITCODE -ne 0) { throw 'No se pudo preparar la identidad de Setup.exe.' }
        & (Join-Path $PSScriptRoot 'completar-identidad.ps1') -Setup $setup -Modelo $modelo
        & dotnet $compilador $opciones /win32icon:firma.ico "/resource:$setup,SetupVelopack" "/out:$destino" InstalarESign.cs $datos
        if ($LASTEXITCODE -ne 0) { throw 'No se pudo compilar la comprobación de Firma Digital.' }
    } finally {
        Pop-Location
    }
    $paquete = Join-Path (Split-Path -Parent $setup) "$packId-$Version-full.nupkg"
    & (Join-Path $PSScriptRoot 'comprobar-identidad.ps1') -Archivos $destino, $setup, $paquete, 'dist/eSign-Windows.zip' -Version $Version
    Get-FileHash -LiteralPath $destino, $paquete, 'dist/eSign-Windows.zip' | Format-Table @{ n = 'Archivo'; e = { Split-Path -Leaf $_.Path } }, Hash -AutoSize | Out-String -Width 200 | Write-Output
} finally {
    Pop-Location
}
