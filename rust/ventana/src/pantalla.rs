//! El tamaño y el lugar con que abre la ventana, para que entre entera en el monitor.

use crate::interfaz::Ventana;
use slint::{ComponentHandle, PhysicalPosition};

const DESEADO: (f64, f64) = (1280.0, 860.0);
const MINIMO: (f64, f64) = (820.0, 620.0);

/// El espacio libre de un monitor, sin la barra de tareas, y lo que ocupa el marco de la ventana. En píxeles.
#[derive(Clone, Copy, Debug)]
pub struct Monitor {
    pub origen: (i32, i32),
    pub libre: (i32, i32),
    pub marco: (i32, i32),
    pub escala: f64,
}

#[derive(Debug, PartialEq)]
struct Lugar {
    /// Sin contar el marco ni la escala.
    tamano: (f64, f64),
    minimo: (f64, f64),
    /// En píxeles, con el marco.
    posicion: (i32, i32),
}

fn ubicar(m: Monitor) -> Lugar {
    let eje = |deseado: f64, minimo: f64, origen: i32, libre: i32, marco: i32| {
        let cabe = (f64::from(libre - marco) / m.escala).floor().max(1.0);
        let tamano = deseado.min(cabe);
        let sobra = f64::from(libre - marco) - tamano * m.escala;
        (tamano, minimo.min(cabe), origen + (sobra / 2.0).max(0.0) as i32)
    };
    let x = eje(DESEADO.0, MINIMO.0, m.origen.0, m.libre.0, m.marco.0);
    let y = eje(DESEADO.1, MINIMO.1, m.origen.1, m.libre.1, m.marco.1);
    Lugar { tamano: (x.0, y.0), minimo: (x.1, y.1), posicion: (x.2, y.2) }
}

/// Antes de mostrarla. Si no se sabe cómo es el monitor, abre con el tamaño de siempre.
pub fn acomodar(ventana: &Ventana) {
    let Some(monitor) = crate::mundo::monitor().or_else(actual) else { return };
    let lugar = ubicar(monitor);
    ventana.set_ancho(lugar.tamano.0 as f32);
    ventana.set_alto(lugar.tamano.1 as f32);
    ventana.set_ancho_minimo(lugar.minimo.0 as f32);
    ventana.set_alto_minimo(lugar.minimo.1 as f32);
    ventana.window().set_position(PhysicalPosition::new(lugar.posicion.0, lugar.posicion.1));
}

/// El monitor donde está el ratón: ahí se acaba de abrir eSign.
#[cfg(windows)]
fn actual() -> Option<Monitor> {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint};
    use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, WS_EX_WINDOWEDGE, WS_OVERLAPPEDWINDOW};
    let mut raton = POINT::default();
    let mut datos = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut dpi, mut dpi_y) = (0, 0);
    let mut marco = RECT::default();
    // SAFETY: cada puntero es de una variable local que vive hasta el final, y el tamaño de la estructura está puesto.
    unsafe {
        _ = GetCursorPos(&mut raton);
        let monitor = MonitorFromPoint(raton, MONITOR_DEFAULTTOPRIMARY);
        GetMonitorInfoW(monitor, &mut datos).ok().ok()?;
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y).ok()?;
        AdjustWindowRectExForDpi(&mut marco, WS_OVERLAPPEDWINDOW, false, WS_EX_WINDOWEDGE, dpi).ok()?;
    }
    let r = datos.rcWork;
    let libre = (r.right - r.left, r.bottom - r.top);
    (dpi > 0 && libre.0 > 0 && libre.1 > 0).then(|| Monitor {
        origen: (r.left, r.top),
        libre,
        marco: (marco.right - marco.left, marco.bottom - marco.top),
        escala: f64::from(dpi) / 96.0,
    })
}

#[cfg(target_os = "macos")]
fn actual() -> Option<Monitor> {
    crate::mac::monitor()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn actual() -> Option<Monitor> {
    None
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn en(libre: (i32, i32), marco: (i32, i32), escala: f64) -> Lugar {
        ubicar(Monitor { origen: (0, 0), libre, marco, escala })
    }

    #[test]
    fn entra_en_el_monitor() {
        // Full HD al 100 %: el tamaño de siempre, centrada.
        assert_eq!(
            en((1920, 1032), (16, 39), 1.0),
            Lugar { tamano: (1280.0, 860.0), minimo: MINIMO, posicion: (312, 66) }
        );
        // Laptop de 1366 × 768.
        let l = en((1366, 720), (16, 39), 1.0);
        assert_eq!((l.tamano, l.minimo, l.posicion), ((1280.0, 681.0), MINIMO, (35, 0)));
        // Full HD al 150 %.
        assert_eq!(en((1920, 1008), (22, 56), 1.5).tamano, (1265.0, 634.0));
        // Full HD al 200 %: ni el mínimo de siempre entra.
        let l = en((1920, 984), (30, 74), 2.0);
        assert_eq!((l.tamano, l.minimo), ((945.0, 455.0), (820.0, 455.0)));
    }

    #[test]
    fn segundo_monitor() {
        let l = ubicar(Monitor { origen: (-1920, 200), libre: (1920, 1040), marco: (16, 39), escala: 1.0 });
        assert_eq!(l.posicion, (-1920 + 312, 200 + 70));
        for escala in [1.0, 1.25, 1.75, 3.0] {
            let m = Monitor { origen: (10, 20), libre: (1024, 720), marco: (16, 39), escala };
            let l = ubicar(m);
            let alto = l.posicion.1 - 20 + 39 + (l.tamano.1 * escala).ceil() as i32;
            let ancho = l.posicion.0 - 10 + 16 + (l.tamano.0 * escala).ceil() as i32;
            assert!(alto <= 720 && ancho <= 1024, "{escala}: {l:?}");
        }
    }
}
