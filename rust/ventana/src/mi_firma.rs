//! «Mi firma»: la persona carga la imagen y la ubica; los datos del aviso los escribe siempre eSign.

use crate::app::{App, FORMATOS, con_app, en_la_ventana, imagen};
use crate::dialogos;
use crate::dibujante::Lugar;
use crate::idioma::t;
use crate::interfaz::{Dialogo, Estado, Muestra, VistaFirma};
use crate::pdfium::Mapa;
use esign_motor::R;
use esign_motor::aviso::{Ajustes, BYTES_MAXIMOS, Diseno, Distribucion, Estilo, FirmaPropia, preparar_imagen};
use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
use std::io::Read;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

const ID: &str = "mifirma";
/// Ancho del marco de cada formato en `dialogos.slint`.
const MARCOS: [f64; 3] = [319.0, 319.0, 160.0];

/// Lo que se está editando. No toca la firma guardada hasta que la persona elige Guardar.
#[derive(Default)]
pub struct Edicion {
    firma: Option<FirmaPropia>,
    /// Ajustes cuando empezó el arrastre.
    toma: Ajustes,
    imagen: Image,
    vistas: Rc<VecModel<VistaFirma>>,
    preparando: bool,
}

fn leer_imagen(ruta: &Path, ajustes: Ajustes) -> R<(FirmaPropia, Mapa)> {
    let mut contenido = Vec::new();
    // Un byte más que el máximo alcanza para saber que se pasa.
    std::fs::File::open(ruta)?.take(BYTES_MAXIMOS as u64 + 1).read_to_end(&mut contenido)?;
    let firma = FirmaPropia::nueva(preparar_imagen(&contenido)?, ajustes)?;
    let mapa = mapa(&firma)?;
    Ok((firma, mapa))
}

fn mapa(firma: &FirmaPropia) -> R<Mapa> {
    let (ancho, alto, datos) = firma.pixeles()?;
    Ok(Mapa { ancho, alto, datos })
}

impl App {
    fn editar_mi_firma(&mut self) {
        let firma = self.firma.as_deref().cloned();
        let trazo = firma.as_ref().and_then(|f| mapa(f).ok()).map(|m| imagen(&m)).unwrap_or_default();
        self.edicion = Edicion { firma, imagen: trazo, ..Default::default() };
        self.edicion.vistas.set_vec(vec![VistaFirma::default(); FORMATOS.len()]);
        self.abrir_dialogo(Dialogo::MiFirma);
        self.pedir_fondos();
    }

    /// Los datos del aviso, que cambian cuando la firma pasa de arriba a la izquierda.
    fn pedir_fondos(&self) {
        let Some(firma) = &self.edicion.firma else { return };
        let fondo = Arc::new(firma.sin_trazo());
        for (i, formato) in FORMATOS.into_iter().enumerate() {
            let diseno = Diseno { estilo: Estilo::MiFirma(fondo.clone()), formato };
            // Un pelo menos, para que al redondear hacia arriba no sobre un píxel y haya que achicar el texto.
            let escala = (MARCOS[i] * self.densidad() - 0.01) / formato.medidas().0;
            self.pedir_aviso(Lugar::Firma(i), diseno, self.datos_de_muestra(), escala, move |app, fondo| {
                if let Some(v) = app.edicion.vistas.row_data(i) {
                    app.edicion.vistas.set_row_data(i, VistaFirma { fondo, ..v });
                }
            });
        }
    }

    pub fn mostrar_firma(&self) {
        let e = &self.edicion;
        if let Some(firma) = &e.firma {
            for (i, formato) in FORMATOS.into_iter().enumerate() {
                let ((x, y, ancho, alto), (total_ancho, total_alto)) = (firma.ubicar(formato), formato.medidas());
                if let Some(v) = e.vistas.row_data(i) {
                    let nueva = VistaFirma {
                        fondo: v.fondo.clone(),
                        x: (x / total_ancho) as f32,
                        y: (y / total_alto) as f32,
                        ancho: (ancho / total_ancho) as f32,
                        alto: (alto / total_alto) as f32,
                    };
                    if nueva != v {
                        e.vistas.set_row_data(i, nueva);
                    }
                }
            }
        }
        self.ver(|_, estado| {
            estado.set_firma_lista(e.firma.is_some());
            let boton = match (e.preparando, &e.firma) {
                (true, _) => "Preparando la imagen…",
                (_, Some(_)) => "Cambiar imagen",
                _ => "Elegir imagen",
            };
            estado.set_firma_boton(t(boton).into());
            estado.set_firma_imagen(e.imagen.clone());
            estado.set_firma_vistas(ModelRc::from(e.vistas.clone()));
            let a = e.firma.as_ref().map(|f| f.ajustes).unwrap_or_default();
            estado.set_firma_tamano(a.tamano as f32);
            estado.set_firma_distribucion((a.distribucion == Distribucion::Izquierda).into());
        });
    }

    fn cambiar_firma(&mut self, cambio: impl FnOnce(&mut FirmaPropia, Ajustes)) {
        let toma = self.edicion.toma;
        if let Some(firma) = self.edicion.firma.as_mut().filter(|_| !self.ocupado) {
            cambio(firma, toma);
            self.mostrar_firma();
        }
    }

    fn cargar_imagen(&mut self, ruta: std::path::PathBuf) {
        let ajustes = self.edicion.firma.as_ref().map(|f| f.ajustes).unwrap_or_default();
        self.edicion.preparando = true;
        self.error_dialogo.clear();
        self.ocupar(None);
        std::thread::spawn(move || {
            let resultado = leer_imagen(&ruta, ajustes).map_err(|e| e.to_string());
            en_la_ventana(move |app| {
                app.edicion.preparando = false;
                app.desocupar();
                match resultado {
                    Ok((firma, mapa)) => {
                        (app.edicion.firma, app.edicion.imagen) = (Some(firma), imagen(&mapa));
                        app.pedir_fondos();
                    }
                    Err(e) => app.error_dialogo = e,
                }
                app.mostrar();
            });
        });
    }

    fn guardar_firma(&mut self) {
        let Some(firma) = self.edicion.firma.as_ref().filter(|_| !self.ocupado) else { return };
        match firma.guardar(&self.carpeta) {
            Ok(()) => {
                self.firma = self.edicion.firma.take().map(Arc::new);
                self.firma_cambiada();
            }
            Err(e) => {
                self.error_dialogo = format!("No se pudo guardar tu firma. {e}");
                self.mostrar();
            }
        }
    }

    fn quitar_firma(&mut self) {
        if self.ocupado {
            return;
        }
        match FirmaPropia::eliminar(&self.carpeta) {
            Ok(()) => {
                self.firma = None;
                self.firma_cambiada();
            }
            Err(e) => {
                self.error_dialogo = format!("No se pudo quitar tu firma. {e}");
                self.mostrar();
            }
        }
    }

    /// Agrega o quita «Mi firma» de los estilos y vuelve a dibujar lo que la use.
    fn firma_cambiada(&mut self) {
        let hay = self.firma.is_some();
        match self.estilos.iter().position(|(id, _)| id == ID) {
            None if hay => {
                self.estilos.push((ID.into(), "Mi firma".into()));
                self.muestras.push(Muestra { nombre: t("Mi firma").into(), ..Default::default() });
            }
            Some(i) if !hay => {
                self.estilos.remove(i);
                self.muestras.remove(i);
            }
            _ => {}
        }
        self.olvidar_estilo(ID, hay);
        self.edicion = Edicion::default();
        self.cerrar_dialogo();
        if hay {
            self.elegir(|p| p.estilo = ID.into());
        } else if self.preferencias.estilo == ID {
            self.elegir(|p| p.estilo = "roseta".into());
        }
    }
}

fn elegir_imagen() {
    let listo = |a: &App| (!a.ocupado && a.dialogo == Dialogo::MiFirma).then(|| a.ventana()).flatten();
    let Some(ventana) = App::mirar(listo) else { return };
    if let Some(ruta) = dialogos::abrir_uno(ventana.window(), dialogos::IMAGENES, None) {
        con_app(move |a| a.cargar_imagen(ruta));
    }
}

pub fn conectar(e: &Estado) {
    e.on_mi_firma(|| con_app(App::editar_mi_firma));
    e.on_firma_elegir(|| slint::Timer::single_shot(std::time::Duration::ZERO, elegir_imagen));
    e.on_firma_tomar(|| con_app(|a| a.edicion.toma = a.edicion.firma.as_ref().map(|f| f.ajustes).unwrap_or_default()));
    e.on_firma_arrastrar(|i, dx, dy| {
        let formato = FORMATOS[i as usize];
        let (ancho, alto) = formato.medidas();
        con_app(move |a| a.cambiar_firma(|f, toma| f.mover(formato, toma, f64::from(dx) * ancho, f64::from(dy) * alto)));
    });
    e.on_firma_paso(|x, y, largo| {
        let paso = if largo { 0.2 } else { 0.05 };
        con_app(move |a| {
            a.cambiar_firma(|f, _| {
                f.ajustes.horizontal = (f.ajustes.horizontal + f64::from(x) * paso).clamp(0.0, 1.0);
                f.ajustes.vertical = (f.ajustes.vertical + f64::from(y) * paso).clamp(0.0, 1.0);
            });
        })
    });
    e.on_firma_agrandar(|cuanto| {
        con_app(move |a| {
            a.cambiar_firma(|f, _| f.ajustes.tamano = (f.ajustes.tamano + f64::from(cuanto)).clamp(0.5, 1.0));
        })
    });
    e.on_firma_distribuir(|i| {
        let distribucion = if i == 1 { Distribucion::Izquierda } else { Distribucion::Arriba };
        con_app(move |a| {
            a.cambiar_firma(|f, _| f.ajustes.distribucion = distribucion);
            a.pedir_fondos();
        })
    });
    e.on_firma_guardar(|| con_app(App::guardar_firma));
    e.on_firma_quitar(|| con_app(App::quitar_firma));
}
