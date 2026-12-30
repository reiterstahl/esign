//! El hilo que lee y dibuja los PDF. La ventana nunca espera por él: le pide algo y sigue.

use crate::pdfium::{Documento, Pdfium};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};

/// Qué se está pidiendo. Un pedido nuevo reemplaza al anterior del mismo lugar, y se atienden en este orden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lugar {
    Documento,
    Pagina,
    Aviso(usize),
    /// Los datos de «Mi firma» en cada formato, dentro de su diálogo.
    Firma(usize),
    Muestra(usize),
    Miniatura(usize),
}

type Trabajo = Box<dyn FnOnce(&Result<Pdfium, String>, &mut Option<Documento>) + Send>;

#[derive(Default)]
struct Cola {
    pedidos: Mutex<Vec<(Lugar, Trabajo)>>,
    aviso: Condvar,
}

#[derive(Clone)]
pub struct Dibujante(Arc<Cola>);

impl Dibujante {
    pub fn nuevo(biblioteca: PathBuf) -> Self {
        let cola = Arc::new(Cola::default());
        let propia = cola.clone();
        std::thread::Builder::new()
            .name("dibujante".into())
            .spawn(move || {
                let pdfium = Pdfium::cargar(&biblioteca);
                let mut abierto = None;
                loop {
                    let mut pedidos = propia.pedidos.lock().unwrap_or_else(PoisonError::into_inner);
                    let trabajo = loop {
                        let primero = (0..pedidos.len()).min_by_key(|i| pedidos[*i].0);
                        if let Some(i) = primero {
                            break pedidos.remove(i).1;
                        }
                        pedidos = propia.aviso.wait(pedidos).unwrap_or_else(PoisonError::into_inner);
                    };
                    drop(pedidos);
                    trabajo(&pdfium, &mut abierto);
                }
            })
            .expect("no se pudo iniciar el hilo que dibuja");
        Self(cola)
    }

    pub fn pedir(
        &self,
        lugar: Lugar,
        trabajo: impl FnOnce(&Result<Pdfium, String>, &mut Option<Documento>) + Send + 'static,
    ) {
        let mut pedidos = self.0.pedidos.lock().unwrap_or_else(PoisonError::into_inner);
        pedidos.retain(|(otro, _)| *otro != lugar);
        pedidos.push((lugar, Box::new(trabajo)));
        self.0.aviso.notify_one();
    }

    /// Olvida las páginas del documento anterior que nadie llegó a ver.
    pub fn olvidar_paginas(&self) {
        let mut pedidos = self.0.pedidos.lock().unwrap_or_else(PoisonError::into_inner);
        pedidos.retain(|(lugar, _)| !matches!(lugar, Lugar::Pagina | Lugar::Miniatura(_)));
    }
}
