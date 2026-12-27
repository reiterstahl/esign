//! Firmar PDF con el teléfono, por medio del Agente GAUDI.

use crate::app::{App, Hecho, con_app, en_la_ventana, partes};
use crate::dialogos;
use crate::formularios::{cedula, nombre_libre};
use crate::guardado::{TIPOS, guardar_persona};
use crate::interfaz::{Dialogo, Pantalla};
use crate::mundo;
use esign_motor::gaudi::{self, Pedido, Respuesta};
use esign_motor::pagina::Recuadro;
use esign_motor::persona::Persona;
use esign_motor::sistema::{self, Copia};
use esign_motor::{R, ahora, falla};
use sha2::{Digest, Sha256};
use slint::ComponentHandle;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub const PASOS: [(&str, &str); 3] = if cfg!(target_os = "macos") {
    [
        ("Copia preparada", "Se muestra en el Finder."),
        (
            "Firma en el Agente GAUDI",
            "Elegí Firmar en el agente (Control + Option + F), arrastrá la copia y aprobá en tu teléfono.",
        ),
        ("Comprobación", "Empieza cuando guardás la copia firmada en la misma carpeta."),
    ]
} else {
    [
        ("Copia preparada", "El aviso ya está en el documento."),
        ("Aprobación en GAUDI", "Buscá la solicitud en tu teléfono."),
        ("Comprobación", "Empieza cuando GAUDI guarda la copia firmada."),
    ]
};
const CADA: Duration = Duration::from_secs(2);

/// Una copia que está esperando la aprobación.
pub struct Sesion {
    pub archivo: usize,
    origen: PathBuf,
    preparado: Vec<u8>,
    copia: Copia,
    persona: Persona,
    conserva_etiquetas: bool,
}

pub struct LoteGaudi {
    pub documentos: Vec<usize>,
    pub indice: usize,
}

enum Revision {
    Pendiente,
    Firmada { destino: PathBuf, hora: u64, del_documento: bool },
}

fn revisar(s: &Sesion, archivo: &Path, estable: bool) -> R<Revision> {
    let firmado = if estable {
        match sistema::leer_estable(archivo) {
            Ok(Some(contenido)) => contenido,
            // GAUDI todavía lo está escribiendo.
            _ => return Ok(Revision::Pendiente),
        }
    } else {
        std::fs::read(archivo).map_err(|_| "No se pudo leer el archivo firmado.")?
    };
    match gaudi::verificar(&s.preparado, &firmado, &s.persona, &mundo::raices()?)? {
        Respuesta::Pendiente(_) if estable => Ok(Revision::Pendiente),
        Respuesta::Pendiente(motivo) => falla(motivo),
        Respuesta::Firmada(f) => {
            let destino = nombre_libre(&s.origen, "-firmado-gaudi");
            s.copia.publicar(&firmado, &destino)?;
            Ok(Revision::Firmada { destino, hora: f.hora, del_documento: f.sello_del_documento })
        }
    }
}

/// GAUDI puede firmar la misma copia o dejar otra al lado, con otro nombre.
fn revisar_carpeta(s: &Sesion) -> R<Revision> {
    let mut otros: Vec<PathBuf> = std::fs::read_dir(s.copia.carpeta())?
        .flatten()
        .map(|e| e.path())
        .filter(|r| *r != s.copia.archivo && r.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")))
        .collect();
    otros.sort();
    let mut error = None;
    for archivo in std::iter::once(&s.copia.archivo).chain(&otros) {
        // Mientras no crezca, no hay nada nuevo que revisar.
        if !std::fs::metadata(archivo).is_ok_and(|m| m.len() > s.preparado.len() as u64) {
            continue;
        }
        match revisar(s, archivo, true) {
            Ok(Revision::Pendiente) => {}
            Ok(lista) => return Ok(lista),
            Err(e) => error = error.or(Some(e)),
        }
    }
    error.map_or(Ok(Revision::Pendiente), Err)
}

/// Fecha y hora de Costa Rica, que no usa horario de verano.
fn hora_local(segundos: u64) -> String {
    let local = segundos.saturating_sub(6 * 3600);
    let (dias, resto) = (local / 86_400, local % 86_400);
    // Días a fecha civil, con el año empezando en marzo.
    let z = dias + 719_468;
    let (era, dia_era) = (z / 146_097, z % 146_097);
    let anio_era = (dia_era - dia_era / 1460 + dia_era / 36_524 - dia_era / 146_096) / 365;
    let dia_anio = dia_era - (365 * anio_era + anio_era / 4 - anio_era / 100);
    let mes = (5 * dia_anio + 2) / 153;
    let dia = dia_anio - (153 * mes + 2) / 5 + 1;
    let mes = if mes < 10 { mes + 3 } else { mes - 9 };
    let anio = era * 400 + anio_era + u64::from(mes <= 2);
    let (h, m, s) = (resto / 3600, resto / 60 % 60, resto % 60);
    format!("{dia:02}/{mes:02}/{anio} {h:02}:{m:02}:{s:02} · Costa Rica")
}

impl App {
    /// Abre el paso donde se confirman los datos del certificado.
    pub fn continuar_con_gaudi(&mut self) {
        if !self.gaudi_conectado {
            return self.pedir_conexion(false);
        }
        self.llenar_persona();
        self.error_gaudi.clear();
        self.gaudi_etiquetado = if self.es_lote() {
            self.pendientes().iter().any(|i| self.archivos[*i].etiquetado)
        } else {
            self.documento.as_ref().is_some_and(|d| self.archivos[d.archivo].etiquetado)
        };
        self.gaudi_acrobat = self.gaudi_etiquetado;
        self.ir(Pantalla::Gaudi);
    }

    pub fn llenar_persona(&mut self) {
        let p = self.persona.clone().unwrap_or(Persona {
            nombre: String::new(),
            identificacion: String::new(),
            tipo: TIPOS[0].into(),
        });
        self.gaudi_tipo = TIPOS.iter().position(|t| *t == p.tipo).unwrap_or(0);
        let numero = if self.gaudi_tipo == 0 { cedula(&p.identificacion) } else { p.identificacion };
        self.ver(|_, e| {
            e.set_gaudi_nombre(p.nombre.into());
            e.set_gaudi_numero(numero.into());
        });
    }

    pub fn persona_editada(&mut self) {
        self.error_gaudi.clear();
        self.error_dialogo.clear();
        if self.gaudi_tipo == 0 {
            self.ver(|_, e| {
                let (antes, ahora) = (e.get_gaudi_numero(), cedula(&e.get_gaudi_numero()));
                if antes != ahora.as_str() {
                    e.set_gaudi_numero(ahora.into());
                }
            });
        }
        self.mostrar();
    }

    /// Lo que está escrito, para la vista previa.
    pub fn persona_escrita(&self) -> Persona {
        let (nombre, identificacion) = self
            .ver(|_, e| (e.get_gaudi_nombre().to_string(), e.get_gaudi_numero().trim().to_string()))
            .unwrap_or_default();
        let nombre = nombre.split_whitespace().collect::<Vec<_>>().join(" ");
        Persona { nombre, identificacion, tipo: TIPOS[self.gaudi_tipo].into() }
    }

    pub fn persona_completa(&self) -> Result<Persona, String> {
        let p = self.persona_escrita();
        if p.nombre.is_empty() || p.identificacion.is_empty() {
            return Err("Ingresá el nombre y la identificación del certificado.".into());
        }
        Ok(p)
    }

    pub fn pedir_conexion(&mut self, reenvio: bool) {
        self.reenviar_al_conectar = reenvio;
        self.abrir_dialogo(Dialogo::AccesoGaudi);
    }

    pub fn abrir_agente(&mut self) {
        self.ocupar(None);
        std::thread::spawn(|| {
            let abierto = sistema::abrir_agente();
            en_la_ventana(move |app| {
                app.desocupar();
                app.error_dialogo =
                    if abierto { "" } else { "Abrí el Agente GAUDI desde el área de notificaciones de Windows." }.into();
                app.mostrar();
            });
        });
    }

    pub fn ya_conectado(&mut self) {
        self.gaudi_conectado = true;
        let reenviar = std::mem::take(&mut self.reenviar_al_conectar);
        let seguir = std::mem::take(&mut self.seguir_al_conectar);
        self.cerrar_dialogo();
        if reenviar {
            self.reenviar();
        } else if seguir {
            self.continuar_con_gaudi();
        }
    }

    pub fn preparar_gaudi(&mut self) {
        if self.ocupado {
            return;
        }
        if self.office.sesion.is_some() {
            self.error_gaudi = "Terminá o cancelá la solicitud de Office antes de enviar este PDF.".into();
            return self.mostrar();
        }
        let persona = match self.persona_completa() {
            Ok(p) => p,
            Err(e) => {
                self.error_gaudi = e;
                return self.mostrar();
            }
        };
        self.persona = Some(persona);
        if self.es_lote() {
            self.lote_gaudi = Some(LoteGaudi { documentos: self.pendientes(), indice: 0 });
            return self.enviar_siguiente();
        }
        let aviso = self.aviso_actual();
        let archivo = self.documento.as_ref().map(|d| d.archivo);
        if let (Some(archivo), Some(aviso)) = (archivo, aviso) {
            self.enviar(archivo, aviso);
        }
    }

    /// El próximo documento del lote. GAUDI atiende de a uno.
    pub fn enviar_siguiente(&mut self) {
        let Some(l) = &self.lote_gaudi else { return };
        let Some(&archivo) = l.documentos.get(l.indice) else { return self.lote_terminado(None, None) };
        let (orden, total) = (l.indice + 1, l.documentos.len());
        let Some(aviso) = self.archivos[archivo].aviso.clone() else {
            return self.lote_terminado(Some("Revisá la posición del aviso en este PDF.".into()), Some(archivo));
        };
        self.al_abrir = Some(Box::new(move |app: &mut App| {
            app.en_firma(archivo, orden, total);
            app.enviar(archivo, aviso);
        }));
        self.activar(archivo);
    }

    fn enviar(&mut self, archivo: usize, aviso: crate::app::AvisoElegido) {
        let (Some(persona), Some(diseno)) = (self.persona.clone(), self.diseno(&aviso)) else { return };
        self.ocupar(None);
        self.firmando("Preparando el PDF para GAUDI", &PASOS, 0);
        let origen = self.archivos[archivo].ruta.clone();
        let sin_etiquetas = self.gaudi_acrobat && self.archivos[archivo].etiquetado;
        let conserva_etiquetas = self.archivos[archivo].etiquetado && !sin_etiquetas;
        std::thread::spawn(move || {
            let preparar = || -> R<Sesion> {
                let original = std::fs::read(&origen).map_err(|_| "No se pudo leer el archivo.")?;
                if <[u8; 32]>::from(Sha256::digest(&original)) != aviso.huella {
                    return falla("El PDF cambió desde que elegiste el aviso. Abrilo de nuevo y revisá la posición.");
                }
                let (ancho, alto) = aviso.lugar.medidas();
                let pedido = Pedido {
                    pagina: aviso.pagina,
                    recuadro: Recuadro { x: aviso.lugar.x, y: aviso.lugar.y, ancho, alto },
                    diseno: &diseno,
                    persona: &persona,
                    sin_etiquetas,
                    instante: ahora(),
                };
                let preparado = gaudi::preparar(&original, &pedido)?;
                let nombre = |id: &str| format!("para-gaudi-{id}.pdf");
                let copia = Copia::crear(&sistema::carpeta_gaudi(), &preparado, Some(&origen), nombre)?;
                Ok(Sesion { archivo, origen, preparado, copia, persona, conserva_etiquetas })
            };
            let sesion = preparar().map_err(|e| e.to_string());
            let abierto = sesion.as_ref().is_ok_and(|s| sistema::iniciar_gaudi(&s.copia.archivo));
            en_la_ventana(move |app| {
                app.desocupar();
                match sesion {
                    Ok(s) => {
                        app.sesion = Some(Arc::new(s));
                        app.esperar_aprobacion(abierto);
                    }
                    Err(e) if app.lote_gaudi.is_some() => app.lote_terminado(Some(e), Some(archivo)),
                    Err(e) => {
                        app.ir(Pantalla::Gaudi);
                        app.error_gaudi = e;
                        app.mostrar();
                    }
                }
            });
        });
    }

    fn esperar_aprobacion(&mut self, abierto: bool) {
        let Some(s) = self.sesion.clone() else { return };
        let (archivo, carpeta) = partes(&s.copia.archivo);
        let asistida = cfg!(target_os = "macos");
        let titulo = if asistida { "Firmá la copia en el Agente GAUDI" } else { "Aprobá la firma en tu teléfono" };
        self.firmando(titulo, &PASOS, 1);
        self.pie = 1;
        self.nota_pasos = if asistida {
            format!("La copia es {archivo} y está en {carpeta}. Guardá la copia firmada en esa misma carpeta.")
        } else if abierto {
            String::new()
        } else {
            format!("Si GAUDI no se abrió, elegí esta copia desde el Agente GAUDI. {}", s.copia.archivo.display())
        };
        if let Some(l) = &self.lote_gaudi {
            let (orden, total) = (l.indice + 1, l.documentos.len());
            self.en_firma(s.archivo, orden, total);
        }
        self.mostrar();
        self.programar_revision();
    }

    fn programar_revision(&mut self) {
        let turno = self.turno_nuevo();
        slint::Timer::single_shot(CADA, move || {
            con_app(move |app| {
                if app.turno == turno && app.pie == 1 && app.dialogo == Dialogo::Ninguno {
                    app.comprobar(None, false);
                }
            })
        });
    }

    /// Vuelve a mirar la carpeta cuando se cierra un diálogo que la había pausado.
    pub fn seguir_revisando(&mut self) {
        if self.pie == 1 && !self.ocupado {
            self.programar_revision();
        }
    }

    /// `elegido` es el archivo que señaló la persona, si GAUDI lo guardó en otro lado.
    pub fn comprobar(&mut self, elegido: Option<PathBuf>, pedido: bool) {
        let Some(s) = self.sesion.clone().filter(|_| !self.ocupado) else { return };
        self.turno_nuevo();
        self.ocupado = true;
        if pedido {
            self.error_pasos.clear();
            self.firmando("Comprobando la firma", &PASOS, 2);
            self.pie = 1;
            self.mostrar();
        }
        std::thread::spawn(move || {
            let revision = match &elegido {
                Some(archivo) => revisar(&s, archivo, false),
                None => revisar_carpeta(&s),
            }
            .map_err(|e| e.to_string());
            drop(s);
            en_la_ventana(move |app| app.revisado(revision, pedido));
        });
    }

    fn revisado(&mut self, revision: Result<Revision, String>, pedido: bool) {
        self.desocupar();
        match revision {
            Ok(Revision::Pendiente) => {
                if pedido {
                    self.firmando("Esperando la copia firmada", &PASOS, 1);
                    self.pie = 1;
                    self.nota_pasos = "Todavía no aparece la copia firmada. Si GAUDI la guardó en otra carpeta, elegí el \
                                       archivo firmado."
                        .into();
                }
                self.mostrar();
                self.programar_revision();
            }
            Err(e) => {
                self.firmando("Revisá la copia de GAUDI", &PASOS, 1);
                self.pasos_fallo = true;
                self.pie = 1;
                self.error_pasos = e;
                self.mostrar();
            }
            Ok(Revision::Firmada { destino, hora, del_documento }) => self.guardada(destino, hora, del_documento),
        }
    }

    fn guardada(&mut self, destino: PathBuf, hora: u64, del_documento: bool) {
        let Some(s) = self.sesion.take() else { return };
        self.archivos[s.archivo].hecho = Some(Hecho::nuevo(destino));
        let mut notas = Vec::new();
        if s.conserva_etiquetas {
            notas.push("Si Acrobat marca un cambio en el sello de tiempo, volvé a firmar con la opción de compatibilidad.");
        }
        if guardar_persona(&self.carpeta, &s.persona).is_err() {
            notas.push("No se pudo guardar tu nombre para la próxima firma.");
        }
        self.persona = Some(s.persona.clone());
        let nombre = s.persona.nombre.clone();
        let archivo = s.archivo;
        if let Ok(s) = Arc::try_unwrap(s) {
            s.copia.borrar();
        }
        if let Some(l) = &mut self.lote_gaudi {
            l.indice += 1;
            let (hechos, total) = (l.indice, l.documentos.len());
            if hechos == total {
                return self.lote_terminado(None, None);
            }
            self.firmando("PDF firmado", &PASOS, 3);
            self.pie = 2;
            self.en_firma(archivo, hechos, total);
            self.nota_pasos = "Cerrá el aviso de éxito del Agente GAUDI. Cuando esté listo, enviá el siguiente PDF.".into();
            return self.mostrar();
        }
        let sello = if del_documento { "Sello de tiempo del documento" } else { "Hora oficial de la firma" };
        self.terminado(&nombre, sello, &hora_local(hora), notas.join(" "));
    }

    /// Antes de mandar otra vez, por si GAUDI ya había firmado.
    fn reenviar(&mut self) {
        let Some(s) = self.sesion.clone().filter(|_| !self.ocupado) else { return };
        self.turno_nuevo();
        self.ocupar(None);
        std::thread::spawn(move || {
            let revision = revisar_carpeta(&s).map_err(|e| e.to_string());
            let abierto = match &revision {
                Ok(Revision::Firmada { .. }) => None,
                _ => Some(sistema::iniciar_gaudi(&s.copia.archivo)),
            };
            drop(s);
            en_la_ventana(move |app| match (abierto, revision) {
                (Some(abierto), _) => {
                    app.desocupar();
                    app.error_pasos.clear();
                    app.esperar_aprobacion(abierto);
                }
                (None, revision) => app.revisado(revision, false),
            });
        });
    }

    pub fn cancelar_gaudi(&mut self) {
        if self.ocupado {
            return;
        }
        self.turno_nuevo();
        self.gaudi_conectado = false;
        // La copia queda un día en la carpeta: GAUDI podría tenerla abierta todavía.
        let archivo = self.sesion.take().map(|s| s.archivo);
        if self.lote_gaudi.is_some() { self.lote_terminado(None, archivo) } else { self.ir(Pantalla::Editor) }
    }

    pub fn mostrar_copia_de_gaudi(&mut self) {
        if let Some(s) = &self.sesion
            && sistema::mostrar_en_carpeta(&s.copia.archivo).is_err()
        {
            self.error_pasos = "No se pudo abrir la carpeta.".into();
            self.mostrar();
        }
    }
}

pub fn elegir_firmado() {
    let Some((ventana, carpeta)) = App::mirar(|a| {
        let s = a.sesion.as_ref().filter(|_| !a.ocupado)?;
        Some((a.ventana()?, s.copia.carpeta().to_path_buf()))
    }) else {
        return;
    };
    if let Some(archivo) = dialogos::abrir_uno(ventana.window(), dialogos::PDF, Some(&carpeta)) {
        con_app(move |a| a.comprobar(Some(archivo), true));
    }
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn hora_de_costa_rica() {
        for (segundos, esperado) in [
            (1_798_376_400, "27/12/2026 07:00:00 · Costa Rica"),
            (1_709_186_400, "29/02/2024 00:00:00 · Costa Rica"),
            (1_709_272_799, "29/02/2024 23:59:59 · Costa Rica"),
            (1_735_711_200, "01/01/2025 00:00:00 · Costa Rica"),
        ] {
            assert_eq!(super::hora_local(segundos), esperado);
        }
    }
}
