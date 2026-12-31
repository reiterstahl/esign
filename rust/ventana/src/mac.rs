//! Lo que solo existe en macOS.

use crate::idioma::en_ingles;
use crate::pantalla::Monitor;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{NSApplication, NSScreen, NSWindow, NSWindowStyleMask, NSWorkspace};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

const AGENTE_GAUDI: &str = "com.bccr.Firmador-BCCR-Bmac.CFBundleIdentifier";

pub fn agente_instalado() -> bool {
    NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(AGENTE_GAUDI))
        .is_some()
}

/// La pantalla con el teclado, sin la barra de menús ni el Dock.
pub fn monitor() -> Option<Monitor> {
    let hilo = MainThreadMarker::new()?;
    let pantalla = NSScreen::mainScreen(hilo)?;
    // macOS mide desde abajo y siempre contra la primera pantalla.
    let alto = NSScreen::screens(hilo).firstObject()?.frame().size.height;
    let (libre, escala) = (pantalla.visibleFrame(), pantalla.backingScaleFactor());
    let contenido = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 100.0));
    let estilo = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable;
    let marco = NSWindow::frameRectForContentRect_styleMask(contenido, estilo, hilo).size;
    let px = |puntos: f64| (puntos * escala).round() as i32;
    (libre.size.width > 0.0 && libre.size.height > 0.0).then(|| Monitor {
        origen: (px(libre.origin.x), px(alto - libre.origin.y - libre.size.height)),
        libre: (px(libre.size.width), px(libre.size.height)),
        marco: (px(marco.width - 100.0), px(marco.height - 100.0)),
        escala,
    })
}

/// El menú que pone Slint al activarse la ventana está en inglés, y su «Salir» cierra eSign aunque haya una firma en curso.
pub fn menu() {
    const TITULOS: [(&str, &str); 6] = [
        ("About eSign", "Acerca de eSign"),
        ("Services", "Servicios"),
        ("Hide eSign", "Ocultar eSign"),
        ("Hide Others", "Ocultar otros"),
        ("Show All", "Mostrar todo"),
        ("Quit eSign", SALIR),
    ];
    const SALIR: &str = "Salir de eSign";
    let Some(hilo) = MainThreadMarker::new() else { return };
    let programa = NSApplication::sharedApplication(hilo);
    let Some(menu) = programa.mainMenu().and_then(|m| m.itemAtIndex(0)).and_then(|i| i.submenu()) else { return };
    for uno in menu.itemArray() {
        let titulo = uno.title().to_string();
        // Puede estar en cualquiera de los dos, si la persona ya cambió el idioma.
        let Some((ingles, espanol)) = TITULOS.into_iter().find(|(i, e)| *i == titulo || *e == titulo) else { continue };
        if espanol == SALIR {
            // Igual que el botón rojo de la ventana: pregunta antes si se puede cerrar.
            if let Some(ventana) = programa.windows().firstObject() {
                // SAFETY: NSWindow tiene ese método con esa forma, y vive tanto como el programa.
                unsafe {
                    uno.setTarget(Some(&ventana));
                    uno.setAction(Some(sel!(performClose:)));
                }
            }
        }
        uno.setTitle(&NSString::from_str(if en_ingles() { ingles } else { espanol }));
    }
}
