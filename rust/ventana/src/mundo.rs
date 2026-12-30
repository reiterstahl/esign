//! Con qué servicios se trabaja. El programa que se publica usa siempre los oficiales; solo la compilación de pruebas,
//! con `--features pruebas`, puede apuntar a una autoridad y una tarjeta de mentira.

use crate::pantalla::Monitor;
use esign_motor::pki::Cert;
use esign_motor::red::Red;
use esign_motor::{R, RAIZ_NACIONAL, TSA_SINPE};
use std::path::{Path, PathBuf};

#[cfg(feature = "pruebas")]
fn de_prueba(nombre: &str) -> Option<String> {
    std::env::var(format!("ESIGN_PRUEBA_{nombre}")).ok()
}

#[cfg(not(feature = "pruebas"))]
fn de_prueba(_: &str) -> Option<String> {
    None
}

/// Si eSign se comporta como en macOS. Las pruebas de Linux también lo revisan.
pub fn en_mac() -> bool {
    cfg!(target_os = "macos") || de_prueba("MAC").is_some()
}

/// Si eSign vino de la Microsoft Store.
pub fn en_tienda() -> bool {
    crate::tienda::familia().is_some() || de_prueba("TIENDA").is_some()
}

/// El idioma del sistema, en las pruebas.
pub fn idioma() -> Option<String> {
    de_prueba("IDIOMA")
}

/// Si está el software oficial: el de la tarjeta o el Agente GAUDI.
pub fn hay_con_que_firmar() -> bool {
    let tarjeta = modulo().map_or_else(esign_motor::tarjeta::controladores, |m| vec![m]).iter().any(|r| r.is_file());
    #[cfg(target_os = "macos")]
    let gaudi = crate::mac::agente_instalado;
    #[cfg(windows)]
    // Ante la duda no se avisa: decir que falta algo que está instalado confunde más.
    let gaudi = || esign_motor::sistema::hay_agente(&crate::tienda::carpeta_datos()).unwrap_or(true);
    #[cfg(not(any(windows, target_os = "macos")))]
    let gaudi = || de_prueba("AGENTE").is_some();
    tarjeta || gaudi()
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

/// Le entrega la copia al Agente GAUDI. En Linux no hay agente: las capturas hacen como si lo hubiera.
pub fn iniciar_gaudi(copia: &Path) -> bool {
    de_prueba("AGENTE").is_some() || esign_motor::sistema::iniciar_gaudi(copia)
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
