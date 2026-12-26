//! El motor de eSign: avisos visibles y firma de documentos, sin interfaz.

pub mod aviso;
mod cambios;
mod cms_pades;
pub mod firmar;
pub mod gaudi;
pub mod office;
pub mod pagina;
pub mod pdf;
pub mod persona;
pub mod pki;
pub mod red;
pub mod sistema;
pub mod tarjeta;
pub mod xml;
mod zip;

use std::error::Error;
use std::time::{SystemTime, UNIX_EPOCH};

pub type R<T> = Result<T, Box<dyn Error>>;

pub fn falla<T>(mensaje: impl Into<String>) -> R<T> {
    Err(mensaje.into().into())
}

pub fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub const RAIZ_NACIONAL: &[u8] = include_bytes!("../../certificados/raiz-nacional-cr.pem");
pub const TSA_SINPE: &str = "http://tsa.sinpe.fi.cr/tsahttp/";
