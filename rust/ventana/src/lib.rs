//! eSign: la ventana.

pub mod acerca;
pub mod actualizar;
pub mod app;
pub mod con_gaudi;
pub mod con_office;
pub mod con_tarjeta;
pub mod dialogos;
pub mod dibujante;
pub mod formularios;
pub mod guardado;
pub mod idioma;
pub mod instancia;
pub mod lugar;
#[cfg(target_os = "macos")]
mod mac;
pub mod menu;
pub mod mi_firma;
pub mod mundo;
pub mod pantalla;
pub mod pdfium;
pub mod recientes;
pub mod tienda;

mod interfaz {
    #![allow(clippy::all)]
    slint::include_modules!();
}
