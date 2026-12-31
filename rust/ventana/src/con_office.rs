//! Firmar documentos de Word, Excel y PowerPoint, por medio del Agente GAUDI.

use crate::recientes::Metodo;
use crate::app::{App, con_app, en_la_ventana, partes};
use crate::dialogos;
use crate::formularios::nombre_libre;
use crate::guardado::guardar_persona;
use crate::interfaz::{Dialogo, Estado, Pantalla};
use crate::{mundo, tienda};
use crate::idioma::t;
use esign_motor::office::{self, Tipo};
use esign_motor::persona::Persona;
use esign_motor::sistema::{self, Copia};
use esign_motor::{R, falla};
use slint::ComponentHandle;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const CADA: Duration = Duration::from_secs(2);

/// Un documento que está esperando la firma.
pub struct Sesion {
    origen: PathBuf,
    tipo: Tipo,
    original: Vec<u8>,
    copia: Copia,
    persona: Persona,
}

#[derive(Default)]
pub struct Office {
    origen: Option<PathBuf>,
    pub sesion: Option<Arc<Sesion>>,
    firmado: Option<PathBuf>,
    estado: String,
    nota: String,
    /// Cambia con cada paso: así una espera vieja sabe que ya no corresponde.
    turno: u64,
}

impl Office {
    /// Hay un documento esperando la firma de GAUDI.
    pub fn pendiente(&self) -> bool {
        self.sesion.is_some() && self.firmado.is_none()
    }
}

fn extension(ruta: &Path) -> String {
    ruta.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

/// El índice de un ZIP va al final: si no está, GAUDI todavía lo está escribiendo.
fn zip_completo(contenido: &[u8]) -> bool {
    let final_ = &contenido[contenido.len().saturating_sub(22 + 0xffff)..];
    final_.windows(4).any(|v| v == b"PK\x05\x06")
}

/// Dónde quedó la copia firmada, o nada si todavía no hay una firma nueva.
fn revisar(s: &Sesion, archivo: &Path, elegido: bool) -> R<Option<PathBuf>> {
    let tipo = extension(&s.origen);
    if extension(archivo) != tipo {
        return falla(format!("Elegí la copia firmada en formato .{tipo}."));
    }
    let firmado = if elegido {
        std::fs::read(archivo).map_err(|_| "No se pudo leer el archivo firmado.")?
    } else {
        match sistema::leer_estable(archivo) {
            Ok(Some(contenido)) if contenido != s.original && zip_completo(&contenido) => contenido,
            _ => return Ok(None),
        }
    };
    if !office::verificar(&s.original, &firmado, s.tipo, &s.persona, &mundo::red(), &mundo::raices()?)? {
        return if elegido { falla("Todavía no aparece una firma nueva en el documento.") } else { Ok(None) };
    }
    let destino = nombre_libre(&s.origen, "-firmado");
    s.copia.publicar(&firmado, &destino)?;
    Ok(Some(destino))
}

/// GAUDI puede firmar la misma copia o dejar otra al lado, con otro nombre.
fn revisar_carpeta(s: &Sesion) -> R<Option<PathBuf>> {
    let mut candidatos: Vec<PathBuf> = std::fs::read_dir(s.copia.carpeta())?
        .flatten()
        .map(|e| e.path())
        .filter(|r| extension(r) == extension(&s.origen))
        .collect();
    candidatos.sort_by_key(|r| (*r != s.copia.archivo, r.clone()));
    let mut error = None;
    for archivo in candidatos {
        match revisar(s, &archivo, false) {
            Ok(None) => {}
            Ok(listo) => return Ok(listo),
            Err(e) => error = error.or(Some(e)),
        }
    }
    error.map_or(Ok(None), Err)
}

impl App {
    pub fn mostrar_office(&self) {
        let o = &self.office;
        let fase = if o.firmado.is_some() { 2 } else { i32::from(o.sesion.is_some()) };
        let (archivo, carpeta) = o.firmado.as_deref().or(o.origen.as_deref()).map(partes).unwrap_or_default();
        self.ver(|_, e| {
            e.set_office_fase(fase);
            e.set_office_archivo(archivo.into());
            e.set_office_carpeta(carpeta.into());
            e.set_office_estado(t(&o.estado).into());
            e.set_office_nota(t(&o.nota).into());
        });
    }

    fn abrir_office(&mut self) {
        self.abrir_dialogo(Dialogo::Office);
        if self.office.origen.is_none() {
            slint::Timer::single_shot(Duration::ZERO, elegir);
        } else {
            self.programar_office();
        }
    }

    fn documento_de_office(&mut self, ruta: PathBuf) {
        self.error_dialogo.clear();
        if Tipo::de_extension(&extension(&ruta)).is_none() || !ruta.is_file() {
            self.error_dialogo = "Elegí un archivo .docx, .xlsx o .pptx.".into();
        } else {
            self.office = Office { origen: Some(ruta), turno: self.office.turno + 1, ..Default::default() };
            // En la pantalla de GAUDI puede haber datos a medio escribir, y son los mismos campos.
            if self.pantalla != Pantalla::Gaudi {
                self.llenar_persona();
            }
        }
        self.mostrar();
    }

    fn error_de_office(&mut self, error: String) {
        self.error_dialogo = error;
        self.mostrar();
    }

    fn enviar_office(&mut self) {
        let Some(origen) = self.office.origen.clone().filter(|_| !self.ocupado) else { return };
        if self.sesion.is_some() || self.office.sesion.is_some() {
            return self.error_de_office("Terminá o cancelá la solicitud pendiente de GAUDI.".into());
        }
        let persona = match self.persona_completa() {
            Ok(p) => p,
            Err(e) => return self.error_de_office(e),
        };
        self.error_dialogo.clear();
        self.ocupar(None);
        std::thread::spawn(move || {
            let preparar = || -> R<Sesion> {
                let original = std::fs::read(&origen).map_err(|_| "No se pudo leer el archivo.")?;
                let tipo = Tipo::de_extension(&extension(&origen)).ok_or("Elegí un archivo .docx, .xlsx o .pptx.")?;
                office::revisar_documento(&original, tipo)?;
                let nombre = partes(&origen).0;
                let copia =
                    Copia::crear(&tienda::carpeta_gaudi().join("Office"), &original, Some(&origen), |_| nombre)?;
                Ok(Sesion { origen, tipo, original, copia, persona })
            };
            let sesion = preparar().map_err(|e| e.to_string());
            let abierto = sesion.as_ref().is_ok_and(|s| mundo::iniciar_gaudi(&s.copia.archivo));
            en_la_ventana(move |app| {
                app.desocupar();
                match sesion {
                    Ok(s) => {
                        let (archivo, carpeta) = partes(&s.copia.archivo);
                        app.office.nota = if abierto {
                            String::new()
                        } else {
                            format!("Elegí la copia {archivo} en el Agente GAUDI. Está en {carpeta}")
                        };
                        app.office.sesion = Some(Arc::new(s));
                        app.office.estado = app.espera_de_office();
                        app.mostrar();
                        app.programar_office();
                    }
                    Err(e) => app.error_de_office(e),
                }
            });
        });
    }

    fn espera_de_office(&self) -> String {
        let archivo = self.office.origen.as_deref().map(partes).unwrap_or_default().0;
        format!("Esperando la firma de {archivo} en GAUDI.")
    }

    fn programar_office(&mut self) {
        self.office.turno += 1;
        let turno = self.office.turno;
        slint::Timer::single_shot(CADA, move || {
            con_app(move |app| {
                if app.office.turno == turno && app.dialogo == Dialogo::Office {
                    app.comprobar_office(None, false);
                }
            })
        });
    }

    /// `elegido` es el archivo que señaló la persona, si GAUDI lo guardó en otro lado.
    fn comprobar_office(&mut self, elegido: Option<PathBuf>, pedido: bool) {
        let Some(s) = self.office.sesion.clone().filter(|_| !self.ocupado) else { return };
        self.office.turno += 1;
        self.ocupado = true;
        if pedido {
            self.office.estado = "Comprobando la firma…".into();
            self.error_dialogo.clear();
            self.mostrar();
        }
        std::thread::spawn(move || {
            let revision = match &elegido {
                Some(archivo) => revisar(&s, archivo, true),
                None => revisar_carpeta(&s),
            }
            .map_err(|e| e.to_string());
            drop(s);
            en_la_ventana(move |app| app.office_revisado(revision, pedido));
        });
    }

    fn office_revisado(&mut self, revision: Result<Option<PathBuf>, String>, pedido: bool) {
        self.desocupar();
        match revision {
            Ok(None) => {
                if pedido {
                    self.office.estado =
                        "Esperando la copia de GAUDI. Si la guardaste en otro lugar, podés elegirla.".into();
                }
                self.mostrar();
                self.programar_office();
            }
            Err(e) => {
                self.office.estado = "Revisá la copia firmada en GAUDI.".into();
                self.error_de_office(e);
            }
            Ok(Some(destino)) => {
                let Some(s) = self.office.sesion.take() else { return };
                self.office.nota = match guardar_persona(&self.carpeta, &s.persona) {
                    Ok(()) => "",
                    Err(_) => "No se pudo guardar tu nombre para la próxima firma.",
                }
                .into();
                self.persona = Some(s.persona.clone());
                self.anotar_firmado(&destino, Metodo::Gaudi);
                self.office.firmado = Some(destino);
                self.error_dialogo.clear();
                if let Ok(s) = Arc::try_unwrap(s) {
                    s.copia.borrar();
                }
                self.mostrar();
            }
        }
    }

    fn cancelar_office(&mut self) {
        if self.ocupado {
            return;
        }
        self.office.turno += 1;
        // La copia queda un día en la carpeta: GAUDI podría tenerla abierta todavía.
        self.office.sesion = None;
        self.office.nota.clear();
        self.error_dialogo.clear();
        self.mostrar();
    }

    fn abrir_office_firmado(&mut self) {
        if let Some(Err(e)) = self.office.firmado.as_ref().map(|r| sistema::abrir(r.as_os_str())) {
            self.error_de_office(e);
        }
    }
}

fn elegir() {
    let Some((ventana, carpeta)) = App::mirar(|a| {
        let libre = !a.ocupado && a.dialogo == Dialogo::Office && a.office.sesion.is_none();
        let actual = a.office.origen.as_ref().or(a.documento.as_ref().map(|d| &a.archivos[d.archivo].ruta));
        libre.then_some((a.ventana()?, actual.and_then(|r| r.parent()).map(Path::to_path_buf)))
    }) else {
        return;
    };
    if let Some(ruta) = dialogos::abrir_uno(ventana.window(), dialogos::OFFICE, carpeta.as_deref()) {
        con_app(move |a| a.documento_de_office(ruta));
    }
}

fn elegir_firmado() {
    let Some((ventana, carpeta)) = App::mirar(|a| {
        let s = a.office.sesion.as_ref().filter(|_| !a.ocupado)?;
        Some((a.ventana()?, s.copia.carpeta().to_path_buf()))
    }) else {
        return;
    };
    if let Some(archivo) = dialogos::abrir_uno(ventana.window(), dialogos::OFFICE, Some(&carpeta)) {
        con_app(move |a| a.comprobar_office(Some(archivo), true));
    }
}

pub fn conectar(e: &Estado) {
    // En macOS todavía no se probó con el Agente GAUDI.
    e.set_con_office(!mundo::en_mac());
    e.on_abrir_office(|| con_app(App::abrir_office));
    e.on_office_elegir(|| slint::Timer::single_shot(Duration::ZERO, elegir));
    e.on_office_enviar(|| con_app(App::enviar_office));
    e.on_office_comprobar(|| con_app(|a| a.comprobar_office(None, true)));
    e.on_office_elegir_firmado(|| slint::Timer::single_shot(Duration::ZERO, elegir_firmado));
    e.on_office_cancelar(|| con_app(App::cancelar_office));
    e.on_office_abrir(|| con_app(App::abrir_office_firmado));
}
