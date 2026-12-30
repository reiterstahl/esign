using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Windows.Forms;

// Windows y los antivirus muestran estos datos. La versión la agrega empaquetar-instalador.ps1.
[assembly: AssemblyTitle("Instalador de eSign, firma digital")]
[assembly: AssemblyProduct("eSign")]
[assembly: AssemblyCompany("Reiterstahl")]
[assembly: AssemblyCopyright("Copyright © 2026 Rolando QR. Licencia GNU GPL 3.0.")]

internal static class InstalarESign
{
    private const string SoporteFirmaDigital = "https://edigital.soportefirmadigital.com/sfdj/index?lang=es";
    private const string AgenteGaudi = "https://www.bccr.fi.cr/cr/es/firma-digital/certificados-de-personas-fisicas.html";
    private const int FaltaSoporte = 10;

    [STAThread]
    private static int Main(string[] args)
    {
        bool soloComprobar = Array.IndexOf(args, "--comprobar-requisitos") >= 0;
        bool silencioso = Array.IndexOf(args, "--silent") >= 0;

        try
        {
            if (!(HayControlador() || HayAgenteGaudi()))
            {
                if (!soloComprobar && !silencioso)
                    AbrirSoporte();
                return FaltaSoporte;
            }
            if (soloComprobar)
                return 0;
            return Instalar(silencioso);
        }
        catch (Exception error)
        {
            if (!silencioso && !soloComprobar)
                MessageBox.Show("La instalación no se completó. " + error.Message, "eSign",
                    MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }

    private static bool HayControlador()
    {
        return File.Exists(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
                   "Smart Card Middleware", "bin", "idoPKCS.dll"))
            || File.Exists(Path.Combine(Environment.SystemDirectory, "aetpkss1.dll"));
    }

    private static bool HayAgenteGaudi()
    {
        string carpeta = Path.Combine(Path.GetTempPath(), "eSign-GAUDI-" + Guid.NewGuid());
        try
        {
            Directory.CreateDirectory(carpeta);
            string nombre = "comprobar.pdf";
            File.WriteAllText(Path.Combine(carpeta, nombre), "%PDF-1.7\r\n%%EOF\r\n");
            dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("Shell.Application"));
            dynamic archivo = shell.NameSpace(carpeta).ParseName(nombre);
            dynamic acciones = archivo.Verbs();
            for (int i = 0; i < acciones.Count; i++)
            {
                string accion = acciones.Item(i).Name;
                if (String.Equals(accion.Replace("&", "").Trim(), "Agente GAUDI Firmar", StringComparison.OrdinalIgnoreCase))
                    return true;
            }
            return false;
        }
        catch (System.Runtime.InteropServices.COMException)
        {
            return false;
        }
        catch (Microsoft.CSharp.RuntimeBinder.RuntimeBinderException)
        {
            return false;
        }
        finally
        {
            Limpiar(carpeta);
        }
    }

    private static void AbrirSoporte()
    {
        DialogResult opcion = MessageBox.Show(
            "Para instalar eSign, instalá los componentes oficiales de Firma Digital.\n\n" +
            "Sí: abrir Soporte Firma Digital para tarjeta.\n" +
            "No: abrir el sitio del BCCR para el Agente GAUDI.\n\n" +
            "Cuando terminés, volvé a ejecutar este instalador.",
            "eSign · Falta el software de Firma Digital", MessageBoxButtons.YesNoCancel, MessageBoxIcon.Information);
        if (opcion == DialogResult.Yes || opcion == DialogResult.No)
            Process.Start(new ProcessStartInfo(opcion == DialogResult.Yes ? SoporteFirmaDigital : AgenteGaudi) { UseShellExecute = true });
    }

    private static int Instalar(bool silencioso)
    {
        string carpeta = Path.Combine(Path.GetTempPath(), "eSign-Setup-" + Guid.NewGuid());
        Directory.CreateDirectory(carpeta);
        try
        {
            string ruta = Path.Combine(carpeta, "Setup.exe");
            using (Stream origen = Assembly.GetExecutingAssembly().GetManifestResourceStream("SetupVelopack"))
            using (FileStream salida = File.Create(ruta))
                origen.CopyTo(salida);
            using (Process proceso = Process.Start(new ProcessStartInfo(ruta, silencioso ? "--silent" : "") { UseShellExecute = false, WorkingDirectory = carpeta }))
            {
                proceso.WaitForExit();
                return proceso.ExitCode;
            }
        }
        finally
        {
            Limpiar(carpeta);
        }
    }

    private static void Limpiar(string carpeta)
    {
        try
        {
            if (Directory.Exists(carpeta))
                Directory.Delete(carpeta, true);
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }
}
