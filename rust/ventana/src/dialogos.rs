//! Los diálogos del sistema para elegir archivos.

#[cfg(any(windows, target_os = "macos"))]
use crate::idioma::t;
use std::path::{Path, PathBuf};

pub type Filtro = (&'static str, &'static [&'static str]);
pub const PDF: Filtro = ("Documentos PDF", &["pdf"]);
pub const OFFICE: Filtro = ("Documentos de Office", &["docx", "xlsx", "pptx"]);
pub const IMAGENES: Filtro = ("Imágenes PNG o JPG", &["png", "jpg", "jpeg"]);

#[cfg(any(windows, target_os = "macos"))]
fn dialogo(ventana: &slint::Window, (nombre, extensiones): Filtro, carpeta: Option<&Path>) -> rfd::FileDialog {
    let d = rfd::FileDialog::new().set_parent(&ventana.window_handle()).add_filter(t(nombre), extensiones);
    match carpeta {
        Some(c) => d.set_directory(c),
        None => d,
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub fn abrir_varios(v: &slint::Window, filtro: Filtro, carpeta: Option<&Path>) -> Vec<PathBuf> {
    dialogo(v, filtro, carpeta).pick_files().unwrap_or_default()
}

#[cfg(any(windows, target_os = "macos"))]
pub fn abrir_uno(v: &slint::Window, filtro: Filtro, carpeta: Option<&Path>) -> Option<PathBuf> {
    dialogo(v, filtro, carpeta).pick_file()
}

#[cfg(any(windows, target_os = "macos"))]
pub fn guardar(v: &slint::Window, filtro: Filtro, propuesta: &Path) -> Option<PathBuf> {
    let nombre = propuesta.file_name().unwrap_or_default().to_string_lossy();
    dialogo(v, filtro, propuesta.parent()).set_file_name(nombre).save_file()
}

/// Un aviso del sistema, para cuando no hay ventana.
#[cfg(any(windows, target_os = "macos"))]
pub fn avisar(mensaje: &str) {
    rfd::MessageDialog::new().set_title("eSign").set_description(t(mensaje)).show();
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn avisar(mensaje: &str) {
    eprintln!("{mensaje}");
}

// Linux solo se usa para compilar y probar las cuentas.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn abrir_varios(_: &slint::Window, _: Filtro, _: Option<&Path>) -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn abrir_uno(_: &slint::Window, _: Filtro, _: Option<&Path>) -> Option<PathBuf> {
    crate::mundo::elegido()
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn guardar(_: &slint::Window, _: Filtro, _: &Path) -> Option<PathBuf> {
    None
}
