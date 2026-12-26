//! Mide la apertura de eSign desde afuera: cuándo aparece la ventana y cuándo se ve el botón «Abrir PDFs».
//!
//! No usa nada de lo que informe eSign: mira la pantalla y busca el color del botón, que no aparece antes en la ventana.

use crate::{R, falla};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetWindowThreadProcessId, HWND_TOPMOST, IsWindowVisible, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SetWindowPos,
};
use windows::core::BOOL;

/// El color del botón principal en los temas claro y oscuro (web/app.css).
const BOTON: [u32; 2] = [0x1f5138, 0xd8e9dc];
/// Más que cualquier letra o icono del mismo color, menos que el botón.
const PIXELES: usize = 1200;
const ESPERA: Duration = Duration::from_secs(60);

struct Proceso {
    pid: u32,
    padre: u32,
    nombre: String,
}

fn procesos() -> R<Vec<Proceso>> {
    let mut v = Vec::new();
    unsafe {
        let foto = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut hay = Process32FirstW(foto, &mut e).is_ok();
        while hay {
            let fin = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            let nombre = String::from_utf16_lossy(&e.szExeFile[..fin]);
            v.push(Proceso { pid: e.th32ProcessID, padre: e.th32ParentProcessID, nombre });
            hay = Process32NextW(foto, &mut e).is_ok();
        }
        _ = CloseHandle(foto);
    }
    Ok(v)
}

/// El proceso que se abrió y todos los que abrió él, como los de WebView2.
fn familia(raiz: u32) -> R<HashSet<u32>> {
    let todos = procesos()?;
    let mut pids = HashSet::from([raiz]);
    loop {
        let antes = pids.len();
        for p in &todos {
            if pids.contains(&p.padre) {
                pids.insert(p.pid);
            }
        }
        if pids.len() == antes {
            return Ok(pids);
        }
    }
}

fn memoria(pids: &HashSet<u32>) -> usize {
    let mut total = 0;
    for pid in pids {
        unsafe {
            let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, *pid) else { continue };
            let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
            let tamano = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            if GetProcessMemoryInfo(p, (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(), tamano).is_ok() {
                total += m.PrivateUsage;
            }
            _ = CloseHandle(p);
        }
    }
    total
}

fn ventana(pid: u32) -> Option<HWND> {
    struct Busqueda(u32, Option<HWND>);
    unsafe extern "system" fn mirar(v: HWND, dato: LPARAM) -> BOOL {
        let b = unsafe { &mut *(dato.0 as *mut Busqueda) };
        let (mut pid, mut r) = (0, RECT::default());
        unsafe {
            GetWindowThreadProcessId(v, Some(&mut pid));
            if pid == b.0
                && IsWindowVisible(v).as_bool()
                && GetClientRect(v, &mut r).is_ok()
                && r.right > 200
                && r.bottom > 200
            {
                b.1 = Some(v);
            }
        }
        BOOL::from(b.1.is_none())
    }
    let mut b = Busqueda(pid, None);
    unsafe { _ = EnumWindows(Some(mirar), LPARAM(&raw mut b as isize)) };
    b.1
}

/// Cuántos píxeles de la ventana tienen alguno de los colores, tal como se ven en la pantalla.
fn contar(v: HWND, colores: &[u32], pixeles: &mut Vec<u32>) -> R<usize> {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(v, &mut r)?;
        let mut origen = windows::Win32::Foundation::POINT::default();
        _ = windows::Win32::Graphics::Gdi::ClientToScreen(v, &mut origen);
        let (ancho, alto) = (r.right, r.bottom);
        if ancho <= 0 || alto <= 0 {
            return Ok(0);
        }
        pixeles.resize(ancho as usize * alto as usize, 0);
        let pantalla = GetDC(None);
        let dc = CreateCompatibleDC(Some(pantalla));
        let mapa = CreateCompatibleBitmap(pantalla, ancho, alto);
        let previo = SelectObject(dc, mapa.into());
        let copiado = BitBlt(dc, 0, 0, ancho, alto, Some(pantalla), origen.x, origen.y, SRCCOPY);
        SelectObject(dc, previo);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: ancho,
                biHeight: -alto,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let filas = GetDIBits(dc, mapa, 0, alto as u32, Some(pixeles.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        _ = DeleteObject(mapa.into());
        _ = DeleteDC(dc);
        ReleaseDC(None, pantalla);
        copiado?;
        if filas == 0 {
            return falla("No se pudo leer la pantalla.");
        }
    }
    let cerca = |a: u32, b: u32| (0..3).all(|i| (a >> (8 * i) & 255).abs_diff(b >> (8 * i) & 255) <= 2);
    Ok(pixeles.iter().filter(|p| colores.iter().any(|c| cerca(**p, *c))).count())
}

struct Corrida {
    ventana: f64,
    lista: f64,
    memoria: f64,
}

fn abrir(exe: &PathBuf, colores: &[u32]) -> R<Corrida> {
    let reloj = Instant::now();
    let mut hijo = Command::new(exe).spawn().map_err(|e| format!("No se pudo abrir {}: {e}", exe.display()))?;
    let medir = || -> R<Corrida> {
        let (mut vista, mut pixeles) = (None, Vec::new());
        while reloj.elapsed() < ESPERA {
            if let Some(v) = ventana(hijo.id()) {
                if vista.is_none() {
                    vista = Some(reloj.elapsed());
                    // Encima de todo, para que otra ventana no tape el botón.
                    unsafe {
                        _ = SetWindowPos(v, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)
                    };
                }
                let antes = reloj.elapsed();
                if contar(v, colores, &mut pixeles)? >= PIXELES {
                    std::thread::sleep(Duration::from_secs(1));
                    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
                    let mb = memoria(&familia(hijo.id())?) as f64 / 1048576.0;
                    return Ok(Corrida { ventana: ms(vista.unwrap_or(antes)), lista: ms(antes), memoria: mb });
                }
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        falla("No se vio el botón «Abrir PDFs» en 60 segundos.")
    };
    let resultado = medir();
    // Solo se cierra lo que se abrió acá, con sus propios procesos.
    let propios = familia(hijo.id())?;
    _ = Command::new("taskkill").args(["/PID", &hijo.id().to_string(), "/T", "/F"]).output();
    _ = hijo.kill();
    _ = hijo.wait();
    let limite = Instant::now() + Duration::from_secs(10);
    while Instant::now() < limite && procesos()?.iter().any(|p| propios.contains(&p.pid)) {
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(700));
    resultado
}

fn mediana(mut v: Vec<f64>) -> (f64, f64, f64) {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    let medio = if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 };
    (medio, v[0], v[n - 1])
}

pub fn medir(exe: Option<PathBuf>, corridas: usize, color: Option<u32>) -> R<()> {
    let exe = match exe {
        Some(e) => e,
        None => PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Falta LOCALAPPDATA.")?)
            .join(r"Reiterstahl.eSign\current\eSign.exe"),
    };
    if !exe.is_file() {
        return falla("No se encontró eSign instalado. Indicá la ruta con --exe.");
    }
    if corridas < 2 {
        return falla("Hacen falta al menos 2 corridas: la primera se informa aparte.");
    }
    let nombre = exe.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    if procesos()?.iter().any(|p| p.nombre.to_lowercase() == nombre) {
        return falla("eSign está abierto. Cerralo y volvé a medir.");
    }
    unsafe { _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let colores = color.map_or(BOTON.to_vec(), |c| vec![c]);
    println!("Voy a abrir y cerrar eSign {corridas} veces. No uses el equipo hasta que termine.\n");
    let mut v = Vec::new();
    for n in 1..=corridas {
        let c = abrir(&exe, &colores)?;
        println!("  {n:>2}. ventana {:>6.0} ms · lista {:>6.0} ms · memoria {:>4.0} MB", c.ventana, c.lista, c.memoria);
        v.push(c);
    }
    let primera = v.remove(0);
    let mut t = String::new();
    writeln!(t, "Apertura de eSign, {} corridas después de la primera (mediana, mínimo y máximo)\n", v.len())?;
    for (que, unidad, valores) in [
        ("Aparece la ventana", "ms", v.iter().map(|c| c.ventana).collect::<Vec<_>>()),
        ("Lista para usar", "ms", v.iter().map(|c| c.lista).collect()),
        ("Memoria privada", "MB", v.iter().map(|c| c.memoria).collect()),
    ] {
        let (m, a, b) = mediana(valores);
        writeln!(t, "  {que:<20}{m:>6.0} {unidad}   ({a:.0}-{b:.0})")?;
    }
    writeln!(t, "  Primera apertura    {:>6.0} ms hasta quedar lista", primera.lista)?;
    println!("\n{t}");
    let archivo = "medicion-esign.txt";
    if std::fs::write(archivo, &t).is_ok() {
        println!("Quedó guardado en {archivo}.");
    }
    Ok(())
}
