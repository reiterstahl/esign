//! Con qué servicios se trabaja. El programa que se publica usa siempre los oficiales; solo la compilación de pruebas,
//! con `--features pruebas`, puede apuntar a una autoridad y una tarjeta de mentira.

use crate::pantalla::Monitor;
use esign_motor::pki::Cert;
use esign_motor::red::Red;
use esign_motor::{R, RAIZ_NACIONAL, TSA_SINPE};
use std::path::PathBuf;

#[cfg(feature = "pruebas")]
fn de_prueba(nombre: &str) -> Option<String> {
    std::env::var(format!("ESIGN_PRUEBA_{nombre}")).ok()
}

#[cfg(not(feature = "pruebas"))]
fn de_prueba(_: &str) -> Option<String> {
    None
}

pub fn modulo() -> Option<PathBuf> {
    de_prueba("MODULO").map(PathBuf::from)
}

pub fn tsa() -> String {
    de_prueba("TSA").unwrap_or_else(|| TSA_SINPE.into())
}

pub fn red() -> Red {
    Red::nueva(de_prueba("TSA").is_some())
}

/// Qué responde la búsqueda de actualizaciones donde no hay una de verdad.
#[cfg(not(windows))]
pub fn actualizacion() -> Option<String> {
    de_prueba("ACTUALIZACION")
}

/// Un monitor de «ancho x alto», sin marco ni escala.
pub fn monitor() -> Option<Monitor> {
    let texto = de_prueba("MONITOR")?;
    let (ancho, alto) = texto.split_once('x')?;
    Some(Monitor { origen: (0, 0), libre: (ancho.parse().ok()?, alto.parse().ok()?), marco: (0, 0), escala: 1.0 })
}

/// Lo que «elige» la persona donde no hay diálogos del sistema.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn elegido() -> Option<PathBuf> {
    de_prueba("ELEGIDO").map(PathBuf::from)
}

pub fn raices() -> R<Vec<Cert>> {
    Ok(vec![match de_prueba("RAIZ") {
        Some(ruta) => Cert::leer(&std::fs::read(ruta)?)?,
        None => Cert::leer(RAIZ_NACIONAL)?,
    }])
}
