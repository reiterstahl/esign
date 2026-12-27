# Compila eSign y arma dist/eSign y el ZIP portátil.
param([switch]$SinCompilar)

$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot
Push-Location $raiz
try {
    $version = (Get-Content -LiteralPath VERSION -Raw).Trim()
    if ($version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') { throw 'VERSION debe tener el formato X.Y.Z.' }
    $declarada = [regex]::Match((Get-Content -LiteralPath rust/ventana/Cargo.toml -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
    if ($declarada -ne $version) { throw "VERSION dice $version y rust/ventana/Cargo.toml dice $declarada." }

    if (!$SinCompilar) {
        # Sin bibliotecas de Visual C++ que instalar aparte.
        $env:RUSTFLAGS = '-C target-feature=+crt-static'
        $env:AWS_LC_SYS_PREBUILT_NASM = '1'
        cargo build --manifest-path rust/Cargo.toml --locked --release -p esign
        if ($LASTEXITCODE -ne 0) { throw 'No se pudo compilar eSign.' }
    }

    # También se comprueba con -SinCompilar, antes de copiar nada a dist.
    $contenido = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Resolve-Path rust/target/release/esign.exe).Path))
    if ($contenido.Contains('ESIGN_PRUEBA_') -or $contenido.Contains('canal-de-prueba.txt')) {
        throw 'No se puede distribuir una compilación de pruebas.'
    }

    $destino = Join-Path $raiz 'dist/eSign'
    if (Test-Path -LiteralPath $destino) { Remove-Item -LiteralPath $destino -Recurse -Force }
    New-Item -ItemType Directory -Path $destino -Force | Out-Null
    Copy-Item -LiteralPath rust/target/release/esign.exe -Destination (Join-Path $destino 'eSign.exe')
    Copy-Item -LiteralPath LICENSE -Destination (Join-Path $destino 'LICENSE.txt')

    # PDFium sale de la rueda de pypdfium2 que fija el lockfile, con su hash.
    $requisito = [regex]::Match((Get-Content -LiteralPath requirements-empaquetar.txt -Raw), '(?ims)^pypdfium2==.*?(?=^\S|\z)').Value
    if (!$requisito) { throw 'requirements-empaquetar.txt no fija pypdfium2.' }
    $trabajo = Join-Path $raiz 'build/pdfium'
    if (Test-Path -LiteralPath $trabajo) { Remove-Item -LiteralPath $trabajo -Recurse -Force }
    New-Item -ItemType Directory -Path $trabajo -Force | Out-Null
    Set-Content -LiteralPath "$trabajo/requisito.txt" -Value $requisito -Encoding ascii
    python -m pip download --disable-pip-version-check --no-deps --require-hashes --only-binary :all: --platform win_amd64 `
        -d $trabajo -r "$trabajo/requisito.txt"
    if ($LASTEXITCODE -ne 0) { throw 'No se pudo descargar PDFium.' }
    $rueda = (Get-ChildItem -Path "$trabajo/*.whl").FullName
    python -c "import sys, zipfile, pathlib; z = zipfile.ZipFile(sys.argv[1]); n, = [n for n in z.namelist() if n.endswith('pdfium.dll')]; pathlib.Path(sys.argv[2], 'pdfium.dll').write_bytes(z.read(n))" $rueda $destino
    if ($LASTEXITCODE -ne 0) { throw 'La rueda de pypdfium2 no trae pdfium.dll.' }
    python rust/licencias.py (Join-Path $destino 'LICENCIAS-DE-TERCEROS.txt') $rueda
    if ($LASTEXITCODE -ne 0) { throw 'No se pudieron reunir las licencias.' }

    Compress-Archive -Path $destino -DestinationPath dist/eSign-Windows.zip -Force
    Get-ChildItem -LiteralPath $destino | Format-Table Name, Length | Out-String | Write-Output
} finally {
    Pop-Location
}
