//! Firmar uno o varios PDF con la tarjeta.

use crate::recientes::Metodo;
use crate::app::{App, AvisoElegido, Hecho, con_app, en_la_ventana};
use crate::dialogos;
use crate::formularios::nombre_libre;
use crate::idioma::t;
use crate::interfaz::{Dialogo, Pantalla};
use crate::{guardado, mundo};
use esign_motor::aviso::Estilo;
use esign_motor::firmar::{self, Avance, AvisoEnPagina, Etapas, Opciones};
use esign_motor::persona::{Persona, cadena};
use esign_motor::tarjeta::{Motivo, Problema, Tarjeta};
use esign_motor::{R, falla, sistema};
use sha2::{Digest, Sha256};
use slint::ComponentHandle;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Qué explicaciones ya vio la persona.
const AVISOS: &str = "avisos.json";

/// El controlador no admite dos usos a la vez.
static LECTOR: Mutex<()> = Mutex::new(());

pub const PASOS: [(&str, &str); 3] = [
    ("Firma con la tarjeta", "No la retirés del lector."),
    ("Sello de tiempo", "Se pide al SINPE."),
    ("Datos de validación", "Permiten comprobar la firma con los años."),
];

/// La tarjeta que se le mostró a la persona. Si después hay otra en el lector, no se firma.
#[derive(Clone)]
pub struct Leida {
    pub persona: Persona,
    pub emisor: String,
    certificado: Vec<u8>,
    /// Lo que la tarjeta dice de los intentos de PIN que quedan.
    aviso_pin: &'static str,
}

/// Lo que dice la pantalla de inicio sobre la tarjeta.
pub struct Busqueda {
    estado: String,
    boton: &'static str,
    /// Se puede buscar otra vez.
    posible: bool,
}

impl Default for Busqueda {
    fn default() -> Self {
        Self { estado: "Buscando la tarjeta…".into(), boton: "Buscar de nuevo", posible: false }
    }
}

/// Un error listo para mostrar.
#[derive(Clone, Debug)]
pub struct Fallo {
    pub mensaje: String,
    pub motivo: Option<Motivo>,
    /// Conviene instalar un controlador más nuevo.
    pub actualizar: bool,
}

impl Fallo {
    fn de(e: &(dyn std::error::Error + 'static)) -> Self {
        let mensaje = e.to_string();
        // Sin la cadena completa del certificado: suele pasar con controladores viejos de la tarjeta.
        if mensaje.contains("quién emitió") || mensaje.contains("no es de confianza") {
            return Self {
                mensaje: "No se pudo validar el certificado de la tarjeta. Suele pasar cuando el software de Firma Digital \
                          está desactualizado: instalá la versión más reciente desde Soporte Firma Digital, reiniciá el \
                          equipo y volvé a intentar."
                    .into(),
                motivo: None,
                actualizar: true,
            };
        }
        Self { mensaje, motivo: Problema::motivo_de(e), actualizar: false }
    }
}

fn detectar() -> R<Tarjeta> {
    Tarjeta::detectar(mundo::modulo()).or_else(|_| {
        // El lector puede tardar un momento en reconocer la tarjeta. Todavía no se usó el PIN.
        std::thread::sleep(Duration::from_millis(350));
        Tarjeta::detectar(mundo::modulo())
    })
}

pub fn leer() -> Result<Leida, Fallo> {
    let _turno = LECTOR.lock().unwrap_or_else(PoisonError::into_inner);
    let leida = || -> R<Leida> {
        let t = detectar()?;
        Ok(Leida {
            persona: Persona::del_certificado(&t.certificado)?,
            emisor: cadena(&t.certificado).pop().unwrap_or_default(),
            certificado: t.certificado.der.clone(),
            aviso_pin: t.aviso_de_pin()?.unwrap_or_default(),
        })
    };
    leida().map_err(|e| Fallo::de(e.as_ref()))
}

/// Todo lo que hace falta para firmar un documento sin volver a la ventana.
struct Encargo {
    archivo: usize,
    origen: PathBuf,
    /// `None` en un lote: se elige uno libre junto al original.
    destino: Option<PathBuf>,
    aviso: AvisoElegido,
    estilo: Estilo,
}

fn firmar_uno(e: &Encargo, leida: &Leida, pin: &str, avance: &dyn Fn(Avance)) -> R<PathBuf> {
    let contenido = std::fs::read(&e.origen).map_err(|_| "No se pudo leer el archivo.")?;
    if <[u8; 32]>::from(Sha256::digest(&contenido)) != e.aviso.huella {
        return falla("El PDF cambió desde que elegiste el aviso. Abrilo de nuevo y revisá la posición.");
    }
    let destino = e.destino.clone().unwrap_or_else(|| nombre_libre(&e.origen, "-firmado"));
    if destino.exists() {
        return falla("Ya existe un archivo con ese nombre.");
    }
    let tarjeta = detectar()?;
    if tarjeta.certificado.der != leida.certificado {
        return Err(Problema::otra_tarjeta());
    }
    let sitios = e.aviso.sitios();
    let (red, raices, tsa) = (mundo::red(), mundo::raices()?, mundo::tsa());
    let opciones = Opciones {
        red: &red,
        raices: &raices,
        tsa: &tsa,
        clave: None,
        razon: e.aviso.razon(),
        aviso: Some(AvisoEnPagina {
            estilo: &e.estilo,
            sitios: &sitios,
            mostrar_razon: e.aviso.mostrar_razon,
        }),
        avance: Some(avance),
    };
    let firmado = firmar::firmar(contenido, &tarjeta, firmar::pin(pin), &opciones, &mut Etapas::default())?;
    sistema::guardar_firmado(&firmado, &destino, &e.origen)?;
    Ok(destino)
}

impl App {
    /// Al abrir. En macOS cargar el controlador puede hacer que el sistema pida permiso para usar la red local: ahí la
    /// tarjeta se busca recién cuando la persona la elige.
    pub fn primera_busqueda(&mut self) {
        if mundo::en_mac() {
            self.busqueda = Busqueda {
                estado: "La tarjeta se busca cuando elegís firmar con ella.".into(),
                boton: "Buscar ahora",
                posible: true,
            };
            self.mostrar();
        } else {
            self.buscar_tarjeta();
        }
        self.revisar_requisitos();
    }

    /// En Windows lo revisa el instalador. En macOS y en la Microsoft Store no hay uno que lo haga.
    fn revisar_requisitos(&mut self) {
        if !mundo::en_mac() && !mundo::en_tienda() {
            return;
        }
        // Preguntarle a Windows por el Agente GAUDI puede tardar.
        std::thread::spawn(|| {
            if !mundo::hay_con_que_firmar() {
                en_la_ventana(|a| {
                    if a.dialogo == Dialogo::Ninguno {
                        a.abrir_dialogo(Dialogo::Requisitos);
                    }
                });
            }
        });
    }

    /// La primera vez explica en macOS el pedido de red local. Al cerrar la explicación sigue con `despues`.
    fn falta_explicar(&mut self, despues: fn(&mut App)) -> bool {
        let falta = mundo::en_mac() && guardado::leer(&self.carpeta.join(AVISOS))["redLocal"] != true;
        if falta {
            self.al_explicar = Some(despues);
            self.abrir_dialogo(Dialogo::RedLocal);
        }
        falta
    }

    pub fn red_local_explicada(&mut self) {
        let Some(seguir) = self.al_explicar.take() else { return };
        // Si no se puede guardar, se vuelve a explicar la próxima vez.
        _ = guardado::guardar(&self.carpeta.join(AVISOS), &serde_json::json!({ "redLocal": true }));
        seguir(self);
    }

    pub fn buscar_tarjeta(&mut self) {
        if self.falta_explicar(App::buscar_tarjeta) {
            return;
        }
        self.busqueda = Busqueda::default();
        self.mostrar();
        std::thread::spawn(|| {
            let leida = leer();
            en_la_ventana(move |app| _ = app.tarjeta_leida(leida));
        });
    }

    /// Devuelve el error para mostrarlo donde corresponda.
    fn tarjeta_leida(&mut self, leida: Result<Leida, Fallo>) -> Option<Fallo> {
        let (texto, fallo) = match leida {
            Ok(l) => {
                let texto = format!("Tarjeta conectada: {}", l.persona.nombre);
                self.persona = Some(l.persona.clone());
                self.tarjeta = Some(l);
                (texto, None)
            }
            Err(f) => {
                self.tarjeta = None;
                (f.mensaje.clone(), Some(f))
            }
        };
        (self.busqueda.estado, self.busqueda.posible) = (texto, fallo.is_some());
        self.mostrar();
        fallo
    }

    /// Lee la tarjeta y pasa a pedir el PIN.
    pub fn continuar_con_tarjeta(&mut self) {
        if self.falta_explicar(App::continuar_con_tarjeta) {
            return;
        }
        self.ocupar(Some("Leyendo la tarjeta…"));
        std::thread::spawn(|| {
            let leida = leer();
            en_la_ventana(move |app| {
                app.desocupar();
                if let Some(f) = app.tarjeta_leida(leida) {
                    return app.error(&f.mensaje);
                }
                app.destino = app.documento.as_ref().filter(|_| !app.es_lote()).map(|d| {
                    nombre_libre(&app.archivos[d.archivo].ruta, "-firmado")
                });
                app.fallo_tarjeta = None;
                app.ir(Pantalla::Tarjeta);
            });
        });
    }

    pub fn volver_a_detectar(&mut self) {
        self.ocupar(None);
        std::thread::spawn(|| {
            let leida = leer();
            en_la_ventana(move |app| {
                app.desocupar();
                app.fallo_tarjeta =
                    app.tarjeta_leida(leida).map(|f| Fallo { motivo: Some(Motivo::SinTarjeta), ..f });
                app.mostrar();
            });
        });
    }

    /// Lo que muestra el paso de la tarjeta.
    pub fn mostrar_tarjeta(&self) {
        let pendientes = self.pendientes().len();
        self.ver(|_, e| {
            e.set_estado_tarjeta(t(&self.busqueda.estado).into());
            e.set_texto_buscar_tarjeta(t(self.busqueda.boton).into());
            e.set_puede_buscar_tarjeta(self.busqueda.posible);
            if let Some(l) = &self.tarjeta {
                e.set_tarjeta_nombre(l.persona.nombre.as_str().into());
                e.set_tarjeta_identificacion(format!("{} {}", t(&l.persona.tipo), l.persona.identificacion).into());
                e.set_aviso_pin(t(l.aviso_pin).into());
                e.set_tarjeta_emisor(t(&format!("Certificado de {}", l.emisor)).into());
            }
            let (archivo, carpeta) = match &self.destino {
                Some(d) => crate::app::partes(d),
                None => (t(&format!("{pendientes} copias firmadas")), t("Junto a cada PDF original")),
            };
            e.set_destino_archivo(archivo.into());
            e.set_destino_carpeta(carpeta.into());
            e.set_puede_cambiar_destino(self.destino.is_some());
            let firmar = if self.es_lote() { format!("Firmar {pendientes} PDFs") } else { "Firmar PDF".into() };
            e.set_firmar_texto(t(&firmar).into());
            let f = self.fallo_tarjeta.as_ref();
            e.set_error_tarjeta(f.map(|f| t(&f.mensaje)).unwrap_or_default().into());
            e.set_revisar_tarjeta(f.is_some_and(|f| f.motivo == Some(Motivo::SinTarjeta)));
            e.set_pin_mal(f.is_some_and(|f| f.motivo == Some(Motivo::Pin)));
            e.set_ofrecer_soporte(f.is_some_and(|f| f.actualizar));
        });
    }

    pub fn firmar_con_tarjeta(&mut self) {
        if self.ocupado || self.pantalla != Pantalla::Tarjeta {
            return;
        }
        // El PIN sale de la pantalla y se manda una sola vez a la tarjeta.
        let pin = self.ver(|_, e| e.get_pin().to_string()).unwrap_or_default();
        self.ver(|_, e| e.set_pin("".into()));
        if pin.is_empty() {
            let mensaje = "Ingresá el PIN de la tarjeta.".into();
            self.fallo_tarjeta = Some(Fallo { mensaje, motivo: Some(Motivo::Pin), actualizar: false });
            return self.mostrar();
        }
        let Some(leida) = self.tarjeta.clone() else { return };
        let lote = self.es_lote();
        let encargos: Vec<Encargo> = if lote {
            let elegidos = self.pendientes().into_iter().filter_map(|i| Some((i, self.archivos[i].aviso.clone()?)));
            elegidos.filter_map(|(i, aviso)| self.encargo(i, aviso, None)).collect()
        } else {
            let aviso = self.aviso_actual();
            let archivo = self.documento.as_ref().map(|d| d.archivo);
            archivo.zip(aviso).and_then(|(i, a)| self.encargo(i, a, self.destino.clone())).into_iter().collect()
        };
        if encargos.is_empty() {
            return;
        }
        self.ocupar(None);
        self.fallo_tarjeta = None;
        self.firmando(if lote { "Firmando el lote" } else { "Firmando tu PDF" }, &PASOS, 0);
        std::thread::spawn(move || {
            let _turno = LECTOR.lock().unwrap_or_else(PoisonError::into_inner);
            let total = encargos.len();
            let mut fallo = None;
            for (n, e) in encargos.iter().enumerate() {
                let archivo = e.archivo;
                let paso = move |paso: usize| {
                    en_la_ventana(move |app| {
                        if total > 1 {
                            app.en_firma(archivo, n + 1, total);
                        }
                        app.paso_actual(paso);
                    });
                };
                paso(0);
                match firmar_uno(e, &leida, &pin, &|a| paso(if a == Avance::Sello { 1 } else { 2 })) {
                    Ok(destino) => en_la_ventana(move |app| {
                        app.anotar_firmado(&destino, Metodo::Tarjeta);
                        app.archivos[archivo].hecho = Some(Hecho::nuevo(destino));
                    }),
                    Err(error) => {
                        fallo = Some((archivo, n, Fallo::de(error.as_ref())));
                        break;
                    }
                }
            }
            drop(pin);
            en_la_ventana(move |app| app.firmado_con_tarjeta(lote, fallo));
        });
    }

    fn encargo(&self, archivo: usize, aviso: AvisoElegido, destino: Option<PathBuf>) -> Option<Encargo> {
        let estilo = self.estilo_de(&aviso)?;
        Some(Encargo { archivo, origen: self.archivos[archivo].ruta.clone(), destino, aviso, estilo })
    }

    fn firmado_con_tarjeta(&mut self, lote: bool, fallo: Option<(usize, usize, Fallo)>) {
        self.desocupar();
        match fallo {
            // Si no se llegó a firmar nada, se vuelve al PIN para corregir.
            Some((_, 0, f)) if !lote || f.motivo.is_some() || f.actualizar => {
                let pin = f.motivo == Some(Motivo::Pin);
                self.fallo_tarjeta = Some(f);
                self.ir(Pantalla::Tarjeta);
                if pin {
                    // Leer de nuevo no usa el PIN, y dice si queda un solo intento.
                    self.buscar_tarjeta();
                }
            }
            Some((archivo, _, f)) => self.lote_terminado(Some(f.mensaje), Some(archivo)),
            None if lote => self.lote_terminado(None, None),
            None => {
                let nombre = self.tarjeta.as_ref().map(|t| t.persona.nombre.clone()).unwrap_or_default();
                self.terminado(&nombre, "Sello de tiempo", "Guardado dentro del PDF.", String::new());
            }
        }
    }
}

/// Pide otro lugar para la copia firmada.
pub fn cambiar_destino() {
    let Some((ventana, actual)) = App::mirar(|a| Some((a.ventana()?, a.destino.clone()?))) else { return };
    let Some(mut elegido) = dialogos::guardar(ventana.window(), dialogos::PDF, &actual) else { return };
    if !elegido.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
        elegido.as_mut_os_string().push(".pdf");
    }
    con_app(move |a| {
        if elegido.exists() {
            let mensaje = "Elegí un nombre de archivo que no exista.".into();
            a.fallo_tarjeta = Some(Fallo { mensaje, motivo: None, actualizar: false });
        } else {
            (a.destino, a.fallo_tarjeta) = (Some(elegido), None);
        }
        a.mostrar();
    });
}
