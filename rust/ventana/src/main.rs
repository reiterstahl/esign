#![cfg_attr(windows, windows_subsystem = "windows")]

use esign::{app, dialogos, instancia};
use esign_motor::sistema::carpeta_datos;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

fn main() -> ExitCode {
    let archivos: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        // El otro proceso puede estar en otra carpeta.
        .map(|r| std::path::absolute(&r).unwrap_or(r))
        .collect();
    let carpeta = carpeta_datos();
    // La versión portátil no se cruza con la instalada.
    let cerrojo = match instancia::instalada().map(|_| instancia::tomar(&carpeta, "instancia.lock")) {
        Some(Ok(None)) => return pasar(&carpeta, &archivos),
        Some(Ok(cerrojo)) => cerrojo,
        _ => None,
    };
    #[cfg(windows)]
    if let Some(ejecutable) = instancia::instalada() {
        // Si no se puede, eSign funciona igual: solo falta la opción del clic derecho.
        _ = esign::menu::asegurar(&ejecutable);
    }
    if let Err(e) = app::ejecutar(carpeta, archivos, cerrojo.is_some()) {
        dialogos::avisar(&format!("eSign no pudo abrir su ventana. {e}"));
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Ya hay una ventana abierta: se le entregan los archivos y este proceso termina.
fn pasar(carpeta: &std::path::Path, archivos: &[PathBuf]) -> ExitCode {
    let espera = Duration::from_secs(if archivos.is_empty() { 5 } else { 30 });
    if instancia::enviar(carpeta, archivos, espera) {
        return ExitCode::SUCCESS;
    }
    dialogos::avisar(if archivos.is_empty() {
        "eSign ya está abierto."
    } else {
        "No se pudo pasar el PDF a la ventana de eSign que ya está abierta. Arrastralo a esa ventana."
    });
    ExitCode::FAILURE
}
