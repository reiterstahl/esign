# Abre eSign.exe y lee la ventana por la accesibilidad de Windows, como un lector de pantalla. No necesita nada especial
# en la app, así que sirve para el ejecutable empaquetado. Con -OcuparPuerto toma antes el 42001, el puerto fijo que usa
# pywebview cuando sirve la interfaz por HTTP: con eSign 1.3.4 y 1.3.5 la ventana mostraba un error de conexión.
param([Parameter(Mandatory)][string]$Ejecutable, [switch]$OcuparPuerto, [int]$Segundos = 60)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
# «Buscar de nuevo» aparece cuando Python ya respondio que no hay tarjeta: prueba la conexion entre la interfaz y Python.
function Interfaz-Cargada($nombres) { ($nombres -contains 'Abrir PDFs') -and ($nombres -contains 'Buscar de nuevo') }
$ocupado = $null
if ($OcuparPuerto) {
    $ocupado = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 42001)
    $ocupado.ExclusiveAddressUse = $true
    $ocupado.Start()
}
$proceso = Start-Process -FilePath $Ejecutable -PassThru
$reloj = [Diagnostics.Stopwatch]::StartNew()
$nombres = @()
try {
    $porProceso = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty, $proceso.Id)
    while ($reloj.Elapsed.TotalSeconds -lt $Segundos -and !$proceso.HasExited) {
        Start-Sleep -Milliseconds 500
        try {
            $ventana = [Windows.Automation.AutomationElement]::RootElement.FindFirst('Children', $porProceso)
            if ($null -eq $ventana) { continue }
            $nombres = @($ventana.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) |
                ForEach-Object { $_.Current.Name } | Where-Object { $_ } | Select-Object -Unique)
        } catch { continue }  # La ventana cambia mientras carga.
        if ((Interfaz-Cargada $nombres) -or ($nombres -match 'ERR_CONNECTION')) { break }
    }
    $puertos = @(Get-NetTCPConnection -State Listen -OwningProcess $proceso.Id -ErrorAction SilentlyContinue | ForEach-Object LocalPort)
    [pscustomobject]@{
        Cargada = Interfaz-Cargada $nombres; Segundos = [math]::Round($reloj.Elapsed.TotalSeconds, 1)
        Puertos = $puertos; Termino = $proceso.HasExited; Textos = ($nombres | Select-Object -First 12) -join ' | '
    }
} finally {
    & taskkill.exe /PID $proceso.Id /T /F 2>&1 | Out-Null
    if ($ocupado) { $ocupado.Stop() }
}
