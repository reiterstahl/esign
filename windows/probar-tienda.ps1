# Usa eSign instalado desde su paquete de la Microsoft Store, como una persona. Solo para un equipo descartable.
# Antes corre la autoridad de prueba en -Autoridad, con su carpeta «gaudi» llevada a la de eSign en el paquete.
# Uso: probar-tienda.ps1 -Carpeta capturas -Autoridad autoridad -Modulo tarjeta_falsa.dll
param([string]$Carpeta, [string]$Autoridad, [string]$Modulo)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\manos.ps1"
# El Explorador, por los mismos objetos que usa él.
Add-Type @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("b63ea76d-1f85-456f-a19c-48159efa858b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] public interface IElegidos { }
[ComImport, Guid("a08ce4d0-fa25-44ab-b57c-c7b1c323e0b9"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] public interface IOrden {
  void GetTitle(IElegidos e, [MarshalAs(UnmanagedType.LPWStr)] out string t); void GetIcon(IElegidos e, [MarshalAs(UnmanagedType.LPWStr)] out string t);
  void GetToolTip(IElegidos e, out IntPtr t); void GetCanonicalName(out Guid g); void GetState(IElegidos e, bool lento, out uint s);
  void Invoke(IElegidos e, IntPtr c); }
public static class Explorador {
  [DllImport("shell32.dll", CharSet=CharSet.Unicode)] static extern IntPtr ILCreateFromPathW(string r);
  [DllImport("shell32.dll", PreserveSig=false)] static extern void SHCreateShellItemArrayFromIDLists(uint n, IntPtr[] l, out IElegidos e);
  static IOrden Orden(string clase) { return (IOrden)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid(clase), true)); }
  static IElegidos Elegidos(string[] r) { IElegidos e; SHCreateShellItemArrayFromIDLists((uint)r.Length, Array.ConvertAll(r, ILCreateFromPathW), out e); return e; }
  public static string Titulo(string clase, string[] r) { string t, i; uint s; var o = Orden(clase); var e = Elegidos(r);
    o.GetTitle(e, out t); o.GetIcon(e, out i); o.GetState(e, true, out s); return t + "|" + i + "|" + s; }
  public static void Elegir(string clase, string[] r) { Orden(clase).Invoke(Elegidos(r), IntPtr.Zero); }
}
'@
$clase = '6f1d3c52-8a0e-4b7b-9d64-2c5b7e90a1f3'; $muestra = "$PSScriptRoot\..\rust\pruebas\contrato-014.pdf"
$docs = "$Carpeta\documentos"; New-Item $docs -ItemType Directory -Force | Out-Null
try {
  # Recién instalado, sin tarjeta ni Agente GAUDI: lo dice, y no hace falta nada más para usarlo.
  Abre; Exige ([W]::Paquete($p.Handle) -eq $familia) "corre dentro del paquete ($([W]::Paquete($p.Handle)))"
  Start-Sleep 3; Foto '01-falta-el-software'; $oscuro = Color 100 500
  Teclas '{ESC}' 800; Foto '02-inicio'; $claro = Color 100 500
  Exige ($oscuro -ne $claro) "avisa que falta el software de firma, y se puede cerrar ($oscuro, $claro)"
  Clic (1190, 30) 1200; Foto '03-acerca'; Exige (Dice 'The Microsoft Store keeps eSign up to date.') 'deja las actualizaciones a la Store'; Teclas '{ESC}'
  Exige (Test-Path "$datos\instancia.lock") 'guarda sus datos adentro del paquete'
  Cierra

  # Con el Agente GAUDI instalado ya no avisa. El de mentira es otro programa y vive fuera del paquete.
  $llego = "$env:LOCALAPPDATA\AgenteFalso\llego.txt"; Remove-Item (Split-Path $llego) -Recurse -ErrorAction Ignore
  $agente = "$Carpeta\agente.ps1"; [IO.File]::WriteAllText($agente, @'
param([string]$Copia)
Add-Type 'using System; using System.Runtime.InteropServices; using System.Text; public static class P {
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern int GetCurrentPackageFamilyName(ref uint n, StringBuilder s);
  public static string Mio() { uint n = 200; var s = new StringBuilder(200); return GetCurrentPackageFamilyName(ref n, s) == 0 ? s.ToString() : ""; } }'
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\AgenteFalso" | Out-Null
Set-Content "$env:LOCALAPPDATA\AgenteFalso\llego.txt" @($Copia, (Test-Path -LiteralPath $Copia), "paquete: $([P]::Mio())") -Encoding utf8
'@)
  $verbo = 'HKCU:\Software\Classes\SystemFileAssociations\.pdf\shell\AgenteFalso'
  New-Item "$verbo\command" -Force | Out-Null; Set-Item $verbo 'Agente GAUDI Firmar'
  Set-Item "$verbo\command" "powershell.exe -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$agente`" `"%1`""
  Abre; Start-Sleep 3; Foto '04-con-gaudi-instalado'; Exige ((Color 100 500) -eq $claro) 'con el Agente GAUDI instalado no avisa'; Cierra

  # Con tarjeta.
  $env:ESIGN_PRUEBA_MODULO = $Modulo
  $uno = "$docs\contrato ñandú.pdf"; Copy-Item $muestra $uno
  Abre $uno; Foto '10-tarjeta-aviso'; Clic $CONTINUAR 2500; Foto '11-tarjeta-pin'
  Teclas '123456{ENTER}' 200; Exige (Espera 300 { Test-Path "$docs\contrato ñandú-firmado.pdf" }) 'firma con la tarjeta, y la copia queda al lado'
  Start-Sleep 2; Foto '12-tarjeta-lista'; Cierra
  Exige ((Get-Content "$datos\recientes.json" -Raw -Encoding utf8) -like '*firmado.pdf*') 'y la anota en la lista de inicio'

  # Con el teléfono.
  Set-Content "$Autoridad\modo" 'gaudi espera' -NoNewline
  [IO.File]::WriteAllText("$datos\identidad.json", '{"nombre":"Andrea Morales Vega","identificacion":"1-0123-0456","tipo":"Cédula"}')
  $dos = "$docs\acta teléfono.pdf"; Copy-Item $muestra $dos
  Abre $dos; Clic $GAUDI 1200; Foto '20-gaudi-conectar'; Clic $CONECTADO 900; Clic $CONTINUAR 1200; Foto '21-gaudi-datos'; Clic $ABAJO 1500
  Exige (Espera 250 { Test-Path $llego }) 'el agente recibe la copia'; Start-Sleep -Milliseconds 500; Foto '22-gaudi-esperando'
  if (Test-Path $llego) { $l = Get-Content $llego -Encoding utf8; $l | ForEach-Object { Anota "  $_" }
    Exige ($l[0] -like "$datos\GAUDI\firma-*" -and $l[1] -eq 'True') 'y la encuentra donde le dicen'
    Exige ($l[2] -eq 'paquete: ') 'el agente corre fuera del paquete' }
  Set-Content "$Autoridad\modo" '' -NoNewline
  Exige (Espera 300 { Test-Path "$docs\acta teléfono-firmado-gaudi.pdf" }) 'la copia aprobada en el teléfono queda al lado'
  Start-Sleep 2; Foto '23-gaudi-lista'; Cierra
  Exige (-not (Get-ChildItem "$datos\GAUDI" -Recurse -File -Filter *.pdf)) 'y no deja copias de trabajo'
  Remove-Item $verbo -Recurse

  # El clic derecho.
  $tres = "$docs\uno.pdf", "$docs\dos.pdf"; $tres | ForEach-Object { Copy-Item $muestra $_ }
  $t = [Explorador]::Titulo($clase, $tres); Anota "  $t"
  Exige ($t -like 'Sign with eSign|*eSign.exe,0|0') 'el Explorador ofrece firmar'
  $verbos = @((New-Object -ComObject Shell.Application).NameSpace($docs).ParseName('uno.pdf').Verbs() | ForEach-Object { $_.Name })
  Anota "  $($verbos -join ' · ')"; Exige ($verbos -contains 'Sign with eSign') 'y está en el menú de un PDF'
  [Explorador]::Elegir($clase, $tres)
  Exige (Espera 150 { $script:p = Get-Process eSign -ErrorAction Ignore | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1; $script:p }) 'abre eSign'
  Aparece; Foto '30-desde-el-explorador'; Exige ([W]::Titulo($h) -like 'eSign*.pdf') "con los elegidos ($([W]::Titulo($h)))"
  Exige ([W]::Paquete($p.Handle) -eq $familia) 'y sigue adentro del paquete'
  $otro = Start-Process $esign -ArgumentList "`"$uno`"" -PassThru
  Exige ($otro.WaitForExit(20000)) 'otro PDF va a la misma ventana'
  # La última firma fue con GAUDI, así que está preguntando si ya se conectó: el PDF espera a que se cierre.
  Teclas '{ESC}'; Exige (Dice '0 of 3 stamps ready') 'y se suma a los otros dos'; Foto '31-una-sola-ventana'
  Exige (@(Get-Process eSign).Count -eq 1) 'hay un solo eSign'; Cierra

  # «Abrir con», sin cambiar el programa de siempre.
  $clases = @((Get-Item HKCU:\Software\Classes\.pdf\OpenWithProgids).Property | Where-Object {
    (Get-ItemProperty "HKCU:\Software\Classes\$_\Application" -ErrorAction Ignore).AppUserModelID -like "$familia!*" })
  Exige ($clases.Count -eq 1) 'está en «Abrir con»'

  Exige (-not (Test-Path "$env:LOCALAPPDATA\eSign")) 'no deja datos fuera del paquete'
  Exige (-not (Test-Path 'HKCU:\Software\Classes\SystemFileAssociations\.pdf\shell\eSign.Firmar')) 'ni toca el registro como el instalador'
  Get-AppxPackage $nombre | Remove-AppxPackage; Start-Sleep 2
  Exige (-not (Test-Path $paquete)) 'al desinstalarlo no queda nada'
} catch { Anota "FALLA: $_ $($_.ScriptStackTrace)"; $script:fallas++; if ($h) { Foto 'falla' } } finally { if ($p -and -not $p.HasExited) { $p.Kill() } }
Anota "Fallas: $script:fallas"; exit [int]($script:fallas -gt 0)
