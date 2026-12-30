//! «Acerca de eSign»: la versión y sus actualizaciones.

use crate::actualizar::{self, Canal, Estado as Busqueda, Modo};
use crate::app::{App, con_app, en_la_ventana};
use crate::idioma::{Idioma, t};
use crate::interfaz::{Dialogo, Estado};
use crate::mundo;
use std::time::Duration;

const INSTALADOR: &str = if cfg!(target_os = "macos") {
    "https://github.com/reiterstahl/esign/releases/latest"
} else {
    "https://github.com/reiterstahl/esign/releases/latest/download/Instalar-eSign.exe"
};
/// La pantalla de la Microsoft Store que actualiza los programas.
const TIENDA: &str = "ms-windows-store://downloadsandupdates";
/// La búsqueda de arranque espera, para no competir por disco y procesador con la ventana que se está abriendo.
const ESPERA: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct Acerca {
    /// `None` en la versión portátil.
    pub canal: Option<Canal>,
    automaticas: bool,
    estado: Option<Busqueda>,
    buscando: bool,
    porcentaje: Option<u8>,
    aviso: Option<&'static str>,
}

impl Acerca {
    pub fn nueva(canal: Option<Canal>, automaticas: bool) -> Self {
        Self { canal, automaticas, ..Self::default() }
    }

    fn texto(&self) -> String {
        if let Some(p) = self.porcentaje {
            return format!("Descargando la actualización… {p} %");
        }
        if self.buscando {
            return "Buscando actualizaciones…".into();
        }
        let texto = match (self.aviso, self.estado) {
            (Some(aviso), _) => aviso,
            _ if mundo::en_tienda() => "La Microsoft Store mantiene eSign al día.",
            _ if self.canal.is_none() => "La búsqueda de actualizaciones está disponible en la edición instalada.",
            (_, None) => "",
            (_, Some(Busqueda::AlDia)) => "Tenés la versión más reciente.",
            (_, Some(Busqueda::Disponible)) => "Hay una actualización disponible.",
            (_, Some(Busqueda::Preparada)) => "Actualización descargada.",
            (_, Some(Busqueda::EnCurso)) => "Ya hay una búsqueda en curso. Probá de nuevo en unos segundos.",
            (_, Some(Busqueda::Error | Busqueda::SinCanal)) => "No se pudo completar la búsqueda. Probá de nuevo.",
        };
        texto.into()
    }
}

impl App {
    pub fn mostrar_acerca(&self) {
        let a = &self.acerca;
        self.ver(|_, e| {
            e.set_puede_actualizar(a.canal.is_some());
            e.set_automaticas(a.automaticas);
            e.set_buscando(a.buscando);
            e.set_descargando(a.porcentaje.is_some());
            e.set_porcentaje(a.porcentaje.unwrap_or(0).into());
            e.set_estado_actualizacion(t(&a.texto()).into());
            e.set_en_tienda(mundo::en_tienda());
            e.set_idioma(Idioma::TODOS.iter().position(|i| *i == self.preferencias.idioma).unwrap_or(0) as i32);
            e.set_puede_reiniciar(!a.buscando && a.estado == Some(Busqueda::Preparada));
            let nueva = a.estado == Some(Busqueda::Disponible);
            let en_mac = mundo::en_mac();
            e.set_solo_avisa(en_mac);
            e.set_hay_novedad(en_mac && nueva);
            e.set_buscar_texto(t(if nueva { "Descargar e instalar" } else { "Buscar actualizaciones" }).into());
            let manual = (a.canal.is_none() && !mundo::en_tienda()) || a.estado == Some(Busqueda::Error);
            e.set_descarga_manual(manual && !a.buscando);
        });
    }

    fn buscar_actualizacion(&mut self, modo: Modo) {
        let Some(canal) = self.acerca.canal.clone().filter(|_| !self.acerca.buscando) else { return };
        (self.acerca.buscando, self.acerca.aviso) = (true, None);
        self.mostrar_acerca();
        std::thread::spawn(move || {
            let avance = |p| {
                en_la_ventana(move |a| {
                    // El último aviso puede llegar después del resultado.
                    if a.acerca.buscando {
                        a.acerca.porcentaje = Some(p);
                        a.mostrar_acerca();
                    }
                })
            };
            let estado = canal.buscar(modo, avance);
            en_la_ventana(move |a| {
                (a.acerca.buscando, a.acerca.porcentaje, a.acerca.estado) = (false, None, Some(estado));
                a.mostrar_acerca();
            });
        });
    }

    fn abrir_acerca(&mut self) {
        self.acerca.aviso = None;
        self.abrir_dialogo(Dialogo::Acerca);
        self.buscar_actualizacion(Modo::Consultar);
    }

    fn reiniciar_para_instalar(&mut self) {
        // Cerrar ahora perdería la firma en curso o la solicitud que espera al teléfono.
        if self.ocupado || self.sesion.is_some() || self.office.pendiente() {
            self.acerca.aviso = Some("Terminá la firma en curso antes de reiniciar.");
            return self.mostrar_acerca();
        }
        self.reiniciar = true;
        _ = slint::quit_event_loop();
    }
}

/// Desde que la ventana está abierta.
pub fn buscar_mas_tarde() {
    slint::Timer::single_shot(ESPERA, || {
        con_app(|a| {
            if (a.acerca.automaticas || mundo::en_mac()) && a.acerca.estado.is_none() {
                a.buscar_actualizacion(Modo::Automatica);
            }
        })
    });
}

pub fn conectar(e: &Estado) {
    e.on_abrir_acerca(|| con_app(App::abrir_acerca));
    // Con una versión disponible, el botón la descarga aunque las automáticas estén desactivadas: lo pide la persona.
    e.on_buscar_actualizacion(|| {
        con_app(|a| {
            let pedida = a.acerca.automaticas || a.acerca.estado == Some(Busqueda::Disponible);
            a.buscar_actualizacion(if pedida { Modo::Pedida } else { Modo::Consultar });
        })
    });
    e.on_reiniciar_para_instalar(|| con_app(App::reiniciar_para_instalar));
    e.on_descargar_instalador(|| con_app(|a| a.abrir_afuera(Some(INSTALADOR.into()))));
    e.on_abrir_tienda(|| con_app(|a| a.abrir_afuera(Some(TIENDA.into()))));
    e.on_elegir_idioma(|i| con_app(move |a| a.cambiar_idioma(Idioma::TODOS[i as usize])));
    e.on_alternar_automaticas(|| {
        con_app(|a| {
            let si = !a.acerca.automaticas;
            match actualizar::guardar_automaticas(&a.carpeta, si) {
                Ok(()) => (a.acerca.automaticas, a.acerca.aviso) = (si, None),
                Err(_) => a.acerca.aviso = Some("No se pudo guardar la preferencia."),
            }
            a.mostrar_acerca();
        })
    });
}
