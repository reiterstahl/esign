# Las manos y los ojos de probar-tienda.ps1 y fotos-tienda.ps1, que antes ponen $Carpeta: abre eSign, hace clics y anota.
$nombre = (Get-Content "$PSScriptRoot\..\tienda\identidad.json" -Raw -Encoding utf8 | ConvertFrom-Json).nombre
$familia = (Get-AppxPackage $nombre).PackageFamilyName
$paquete = "$env:LOCALAPPDATA\Packages\$familia"; $datos = "$paquete\LocalState"
$esign = "$((Get-AppxPackage $nombre).InstallLocation)\eSign.exe"
New-Item $Carpeta -ItemType Directory -Force | Out-Null
$registro = "$Carpeta\registro.txt"; $script:fallas = 0
function Anota($t) { Write-Host $t; Add-Content $registro $t -Encoding utf8 }
function Exige($cond, $t) { if ($cond) { Anota "ok: $t" } else { Anota "FALLA: $t"; $script:fallas++ } }
function Espera($cuantas, $que) { foreach ($i in 1..$cuantas) { if (& $que) { return $true }; Start-Sleep -Milliseconds 100 }; $false }
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Runtime.InteropServices; using System.Text;
public static class W {
  public struct R { public int L, T, Rr, B; }
  public struct P { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref P p);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out R r, int n);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern int GetPackageFamilyName(IntPtr p, ref uint n, StringBuilder s);
  public static string Titulo(IntPtr h) { var s = new StringBuilder(400); GetWindowText(h, s, 400); return s.ToString(); }
  public static string Paquete(IntPtr p) { uint n = 200; var s = new StringBuilder(200); return GetPackageFamilyName(p, ref n, s) == 0 ? s.ToString() : ""; }
  // Lo que se ve de la ventana, sin el borde transparente de Windows.
  public static Bitmap Captura(IntPtr h) { R r; DwmGetWindowAttribute(h, 9, out r, 16);
    var b = new Bitmap(r.Rr - r.L, r.B - r.T); using (var g = Graphics.FromImage(b)) g.CopyFromScreen(r.L, r.T, 0, 0, b.Size); return b; }
}
'@
[void][W]::SetProcessDpiAwarenessContext([IntPtr]-4)

function Abre([string[]]$archivos) {
  $script:p = if ($archivos) { Start-Process $esign -ArgumentList ($archivos | ForEach-Object { "`"$_`"" }) -PassThru } else { Start-Process $esign -PassThru }
  Aparece }
function Aparece {
  if (-not (Espera 200 { $script:p.Refresh(); $script:p.HasExited -or $script:p.MainWindowHandle -ne 0 }) -or $script:p.HasExited) { throw 'la ventana no apareció' }
  $script:h = $script:p.MainWindowHandle; Start-Sleep -Milliseconds 1800; Adelante }
function Adelante {
  if ([W]::GetForegroundWindow() -ne $script:h) { [void][W]::SetForegroundWindow($script:h); Start-Sleep -Milliseconds 200 }
  if ([W]::GetForegroundWindow() -ne $script:h) { throw 'eSign no está adelante: se detiene la prueba' } }
function Punto($x, $y) { $o = New-Object W+P; [void][W]::ClientToScreen($script:h, [ref]$o); ($o.X + $x), ($o.Y + $y) }
# Las posiciones son las de rust/pruebas/usar.py, con la ventana en su tamaño inicial.
function Clic($donde, $espera = 600) {
  Adelante; $q = Punto $donde[0] $donde[1]; [void][W]::SetCursorPos($q[0], $q[1]); Start-Sleep -Milliseconds 120
  [W]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 40; [W]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds $espera }
function Arrastra($desde, $hasta) {
  Adelante; $a = Punto $desde[0] $desde[1]; $b = Punto $hasta[0] $hasta[1]; [void][W]::SetCursorPos($a[0], $a[1]); Start-Sleep -Milliseconds 120
  [W]::mouse_event(2, 0, 0, 0, 0)
  foreach ($i in 1..12) { [void][W]::SetCursorPos($a[0] + ($b[0] - $a[0]) * $i / 12, $a[1] + ($b[1] - $a[1]) * $i / 12); Start-Sleep -Milliseconds 25 }
  [W]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 500 }
function Teclas($t, $espera = 400) { Adelante; [Windows.Forms.SendKeys]::SendWait($t); Start-Sleep -Milliseconds $espera }
function Foto($n) { $b = [W]::Captura($script:h); $b.Save("$Carpeta\$n.png"); $b.Dispose() }
# El color de un punto, para saber si hay un diálogo encima: oscurece todo lo demás.
function Color($x, $y) { $q = Punto $x $y; $b = New-Object Drawing.Bitmap 1, 1; $g = [Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($q[0], $q[1], 0, 0, $b.Size); $g.Dispose(); $c = $b.GetPixel(0, 0); $b.Dispose(); '#{0:x2}{1:x2}{2:x2}' -f $c.R, $c.G, $c.B }
# Los textos de la ventana, como los lee un lector de pantalla.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Dice($texto) {
  # «$que» es de Espera: con ese nombre, adentro se vería el suyo.
  $buscado = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty), $texto
  Espera 60 { $null -ne [Windows.Automation.AutomationElement]::FromHandle($script:h).FindFirst([Windows.Automation.TreeScope]::Descendants, $buscado) } }
function Cierra { [void][W]::PostMessage($script:h, 0x10, 0, 0); if (-not $script:p.WaitForExit(8000)) { $script:p.Kill(); Exige $false 'cierra' } }
function Prefiere($que, $recientes = @()) {
  New-Item $datos -ItemType Directory -Force | Out-Null
  # Sin BOM: es JSON.
  [IO.File]::WriteAllText("$datos\preferencias.json", ($que | ConvertTo-Json -Compress))
  [IO.File]::WriteAllText("$datos\recientes.json", (@{ guardar = $true; documentos = @($recientes) } | ConvertTo-Json -Compress -Depth 4)) }

$CONTINUAR = 1111, 781; $GAUDI = 1186, 588; $CONECTADO = 690, 473; $ABAJO = 1111, 803
