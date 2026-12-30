# Velopack escribe la identidad de su Setup.exe por su cuenta: como empresa pone el packId y no pone OriginalFilename.
# Le copia los datos de otro ejecutable. El paquete viaja pegado al final de Setup.exe y Windows lo pierde al cambiar
# los recursos, así que se separa antes y se vuelve a pegar después.
param(
    [Parameter(Mandatory)][string]$Setup,
    [Parameter(Mandatory)][string]$Modelo
)

$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;

public static class IdentidadSetup
{
    // La marca que Velopack busca dentro de Setup.exe. Los 16 bytes anteriores dicen dónde empieza el paquete y cuánto mide.
    static readonly byte[] Marca = {
        0x94, 0xf0, 0xb1, 0x7b, 0x68, 0x93, 0xe0, 0x29, 0x37, 0xeb, 0x34, 0xef, 0x53, 0xaa, 0xe7, 0xd4,
        0x2b, 0x54, 0xf5, 0x70, 0x7e, 0xf5, 0xd6, 0xf5, 0x78, 0x54, 0x98, 0x3e, 0x5e, 0x94, 0xed, 0x7d };
    static readonly IntPtr Version = (IntPtr)16, Primero = (IntPtr)1;

    delegate bool PorIdioma(IntPtr modulo, IntPtr tipo, IntPtr nombre, ushort idioma, IntPtr dato);
    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr LoadLibraryExW(string ruta, IntPtr cero, uint modo);
    [DllImport("kernel32", SetLastError = true)] static extern bool FreeLibrary(IntPtr modulo);
    [DllImport("kernel32", SetLastError = true)] static extern IntPtr FindResourceW(IntPtr modulo, IntPtr nombre, IntPtr tipo);
    [DllImport("kernel32", SetLastError = true)] static extern IntPtr LoadResource(IntPtr modulo, IntPtr recurso);
    [DllImport("kernel32", SetLastError = true)] static extern IntPtr LockResource(IntPtr datos);
    [DllImport("kernel32", SetLastError = true)] static extern uint SizeofResource(IntPtr modulo, IntPtr recurso);
    [DllImport("kernel32", SetLastError = true)] static extern bool EnumResourceLanguagesW(IntPtr modulo, IntPtr tipo, IntPtr nombre, PorIdioma cada, IntPtr dato);
    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr BeginUpdateResourceW(string ruta, bool borrar);
    [DllImport("kernel32", SetLastError = true)] static extern bool UpdateResourceW(IntPtr cambio, IntPtr tipo, IntPtr nombre, ushort idioma, byte[] datos, uint largo);
    [DllImport("kernel32", SetLastError = true)] static extern bool EndUpdateResourceW(IntPtr cambio, bool descartar);

    static void Exigir(bool bien) { if (!bien) throw new Win32Exception(); }

    static T Con<T>(string ruta, Func<IntPtr, T> hacer)
    {
        IntPtr modulo = LoadLibraryExW(ruta, IntPtr.Zero, 2); // solo como datos: no se ejecuta
        Exigir(modulo != IntPtr.Zero);
        try { return hacer(modulo); } finally { FreeLibrary(modulo); }
    }

    static byte[] Leer(string ruta)
    {
        return Con(ruta, modulo => {
            IntPtr recurso = FindResourceW(modulo, Primero, Version);
            Exigir(recurso != IntPtr.Zero);
            byte[] datos = new byte[SizeofResource(modulo, recurso)];
            Marshal.Copy(LockResource(LoadResource(modulo, recurso)), datos, 0, datos.Length);
            return datos;
        });
    }

    static ushort Idioma(string ruta)
    {
        return Con(ruta, modulo => {
            int cuantos = 0; ushort idioma = 0;
            Exigir(EnumResourceLanguagesW(modulo, Version, Primero, (m, t, n, i, d) => { cuantos++; idioma = i; return true; }, IntPtr.Zero));
            if (cuantos != 1) throw new InvalidDataException("Setup.exe tiene " + cuantos + " identidades.");
            return idioma;
        });
    }

    static int Buscar(byte[] datos)
    {
        int hallada = -1;
        for (int i = Array.IndexOf(datos, Marca[0]); i >= 0 && i <= datos.Length - Marca.Length; i = Array.IndexOf(datos, Marca[0], i + 1))
        {
            int j = 1;
            while (j < Marca.Length && datos[i + j] == Marca[j]) j++;
            if (j < Marca.Length) continue;
            if (hallada >= 0) throw new InvalidDataException("Setup.exe tiene la marca de Velopack repetida.");
            hallada = i;
        }
        if (hallada < 16) throw new InvalidDataException("Setup.exe no tiene la marca de Velopack.");
        return hallada;
    }

    static void Cambiar(string setup, byte[] identidad)
    {
        ushort idioma = Idioma(setup);
        IntPtr cambio = BeginUpdateResourceW(setup, false);
        Exigir(cambio != IntPtr.Zero);
        Exigir(UpdateResourceW(cambio, Version, Primero, idioma, identidad, (uint)identidad.Length));
        Exigir(EndUpdateResourceW(cambio, false));
    }

    public static void Completar(string setup, string modelo)
    {
        byte[] todo = File.ReadAllBytes(setup);
        int marca = Buscar(todo);
        long inicio = BitConverter.ToInt64(todo, marca - 16), largo = BitConverter.ToInt64(todo, marca - 8);
        if (inicio <= marca || largo <= 0 || inicio + largo != todo.Length)
            throw new InvalidDataException("El paquete no está al final de Setup.exe.");

        byte[] identidad = Leer(modelo);
        for (int intento = 1; ; intento++)
        {
            using (FileStream salida = File.Create(setup)) salida.Write(todo, 0, (int)inicio);
            try { Cambiar(setup, identidad); break; }
            catch (Win32Exception) { if (intento == 5) throw; } // el antivirus puede tener abierto el archivo recién escrito
            System.Threading.Thread.Sleep(1000);
        }

        byte[] programa = File.ReadAllBytes(setup);
        BitConverter.GetBytes((long)programa.Length).CopyTo(programa, Buscar(programa) - 16);
        using (FileStream salida = File.Create(setup))
        {
            salida.Write(programa, 0, programa.Length);
            salida.Write(todo, (int)inicio, (int)largo);
        }
    }
}
'@
[IdentidadSetup]::Completar((Resolve-Path -LiteralPath $Setup).Path, (Resolve-Path -LiteralPath $Modelo).Path)
