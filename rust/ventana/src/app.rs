//! El estado de eSign y lo que pasa con cada acción. La interfaz solo muestra lo que `mostrar` le cuenta.

use crate::acerca::{self, Acerca};
use crate::con_gaudi::{self, LoteGaudi, Sesion};
use crate::con_office::{self, Office};
use crate::con_tarjeta::{self, Fallo, Leida};
use crate::dialogos;
use crate::formularios::{self, nombre_libre};
use crate::dibujante::{Dibujante, Lugar};
use crate::instancia;
use crate::guardado::{Preferencias, TIPOS, cargar_persona};
use crate::interfaz::{AvisoVista, Dialogo, Escritura, Estado, Marca, Miniatura, Muestra, Pantalla, PasoDeFirma, Resultado, Tema, Ventana};
use crate::lugar::{self, Lugares, Puesto, ajustar, nombrar_paginas, siguiente_zoom};
use crate::mi_firma::{self, Edicion};
use crate::{mundo, pantalla};
use crate::pdfium::{Mapa, PIDE_CLAVE};
use crate::recientes::{self, Recientes};
use esign_motor::aviso::{AvisoPersonal, Datos, Diseno, Estilo, FirmaPropia, Formato, Momento, dibujar};
use esign_motor::pagina::Sitio;
use esign_motor::pdf::Pdf;
use esign_motor::persona::Persona;
use esign_motor::{ahora, firmar, gaudi, sistema};
use sha2::{Digest, Sha256};
use slint::winit_030::{EventResult, WinitWindowAccessor, winit::{event::WindowEvent, window::Theme}};
use slint::{ComponentHandle, Global, Image, Model, ModelRc, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

const NOMBRE_MUESTRA: &str = "Andrea Morales Vega";
const CEDULA_MUESTRA: &str = "0-0000-0000";
pub const FORMATOS: [Formato; 3] = [Formato::Estandar, Formato::Franja, Formato::Cuadro];
const ESTILOS: [(&str, &str); 12] = [
    ("roseta", "Roseta"),
    ("mosaico", "Mosaico"),
    ("dial", "Dial"),
    ("trazo", "Trazo"),
    ("mandelbrot", "Mandelbrot"),
    ("julia", "Julia"),
    ("helecho", "Helecho"),
    ("carreta", "Carreta"),
    ("cielo", "Cielo"),
    ("pulso", "Pulso"),
    ("linea", "Línea"),
    ("sello", "Sello"),
];
const RAZONES: [&str; 6] = [
    "Sin indicar",
    "Soy el autor de este documento",
    "He revisado este documento",
    "Estoy aprobando este documento",
    "Certifico la precisión e integridad de este documento",
    "Estoy de acuerdo con las condiciones definidas",
];
/// Ancho de una miniatura y lado de la muestra de cada estilo.
const MINIATURA: f64 = 70.0;
const MUESTRA: f64 = 57.0;

const GAUDI: &str = "https://www.bccr.fi.cr/cr/es/firma-digital/certificados-de-personas-fisicas.html";
const SOPORTE: &str = "https://edigital.soportefirmadigital.com/sfdj/index?lang=es";
const VALIDADOR: &str = "https://www.centraldirecto.fi.cr/Sitio/FVA_ValidarDocumentoPublico/ValidarDocumentoPublico";
const LICENCIA: &str = "https://github.com/reiterstahl/esign/blob/main/LICENSE";

/// El error de un PDF que se abre, pero que con esa contraseña no se puede firmar.
const NO_DEJA_FIRMAR: &str = "Quien protegió el PDF no permite firmarlo.";

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Corre algo con la aplicación, en el hilo de la ventana. Un diálogo del sistema sigue atendiendo eventos: si uno llega
/// mientras la aplicación está ocupada, espera su turno.
pub fn con_app(f: impl FnOnce(&mut App) + 'static) {
    let mut f = Some(f);
    APP.with(|app| {
        if let Ok(mut app) = app.try_borrow_mut()
            && let (Some(app), Some(f)) = (app.as_mut(), f.take())
        {
            f(app);
        }
    });
    if let Some(f) = f {
        slint::Timer::single_shot(Duration::from_millis(5), move || con_app(f));
    }
}

/// Lo mismo, desde cualquier hilo.
pub fn en_la_ventana(f: impl FnOnce(&mut App) + Send + 'static) {
    _ = slint::invoke_from_event_loop(move || con_app(f));
}

/// El aviso de un documento, tal como se va a firmar.
#[derive(Clone, Debug, PartialEq)]
pub struct AvisoElegido {
    puestos: Vec<Puesto>,
    pub huella: [u8; 32],
    pub mostrar_razon: bool,
    razon: usize,
    estilo: String,
    claro: bool,
}

impl Archivo {
    /// La contraseña con la que hay que firmarlo: vacía si está cifrado y se abre sin ella.
    pub fn clave(&self) -> Option<String> {
        self.protegido.then(|| self.clave.clone().unwrap_or_default())
    }
}

impl AvisoElegido {
    pub fn razon(&self) -> Option<&'static str> {
        (self.razon > 0).then(|| RAZONES[self.razon])
    }

    pub fn sitios(&self) -> Vec<Sitio> {
        self.puestos.iter().map(|p| p.sitio()).collect()
    }
}

/// Lo que se estaba haciendo con un documento cuando se pasó a otro del lote.
struct Borrador {
    pagina: usize,
    lugares: Lugares,
    razon: usize,
    mostrar_razon: bool,
    estilo: String,
    claro: bool,
}

/// La copia firmada de un documento.
#[derive(Clone)]
pub struct Hecho {
    pub ruta: PathBuf,
}

impl Hecho {
    pub fn nuevo(ruta: PathBuf) -> Self {
        Self { ruta }
    }
}

pub struct Archivo {
    pub ruta: PathBuf,
    pub nombre: String,
    pub etiquetado: bool,
    /// Ya trae una firma. El aviso no se puede repetir y con GAUDI va sin él.
    pub firmado: bool,
    /// Está cifrado, aunque se abra sin escribir una contraseña.
    pub protegido: bool,
    /// La contraseña que escribió la persona. Vive solo mientras el archivo está en la ventana.
    clave: Option<String>,
    /// La posición que la persona dejó lista, en un lote.
    pub aviso: Option<AvisoElegido>,
    pub hecho: Option<Hecho>,
    borrador: Option<Borrador>,
    /// Se quitó del lote. Los demás conservan su número.
    quitado: bool,
}

/// El documento que está a la vista.
pub struct Documento {
    pub archivo: usize,
    pub medidas: Vec<(f64, f64)>,
    pub huella: [u8; 32],
}

/// La imagen de un aviso y con qué se pidió.
#[derive(Clone, Default)]
struct Dibujado {
    clave: String,
    imagen: Image,
}

struct Abierto {
    medidas: Vec<(f64, f64)>,
    huella: [u8; 32],
    firmado: bool,
    protegido: bool,
    etiquetado: bool,
}

type AlAbrir = Box<dyn FnOnce(&mut App)>;

pub struct App {
    ventana: slint::Weak<Ventana>,
    dibujante: Dibujante,
    pub carpeta: PathBuf,
    pub preferencias: Preferencias,
    pub estilos: Vec<(String, String)>,
    personal: Option<Arc<AvisoPersonal>>,
    pub firma: Option<Arc<FirmaPropia>>,
    pub persona: Option<Persona>,

    pub pantalla: Pantalla,
    pub ocupado: bool,
    /// Lo que dice el botón de continuar mientras se espera.
    espera: Option<&'static str>,
    pub archivos: Vec<Archivo>,
    recibidos: Vec<PathBuf>,
    desde: Instant,
    pub documento: Option<Documento>,
    /// Lo que sigue cuando termine de abrirse el documento que se pidió.
    pub al_abrir: Option<AlAbrir>,
    pagina: usize,
    lugares: Lugares,
    zoom: f64,
    ajustado: bool,
    mesa: (f64, f64),
    razon: usize,
    mostrar_razon: bool,
    /// Ya se ve la copia firmada: el aviso está dentro de la página.
    firmada: bool,
    pagina_lista: bool,
    /// Posición del aviso cuando empezó el arrastre.
    toma: Option<lugar::Lugar>,
    pub error: String,
    nota: String,

    pub tarjeta: Option<Leida>,
    pub destino: Option<PathBuf>,
    pub fallo_tarjeta: Option<Fallo>,

    pub sesion: Option<Arc<Sesion>>,
    pub lote_gaudi: Option<LoteGaudi>,
    pub gaudi_conectado: bool,
    pub gaudi_tipo: usize,
    pub gaudi_etiquetado: bool,
    pub gaudi_acrobat: bool,
    pub error_gaudi: String,
    pub reenviar_al_conectar: bool,
    pub seguir_al_conectar: bool,
    /// Cambia con cada paso: así una espera vieja sabe que ya no corresponde.
    pub turno: u64,

    pasos: &'static [(&'static str, &'static str)],
    pasos_titulo: String,
    paso: usize,
    pub pasos_fallo: bool,
    pasos_hechos: Vec<PasoDeFirma>,
    en_firma: String,
    /// 0 sin botones, 1 esperando a GAUDI, 2 sigue otro del lote, 3 terminado.
    pub pie: i32,
    pub nota_pasos: String,
    pub error_pasos: String,
    copia: Option<PathBuf>,
    fallo_del_lote: Option<usize>,

    sistema_oscuro: bool,
    pub dialogo: Dialogo,
    /// Con qué sigue la explicación de la red local, en macOS.
    pub al_explicar: Option<fn(&mut App)>,
    pub error_dialogo: String,
    /// El PDF que espera su contraseña, y por qué no se abrió.
    espera_clave: Option<(usize, String)>,
    pub edicion: Edicion,
    pub office: Office,
    pub acerca: Acerca,
    pub recientes: Recientes,
    /// Se pidió cerrar para instalar la versión descargada.
    pub reiniciar: bool,

    pub muestras: Rc<VecModel<Muestra>>,
    miniaturas: Rc<VecModel<Miniatura>>,
    /// Los avisos de la página que se mira, y dónde está cada uno en las miniaturas.
    avisos: Rc<VecModel<AvisoVista>>,
    marcas: Rc<VecModel<Marca>>,
    /// Sube cada vez que hay que traer a la vista el aviso elegido.
    traer: i32,
    // Qué se pidió la última vez, para no dibujar dos veces lo mismo.
    pagina_pedida: String,
    /// Uno por cada aviso puesto, en el mismo orden.
    dibujados: Vec<Dibujado>,
    pub muestras_pedidas: String,
}

/// Nombre y carpeta, para mostrarlos por separado.
pub fn partes(ruta: &Path) -> (String, String) {
    let texto = |o: Option<&std::ffi::OsStr>| o.unwrap_or_default().to_string_lossy().into_owned();
    (texto(ruta.file_name()), texto(ruta.parent().map(Path::as_os_str)))
}

pub fn imagen(m: &Mapa) -> Image {
    if m.datos.len() == m.ancho as usize * m.alto as usize * 3 {
        Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(&m.datos, m.ancho, m.alto))
    } else {
        Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&m.datos, m.ancho, m.alto))
    }
}

/// Los píxeles enteros que ocupa una medida, igual que en `pdfium.rs`.
fn pixeles(puntos: f64, escala: f64) -> f64 {
    (puntos * escala).ceil().max(1.0)
}

/// Cambia solo las filas distintas: así la interfaz no vuelve a crear un aviso mientras se arrastra.
fn actualizar<T: Clone + PartialEq + 'static>(modelo: &VecModel<T>, filas: Vec<T>) {
    while modelo.row_count() > filas.len() {
        modelo.remove(modelo.row_count() - 1);
    }
    for (i, fila) in filas.into_iter().enumerate() {
        match modelo.row_data(i) {
            Some(actual) if actual == fila => {}
            Some(_) => modelo.set_row_data(i, fila),
            None => modelo.push(fila),
        }
    }
}

impl App {
    /// Consulta algo sin quedarse con la aplicación: para abrir un diálogo del sistema.
    pub fn mirar<T>(f: impl FnOnce(&App) -> Option<T>) -> Option<T> {
        APP.with(|app| f(app.try_borrow().ok()?.as_ref()?))
    }

    pub fn ventana(&self) -> Option<Ventana> {
        self.ventana.upgrade()
    }

    pub fn ver<T>(&self, f: impl FnOnce(&Ventana, Estado) -> T) -> Option<T> {
        self.ventana.upgrade().map(|v| f(&v, v.global::<Estado>()))
    }

    /// Píxeles de la pantalla por cada píxel lógico.
    pub fn densidad(&self) -> f64 {
        self.ver(|v, _| f64::from(v.window().scale_factor())).unwrap_or(1.0)
    }

    fn medidas(&self) -> Option<(f64, f64)> {
        self.documento.as_ref().map(|d| d.medidas[self.pagina])
    }

    // El aviso

    fn estilo(&self, nombre: &str, claro: bool) -> Option<Estilo> {
        match nombre {
            "personalizado" => self.personal.clone().map(|aviso| Estilo::Personal { aviso, claro }),
            "mifirma" => self.firma.clone().map(Estilo::MiFirma),
            _ => Estilo::de_nombre(nombre),
        }
    }

    pub fn estilo_de(&self, a: &AvisoElegido) -> Option<Estilo> {
        self.estilo(&a.estilo, a.claro)
    }

    pub fn aviso_actual(&mut self) -> Option<AvisoElegido> {
        let (medidas, d) = (self.medidas()?, self.documento.as_ref()?);
        Some(AvisoElegido {
            puestos: self.lugares.puestos(self.pagina, medidas),
            huella: d.huella,
            mostrar_razon: self.mostrar_razon,
            razon: self.razon,
            estilo: self.preferencias.estilo.clone(),
            claro: self.preferencias.claro,
        })
    }

    /// A nombre de quién se ve el aviso.
    fn persona_visible(&self) -> Option<Persona> {
        if self.pantalla == Pantalla::Gaudi { Some(self.persona_escrita()) } else { self.persona.clone() }
    }

    pub fn datos_de_muestra(&self) -> Datos {
        // La hora cambia de a minutos: así el aviso no se dibuja otra vez en cada segundo.
        let minuto = ahora() / 60 * 60;
        let mut p =
            self.persona_visible().unwrap_or(Persona { nombre: "".into(), identificacion: "".into(), tipo: TIPOS[0].into() });
        if p.nombre.is_empty() {
            p.nombre = NOMBRE_MUESTRA.into();
        }
        if p.identificacion.is_empty() {
            p.identificacion = CEDULA_MUESTRA.into();
        }
        let gaudi = self.preferencias.gaudi;
        Datos {
            nombre: p.nombre,
            identificacion: p.identificacion,
            tipo: p.tipo,
            huella: self.documento.as_ref().map_or_else(|| Sha256::digest(b"").into(), |d| d.huella),
            momento: if gaudi { Momento::Solicitud(minuto) } else { Momento::Firma(minuto) },
            razon: if self.razon > 0 && self.mostrar_razon && !gaudi { RAZONES[self.razon].into() } else { String::new() },
            cadena: Vec::new(),
            muestra: false,
        }
    }

    pub fn pedir_aviso(
        &self,
        lugar: Lugar,
        diseno: Diseno,
        datos: Datos,
        escala: f64,
        listo: impl FnOnce(&mut App, Image) + Send + 'static,
    ) {
        self.dibujante.pedir(lugar, move |pdfium, _| {
            let Ok(pdfium) = pdfium else { return };
            let mapa = dibujar(&diseno, &datos, 0)
                .pdf()
                .map_err(|e| e.to_string())
                .and_then(|pdf| pdfium.abrir(pdf, None))
                .and_then(|d| d.transparente(0, escala));
            if let Ok(mapa) = mapa {
                en_la_ventana(move |app| listo(app, imagen(&mapa)));
            }
        });
    }

    // Mostrar

    /// Lleva todo el estado a la interfaz y pide las imágenes que falten.
    pub fn mostrar(&mut self) {
        let densidad = self.densidad();
        let medidas = self.medidas();
        self.ver(|v, e| {
            v.global::<Tema>().set_oscuro(self.oscuro());
            e.set_pantalla(self.pantalla);
            e.set_ocupado(self.ocupado);
            e.set_muestra(self.estilos.iter().position(|(id, _)| *id == self.preferencias.estilo).unwrap_or(0) as i32);
            let fondo = if self.preferencias.claro { "Usar fondo oscuro" } else { "Usar fondo claro" };
            e.set_cambiar_fondo(if self.preferencias.estilo == "personalizado" { fondo } else { "" }.into());
            e.set_tiene_firma(self.firma.is_some());
            e.set_formato(FORMATOS.iter().position(|f| *f == self.lugares.formato()).unwrap_or(0) as i32);
            e.set_modo(self.preferencias.gaudi.into());
            e.set_razon(self.razon as i32);
            e.set_mostrar_razon(self.mostrar_razon);
            let (error, nada) = (SharedString::from(self.error.as_str()), SharedString::new());
            let inicio = self.pantalla == Pantalla::Inicio;
            e.set_error_inicio(if inicio { error.clone() } else { nada.clone() });
            e.set_error_editor(if inicio { nada } else { error });
            e.set_nota_editor(self.nota.as_str().into());
            e.set_dialogo(self.dialogo);
            e.set_error_dialogo(self.error_dialogo.as_str().into());
            e.set_aviso_visible(self.pagina_lista && self.se_ve_el_aviso());
            e.set_gaudi_tipo(self.gaudi_tipo as i32);
            e.set_gaudi_etiquetado(self.gaudi_etiquetado);
            e.set_gaudi_acrobat(self.gaudi_acrobat);
            e.set_gaudi_asistida(mundo::en_mac());
            e.set_gaudi_reenvio(self.reenviar_al_conectar);
            e.set_error_gaudi(self.error_gaudi.as_str().into());
        });
        self.mostrar_acerca();
        self.mostrar_recientes();
        self.mostrar_lote();
        self.mostrar_pasos();
        self.mostrar_tarjeta();
        self.mostrar_firma();
        self.mostrar_office();
        if let (Some(d), Some((ancho, alto))) = (&self.documento, medidas) {
            let nombre: SharedString = self.archivos[d.archivo].nombre.as_str().into();
            let (paginas, escala) = (d.medidas.len(), self.zoom * densidad);
            let puestos = self.lugares.puestos(self.pagina, (ancho, alto));
            let logico = |n: f64| (n / densidad) as f32;
            let marca = |p: &Puesto| {
                let (l, (a, b), (ancho, alto)) = (p.lugar, p.lugar.medidas(), d.medidas[p.pagina]);
                let [x, y, ancho, alto] = [l.x / ancho, l.y / alto, a / ancho, b / alto].map(|n| n as f32);
                Marca { pagina: p.pagina as i32, x, y, ancho, alto }
            };
            let (firmado, sin_aviso) = (self.archivos[d.archivo].firmado, self.va_sin_aviso(d.archivo));
            actualizar(&self.marcas, if self.firmada || sin_aviso { Vec::new() } else { puestos.iter().map(marca).collect() });
            let resumen = match puestos.len() {
                0 | 1 => String::new(),
                n => format!("Una firma, {n} avisos en {}.", nombrar_paginas(&puestos)),
            };
            self.dibujados.resize_with(puestos.len(), Default::default);
            let actual = self.pagina;
            for (i, p) in puestos.iter().enumerate().filter(|(_, p)| p.pagina == actual) {
                self.pedir_aviso_puesto(i, p.lugar.formato, p.lugar.escala * escala);
            }
            let elegido = self.lugares.elegido();
            let vista = |(i, p): (usize, &Puesto)| {
                let (l, (a, b)) = (p.lugar, p.lugar.formato.medidas());
                AvisoVista {
                    numero: i as i32,
                    x: logico((l.x * escala).round()),
                    y: logico((l.y * escala).round()),
                    ancho: logico(pixeles(a, l.escala * escala)),
                    alto: logico(pixeles(b, l.escala * escala)),
                    imagen: self.dibujados[i].imagen.clone(),
                    elegido: i == elegido,
                }
            };
            let vistas: Vec<_> = puestos.iter().enumerate().filter(|(_, p)| p.pagina == actual).map(vista).collect();
            let elegido = vistas.iter().find(|a| a.elegido).cloned();
            actualizar(&self.avisos, vistas);
            self.ver(|_, e| {
                e.set_documento(nombre);
                e.set_pagina(self.pagina as i32);
                e.set_paginas(paginas as i32);
                e.set_zoom((self.zoom * 100.0).round() as i32);
                e.set_pagina_ancho(logico(pixeles(ancho, escala)));
                e.set_pagina_alto(logico(pixeles(alto, escala)));
                e.set_hay_elegido(elegido.is_some());
                e.set_aviso_elegido(elegido.unwrap_or_default());
                e.set_avisos_puestos(puestos.len() as i32);
                e.set_resumen_avisos(resumen.into());
                e.set_ya_firmado(firmado);
                e.set_sin_aviso(sin_aviso);
                e.set_traer_aviso(self.traer);
            });
            self.pedir_pagina(escala);
        } else {
            self.ver(|_, e| e.set_documento(SharedString::new()));
        }
        self.pedir_muestras(densidad);
    }

    fn oscuro(&self) -> bool {
        self.preferencias.oscuro.unwrap_or(self.sistema_oscuro)
    }

    /// La barra de título la dibuja el sistema: se le dice qué tema eligió la persona, o que siga el suyo.
    fn vestir_marco(&self) {
        let tema = self.preferencias.oscuro.map(|o| if o { Theme::Dark } else { Theme::Light });
        self.ver(|v, _| v.window().with_winit_window(|w| w.set_theme(tema)));
    }

    fn tema_del_sistema(&mut self, tema: Theme) {
        // Con un tema elegido, lo que llega es ese mismo y no el del sistema.
        if self.preferencias.oscuro.is_none() {
            self.sistema_oscuro = tema == Theme::Dark;
            self.mostrar();
        }
    }

    fn pedir_pagina(&mut self, escala: f64) {
        let Some(d) = &self.documento else { return };
        let clave = format!("{}|{}|{escala:.4}", d.archivo, self.pagina);
        if clave == self.pagina_pedida {
            return;
        }
        self.pagina_pedida.clone_from(&clave);
        let indice = self.pagina;
        self.dibujante.pedir(Lugar::Pagina, move |_, abierto| {
            let Some(mapa) = abierto.as_ref().and_then(|d| d.pagina(indice, escala).ok()) else { return };
            en_la_ventana(move |app| {
                if app.pagina_pedida == clave {
                    app.pagina_lista = true;
                    app.ver(|_, e| {
                        e.set_imagen_pagina(imagen(&mapa));
                        e.set_aviso_visible(app.se_ve_el_aviso());
                    });
                }
            });
        });
    }

    fn se_ve_el_aviso(&self) -> bool {
        !self.firmada && !self.sin_aviso()
    }

    fn clave_del_aviso(&self) -> String {
        let huella = self.documento.as_ref().map(|d| d.huella);
        format!("{:?}|{}|{:?}|{}", self.persona_visible(), self.preferencias.gaudi, huella, ahora() / 60)
    }

    fn pedir_aviso_puesto(&mut self, i: usize, formato: Formato, escala: f64) {
        let p = &self.preferencias;
        let clave = format!(
            "{}|{formato:?}|{}|{}|{}|{escala:.4}|{}",
            p.estilo, p.claro, self.razon, self.mostrar_razon, self.clave_del_aviso()
        );
        let Some(estilo) = self.estilo(&p.estilo, p.claro) else { return };
        if self.firmada || clave == self.dibujados[i].clave {
            return;
        }
        self.dibujados[i].clave.clone_from(&clave);
        let datos = self.datos_de_muestra();
        self.pedir_aviso(Lugar::Aviso(i), Diseno { estilo, formato }, datos, escala.min(12.0), move |app, imagen| {
            for (n, d) in app.dibujados.iter_mut().enumerate().filter(|(_, d)| d.clave == clave) {
                d.imagen = imagen.clone();
                let fila = app.avisos.iter().position(|a| a.numero == n as i32);
                if let Some((fila, a)) = fila.and_then(|f| Some((f, app.avisos.row_data(f)?))) {
                    app.avisos.set_row_data(fila, AvisoVista { imagen: imagen.clone(), ..a });
                }
            }
        });
    }

    /// Los estilos en el panel, o el aviso grande de la pantalla de inicio.
    fn pedir_muestras(&mut self, densidad: f64) {
        let inicio = self.pantalla == Pantalla::Inicio;
        let estilo_inicio = if inicio { self.preferencias.estilo.as_str() } else { "" };
        let clave =
            format!("{estilo_inicio}|{}|{densidad}|{}", self.preferencias.claro, self.clave_del_aviso());
        if clave == self.muestras_pedidas || !(inicio || self.pantalla == Pantalla::Editor) {
            return;
        }
        self.muestras_pedidas = clave;
        let mut datos = self.datos_de_muestra();
        if inicio {
            datos.razon.clear();
            let Some(estilo) = self.estilo(estilo_inicio, self.preferencias.claro) else { return };
            let diseno = Diseno { estilo, formato: Formato::Estandar };
            self.pedir_aviso(Lugar::Aviso(0), diseno, datos, 1.2 * densidad, |app, i| {
                app.ver(|_, e| e.set_aviso_inicio(i));
            });
            return;
        }
        for (i, (id, _)) in self.estilos.iter().enumerate() {
            let Some(estilo) = self.estilo(id, self.preferencias.claro) else { continue };
            let diseno = Diseno { estilo, formato: Formato::Cuadro };
            self.pedir_aviso(Lugar::Muestra(i), diseno, datos.clone(), MUESTRA * densidad / 120.0, move |app, imagen| {
                if let Some(m) = app.muestras.row_data(i) {
                    app.muestras.set_row_data(i, Muestra { imagen, ..m });
                }
            });
        }
    }

    fn pedir_miniatura(&self, i: usize) {
        let Some(d) = &self.documento else { return };
        let (archivo, escala) = (d.archivo, MINIATURA * self.densidad() / d.medidas[i].0);
        self.dibujante.pedir(Lugar::Miniatura(i), move |_, abierto| {
            let Some(mapa) = abierto.as_ref().and_then(|d| d.pagina(i, escala).ok()) else { return };
            en_la_ventana(move |app| {
                if app.documento.as_ref().is_some_and(|d| d.archivo == archivo)
                    && let Some(m) = app.miniaturas.row_data(i)
                {
                    app.miniaturas.set_row_data(i, Miniatura { imagen: imagen(&mapa), lista: true, ..m });
                }
            });
        });
    }

    // Documentos

    pub fn error(&mut self, mensaje: &str) {
        self.error = mensaje.into();
        self.mostrar();
    }

    /// Mientras se trabaja no se puede cambiar nada. `espera` es lo que dice el botón de continuar.
    pub fn ocupar(&mut self, espera: Option<&'static str>) {
        (self.ocupado, self.espera) = (true, espera);
        self.error.clear();
        self.nota.clear();
        self.mostrar();
    }

    pub fn desocupar(&mut self) {
        (self.ocupado, self.espera) = (false, None);
    }

    pub fn puede_agregar(&self) -> bool {
        !self.ocupado && self.pie != 1 && self.lote_gaudi.is_none() && self.dialogo == Dialogo::Ninguno
    }

    /// Archivos que mandó otro proceso. El Explorador abre uno por archivo, así que se juntan los que llegan seguidos.
    fn recibir(&mut self, rutas: Vec<PathBuf>) {
        self.ver(|v, _| {
            v.window().set_minimized(false);
            v.window().with_winit_window(|w| w.focus_window())
        });
        self.recibidos.extend(rutas);
        self.entregar_luego();
    }

    fn entregar_luego(&mut self) {
        const JUNTAR: Duration = Duration::from_millis(400);
        let cuantos = self.recibidos.len();
        if cuantos == 0 {
            return;
        }
        slint::Timer::single_shot(JUNTAR, move || {
            con_app(move |a| {
                // Si llegaron más, ya hay otra espera en camino.
                if a.recibidos.len() != cuantos {
                    return;
                }
                if !a.puede_agregar() {
                    return a.entregar_luego();
                }
                let rutas = std::mem::take(&mut a.recibidos);
                // Al abrir varios juntos se queda a la vista el primero.
                let primero = a.documento.as_ref().map(|d| d.archivo).filter(|_| a.desde.elapsed() < Duration::from_secs(5));
                a.agregar(rutas);
                if let Some(i) = primero.filter(|i| a.archivos.get(*i).is_some_and(|f| !f.quitado)) {
                    a.activar(i);
                }
            })
        });
    }

    pub fn agregar(&mut self, rutas: Vec<PathBuf>) {
        if !self.puede_agregar() {
            return;
        }
        let rutas: Vec<PathBuf> = rutas
            .into_iter()
            // La ruta completa evita abrir dos veces el mismo archivo.
            .map(|r| std::path::absolute(&r).unwrap_or(r))
            .filter(|r| r.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) && r.is_file())
            .collect();
        if rutas.is_empty() {
            return self.error("Elegí al menos un archivo PDF.");
        }
        self.guardar_borrador();
        if self.pendientes().is_empty() {
            self.archivos.clear();
            self.documento = None;
        }
        let mut primero = None;
        for ruta in rutas {
            let i = self.archivos.iter().position(|a| a.ruta == ruta).unwrap_or_else(|| {
                let nombre = partes(&ruta).0;
                let nuevo =
                    Archivo { ruta, nombre, etiquetado: false, firmado: false, protegido: false, clave: None, aviso: None, hecho: None, borrador: None, quitado: false };
                self.archivos.push(nuevo);
                self.archivos.len() - 1
            });
            self.archivos[i].quitado = false;
            primero.get_or_insert(i);
        }
        if let Some(i) = primero {
            self.activar(i);
        }
    }

    fn guardar_borrador(&mut self) {
        let Some(d) = &self.documento else { return };
        self.archivos[d.archivo].borrador = Some(Borrador {
            pagina: self.pagina,
            lugares: self.lugares.clone(),
            razon: self.razon,
            mostrar_razon: self.mostrar_razon,
            estilo: self.preferencias.estilo.clone(),
            claro: self.preferencias.claro,
        });
    }

    pub fn activar(&mut self, i: usize) {
        if !self.firmada {
            self.guardar_borrador();
        }
        let (ruta, clave) = (self.archivos[i].ruta.clone(), self.archivos[i].clave.clone());
        self.dibujante.olvidar_paginas();
        self.abrir_archivo(ruta, clave, move |app, resultado| app.abierto(i, resultado));
        self.ocupar(None);
    }

    fn abrir_archivo(
        &self,
        ruta: PathBuf,
        clave: Option<String>,
        listo: impl FnOnce(&mut App, Result<Abierto, String>) + Send + 'static,
    ) {
        self.dibujante.pedir(Lugar::Documento, move |pdfium, abierto| {
            let resultado = pdfium.as_ref().map_err(Clone::clone).and_then(|pdfium| {
                let contenido = std::fs::read(&ruta).map_err(|_| "No se pudo leer el archivo.".to_string())?;
                let huella = Sha256::digest(&contenido).into();
                let firmado = firmar::parece_firmado(&contenido);
                // Si no nombra ningún cifrado, no hace falta leerlo entero para saberlo.
                let cifrado = contenido.windows(8).any(|b| b == b"/Encrypt").then(|| contenido.clone());
                let nuevo = pdfium.abrir(contenido, clave.as_deref())?;
                let protegido = match cifrado {
                    Some(contenido) => {
                        let pdf = Pdf::abrir_con(contenido, Some(clave.as_deref().unwrap_or_default())).map_err(|e| e.to_string())?;
                        if !pdf.permite_firmar().map_err(|e| e.to_string())? {
                            return Err(NO_DEJA_FIRMAR.into());
                        }
                        pdf.esta_cifrado()
                    }
                    None => false,
                };
                let medidas = (0..nuevo.paginas()).map(|n| nuevo.medidas(n)).collect::<Result<_, _>>()?;
                let datos = Abierto { medidas, huella, firmado, protegido, etiquetado: nuevo.etiquetado() };
                *abierto = Some(nuevo);
                Ok(datos)
            });
            en_la_ventana(move |app| listo(app, resultado));
        });
    }

    fn abierto(&mut self, archivo: usize, resultado: Result<Abierto, String>) {
        self.desocupar();
        let seguir = self.al_abrir.take();
        let a = match resultado {
            Ok(a) => a,
            Err(e) if self.lote_gaudi.is_none() && [PIDE_CLAVE, NO_DEJA_FIRMAR].contains(&e.as_str()) => {
                return self.pedir_clave(archivo, e);
            }
            Err(e) => return self.no_se_abrio(archivo, &e),
        };
        if self.dialogo == Dialogo::Clave {
            self.dialogo = Dialogo::Ninguno;
        }
        let alto = |(ancho, alto): (f64, f64)| (MINIATURA * alto / ancho) as f32;
        self.miniaturas.set_vec(
            a.medidas.iter().map(|m| Miniatura { alto: alto(*m), ..Default::default() }).collect::<Vec<_>>(),
        );
        let datos = &mut self.archivos[archivo];
        (datos.etiquetado, datos.firmado, datos.protegido) = (a.etiquetado, a.firmado, a.protegido);
        let paginas = a.medidas.len();
        (self.pagina, self.lugares, self.firmada) = (0, Lugares::default(), false);
        if let Some(mut b) = self.archivos[archivo].borrador.take() {
            b.lugares.acomodar(&a.medidas);
            self.pagina = b.pagina.min(paginas - 1);
            (self.lugares, self.razon, self.mostrar_razon) = (b.lugares, b.razon, b.mostrar_razon);
            (self.preferencias.estilo, self.preferencias.claro) = (b.estilo, b.claro);
        }
        self.documento = Some(Documento { archivo, medidas: a.medidas, huella: a.huella });
        self.pagina_nueva();
        self.ajustar_zoom();
        let error = std::mem::take(&mut self.error);
        self.ir(Pantalla::Editor);
        self.error(&error);
        if let Some(seguir) = seguir {
            seguir(self);
        } else if self.preferencias.gaudi && !self.gaudi_conectado {
            self.pedir_conexion(false);
        }
    }

    fn no_se_abrio(&mut self, archivo: usize, e: &str) {
        if self.dialogo == Dialogo::Clave {
            self.dialogo = Dialogo::Ninguno;
        }
        let e = format!("{}: {e}", self.archivos[archivo].nombre);
        (self.archivos[archivo].aviso, self.archivos[archivo].clave) = (None, None);
        if self.lote_gaudi.is_some() {
            return self.lote_terminado(Some(e), Some(archivo));
        }
        self.archivos[archivo].quitado = true;
        // Con varios archivos, uno que no se puede leer no impide abrir los demás.
        match self.pendientes().first() {
            Some(&otro) if self.documento.is_none() => self.activar(otro),
            Some(_) => {}
            None => {
                self.archivos.clear();
                self.documento = None;
                self.ir(Pantalla::Inicio);
            }
        }
        self.error(&e);
    }

    /// El diálogo queda abierto hasta que el PDF se abra o la persona cancele.
    fn pedir_clave(&mut self, archivo: usize, motivo: String) {
        let escribio = self.archivos[archivo].clave.take().is_some();
        let de_permisos = motivo == NO_DEJA_FIRMAR;
        let (nombre, texto) = if de_permisos {
            ("Contraseña de permisos", "Se puede ver, pero quien lo protegió no permite firmarlo. Escribí la contraseña de permisos.")
        } else {
            ("Contraseña del PDF", "Escribí la contraseña para abrirlo y firmarlo.")
        };
        let error = match (escribio, de_permisos) {
            (false, _) => "",
            (true, false) => "La contraseña no es correcta.",
            (true, true) => "Esa contraseña no permite firmarlo.",
        };
        let archivo_visible = self.archivos[archivo].nombre.clone();
        self.espera_clave = Some((archivo, motivo));
        self.ver(|_, e| {
            e.set_clave(SharedString::new());
            e.set_clave_archivo(archivo_visible.into());
            e.set_clave_nombre(nombre.into());
            e.set_clave_texto(texto.into());
        });
        self.abrir_dialogo(Dialogo::Clave);
        self.error_dialogo = error.into();
        self.mostrar();
    }

    fn usar_clave(&mut self) {
        let clave = self.ver(|_, e| e.get_clave().to_string()).unwrap_or_default();
        if self.ocupado || clave.is_empty() {
            return;
        }
        let Some((archivo, _)) = self.espera_clave.take() else { return };
        self.ver(|_, e| e.set_clave(SharedString::new()));
        self.error_dialogo.clear();
        self.archivos[archivo].clave = Some(clave);
        self.activar(archivo);
    }

    /// Lo que hay en pantalla ya no corresponde a la página.
    fn pagina_nueva(&mut self) {
        self.pagina_pedida.clear();
        self.pagina_lista = false;
        self.ver(|_, e| e.set_imagen_pagina(Image::default()));
    }

    pub fn ir(&mut self, pantalla: Pantalla) {
        self.turno_nuevo();
        self.pantalla = pantalla;
        self.pie = 0;
        for texto in [&mut self.error, &mut self.nota, &mut self.error_gaudi, &mut self.en_firma] {
            texto.clear();
        }
        self.nota_pasos.clear();
        self.error_pasos.clear();
        self.copia = None;
        self.ver(|_, e| e.set_pin(SharedString::new()));
        self.mostrar();
    }

    pub fn turno_nuevo(&mut self) -> u64 {
        self.turno += 1;
        self.turno
    }

    // Lote

    pub fn pendientes(&self) -> Vec<usize> {
        let falta = |a: &Archivo| !a.quitado && a.hecho.is_none();
        (0..self.archivos.len()).filter(|i| falta(&self.archivos[*i])).collect()
    }

    fn vigentes(&self) -> Vec<usize> {
        (0..self.archivos.len()).filter(|i| !self.archivos[*i].quitado).collect()
    }

    pub fn es_lote(&self) -> bool {
        self.vigentes().len() > 1
    }

    fn mostrar_lote(&mut self) {
        let actual = self.documento.as_ref().map(|d| d.archivo);
        // Si se cambia algo después de guardar la posición, hay que guardarla otra vez.
        if self.pantalla == Pantalla::Editor && let Some(i) = actual {
            let puesto = self.aviso_actual();
            self.archivos[i].aviso.take_if(|guardado| Some(&*guardado) != puesto.as_ref());
        }
        let (vigentes, pendientes) = (self.vigentes(), self.pendientes());
        let listos = pendientes.iter().filter(|i| self.archivos[**i].aviso.is_some()).count();
        let lote = vigentes.len() > 1;
        let nombre = |i: &usize| {
            let a = &self.archivos[*i];
            let repetido = vigentes.iter().filter(|j| self.archivos[**j].nombre == a.nombre).count() > 1;
            let situacion = match (&a.hecho, &a.aviso) {
                (Some(_), _) => "Firmado",
                (None, Some(_)) => "Listo",
                _ => "Pendiente",
            };
            let donde = if repetido { format!(" ({})", partes(&a.ruta).1) } else { String::new() };
            SharedString::from(format!("{}{donde} · {situacion}", a.nombre))
        };
        self.ver(|_, e| {
            let nombres: Vec<_> = if lote { vigentes.iter().map(nombre).collect() } else { Vec::new() };
            if !e.get_lote().iter().eq(nombres.iter().cloned()) {
                e.set_lote(ModelRc::new(VecModel::from(nombres)));
            }
            e.set_lote_elegido(vigentes.iter().position(|i| Some(*i) == actual).map_or(-1, |i| i as i32));
            let estado = format!("{listos} de {} avisos listos", pendientes.len());
            e.set_lote_estado(if pendientes.is_empty() { "Todos firmados".into() } else { estado.into() });
            let guardada = actual.is_some_and(|i| self.archivos[i].aviso.is_some());
            e.set_puede_guardar_posicion(!guardada && actual.is_some_and(|i| self.archivos[i].hecho.is_none()));
            let guardar = if guardada { "Posición guardada" } else { "Guardar posición" };
            e.set_guardar_posicion(if lote { guardar } else { "" }.into());
            e.set_continuar(match self.espera {
                Some(espera) => espera.into(),
                None if lote => "Firmar todos".into(),
                None if self.preferencias.gaudi => "Continuar con GAUDI".into(),
                None => "Continuar con la tarjeta".into(),
            });
            e.set_puede_continuar(!lote || (!pendientes.is_empty() && listos == pendientes.len()));
            let n = pendientes.len();
            e.set_gaudi_texto(if lote { format!("Firmar {n} PDFs con GAUDI") } else { "Preparar para GAUDI".into() }.into());
        });
    }

    fn guardar_aviso(&mut self) {
        let (Some(i), aviso) = (self.documento.as_ref().map(|d| d.archivo), self.aviso_actual()) else { return };
        self.archivos[i].aviso = aviso;
        match self.pendientes().into_iter().find(|i| self.archivos[*i].aviso.is_none()) {
            Some(siguiente) => self.activar(siguiente),
            None => self.mostrar(),
        }
    }

    fn quitar_del_lote(&mut self) {
        let Some(i) = self.documento.as_ref().map(|d| d.archivo) else { return };
        self.archivos[i].quitado = true;
        match self.pendientes().first() {
            Some(&otro) => self.activar(otro),
            None => self.lote_terminado(None, None),
        }
    }

    // Pasos y resultado

    pub fn firmando(&mut self, titulo: &str, pasos: &'static [(&'static str, &'static str)], actual: usize) {
        if self.pantalla != Pantalla::Pasos {
            self.ir(Pantalla::Pasos);
        }
        self.turno_nuevo();
        self.pasos_titulo = titulo.into();
        (self.pasos, self.paso, self.pasos_fallo, self.pie) = (pasos, actual, false, 0);
        self.pasos_hechos.clear();
        self.nota_pasos.clear();
        self.mostrar();
    }

    pub fn paso_actual(&mut self, paso: usize) {
        self.paso = paso;
        self.mostrar();
    }

    pub fn en_firma(&mut self, archivo: usize, orden: usize, total: usize) {
        self.en_firma = format!("{orden} de {total} · {}", self.archivos[archivo].nombre);
    }

    fn mostrar_pasos(&self) {
        let pasos: Vec<PasoDeFirma> = if self.pasos_hechos.is_empty() {
            let situacion = |i: usize| match i.cmp(&self.paso) {
                std::cmp::Ordering::Less => 0,
                std::cmp::Ordering::Equal if self.pasos_fallo => 3,
                std::cmp::Ordering::Equal => 1,
                std::cmp::Ordering::Greater => 2,
            };
            let paso = |(i, (nombre, detalle)): (usize, &(&str, &str))| PasoDeFirma {
                nombre: (*nombre).into(),
                detalle: (*detalle).into(),
                situacion: situacion(i),
            };
            self.pasos.iter().enumerate().map(paso).collect()
        } else {
            self.pasos_hechos.clone()
        };
        self.ver(|_, e| {
            e.set_pasos_titulo(self.pasos_titulo.as_str().into());
            if !e.get_pasos().iter().eq(pasos.iter().cloned()) {
                e.set_pasos(ModelRc::new(VecModel::from(pasos)));
            }
            e.set_en_firma(self.en_firma.as_str().into());
            e.set_en_lote_listo(self.pantalla == Pantalla::LoteListo);
            e.set_pie(self.pie);
            e.set_nota_pasos(self.nota_pasos.as_str().into());
            e.set_error_pasos(self.error_pasos.as_str().into());
            let (archivo, carpeta) = self.copia.as_deref().map(partes).unwrap_or_default();
            e.set_copia_archivo(archivo.into());
            e.set_copia_carpeta(carpeta.into());
        });
    }

    /// Un documento solo, ya firmado: se muestra la copia.
    pub fn terminado(&mut self, nombre: &str, sello: &str, hora: &str, nota: String) {
        let Some(ruta) =
            self.documento.as_ref().and_then(|d| self.archivos[d.archivo].hecho.as_ref()).map(|h| h.ruta.clone())
        else {
            return;
        };
        self.guardar_borrador();
        let puestos = self.medidas().map(|m| self.lugares.puestos(self.pagina, m)).unwrap_or_default();
        self.ir(Pantalla::Pasos);
        self.pasos_titulo = "Tu copia está firmada".into();
        let hecho = |nombre: &str, detalle: &str| PasoDeFirma { nombre: nombre.into(), detalle: detalle.into(), situacion: 0 };
        self.pasos_hechos =
            vec![hecho("Firma digital", nombre), hecho(sello, hora), hecho("Datos de validación", "Guardados dentro del PDF.")];
        if puestos.len() > 1 {
            let paso = hecho(&format!("{} avisos", puestos.len()), &format!("En {}.", nombrar_paginas(&puestos)));
            self.pasos_hechos.insert(1, paso);
        }
        if self.sin_aviso() {
            self.pasos_hechos.insert(1, hecho("Firmas anteriores", "No se tocaron. La tuya va sin aviso visible."));
        }
        let clave = self.documento.as_ref().and_then(|d| self.archivos[d.archivo].clave());
        if clave.is_some() {
            self.pasos_hechos.push(hecho("Contraseña", "La copia queda con la misma protección."));
        }
        (self.pie, self.nota_pasos, self.copia) = (3, nota, Some(ruta.clone()));
        self.mostrar();
        self.abrir_archivo(ruta, clave, move |app, resultado| {
            // La copia ya está guardada. Si no se puede mostrar, queda a la vista la página de antes.
            if resultado.is_ok() && app.pie == 3 {
                app.firmada = true;
                app.pagina_pedida.clear();
                let mut paginas: Vec<usize> = puestos.iter().map(|p| p.pagina).collect();
                paginas.dedup();
                paginas.into_iter().for_each(|p| app.pedir_miniatura(p));
                app.mostrar();
            }
        });
    }

    pub fn lote_terminado(&mut self, error: Option<String>, fallo: Option<usize>) {
        self.lote_gaudi = None;
        self.sesion = None;
        self.fallo_del_lote = fallo;
        let hechos: Vec<&Hecho> = self.archivos.iter().filter(|a| !a.quitado).filter_map(|a| a.hecho.as_ref()).collect();
        let titulo = format!("{} de {} PDFs firmados", hechos.len(), self.vigentes().len());
        let resultados: Vec<Resultado> = hechos
            .iter()
            .map(|h| partes(&h.ruta))
            .map(|(archivo, carpeta)| Resultado { archivo: archivo.into(), carpeta: carpeta.into() })
            .collect();
        self.ver(|_, e| e.set_resultados(ModelRc::new(VecModel::from(resultados))));
        self.ir(Pantalla::LoteListo);
        (self.pasos_titulo, self.pie) = (titulo, 3);
        if let Some(e) = error {
            let nombre = fallo.map(|i| format!("{}: ", self.archivos[i].nombre)).unwrap_or_default();
            self.error_pasos = if e.starts_with(&nombre) { e } else { nombre + &e };
        }
        self.mostrar();
    }

    fn regresar(&mut self) {
        let falta = self.pendientes();
        let elegido = self.fallo_del_lote.take().filter(|i| falta.contains(i)).or(falta.first().copied());
        let actual = self.documento.as_ref().map(|d| d.archivo).filter(|i| !self.archivos[*i].quitado);
        let Some(i) = elegido.or(actual).or(self.vigentes().first().copied()) else { return self.nuevo() };
        if falta.is_empty() {
            self.archivos.iter_mut().for_each(|a| a.hecho = None);
        }
        self.activar(i);
    }

    fn nuevo(&mut self) {
        self.dibujante.olvidar_paginas();
        self.dibujante.pedir(Lugar::Documento, |_, abierto| *abierto = None);
        self.archivos.clear();
        self.documento = None;
        self.miniaturas.set_vec(Vec::new());
        (self.gaudi_conectado, self.firmada, self.fallo_del_lote) = (false, false, None);
        (self.lugares, self.pagina, self.razon, self.mostrar_razon) = (Lugares::default(), 0, 0, true);
        self.pagina_nueva();
        self.muestras_pedidas.clear();
        self.ir(Pantalla::Inicio);
    }

    pub fn abrir_afuera(&mut self, ruta: Option<PathBuf>) {
        if let Some(ruta) = ruta
            && let Err(e) = sistema::abrir(ruta.as_os_str())
        {
            self.error_pasos = e;
            self.mostrar();
        }
    }

    // Diálogos

    pub fn abrir_dialogo(&mut self, d: Dialogo) {
        self.error_dialogo.clear();
        self.dialogo = d;
        self.mostrar();
    }

    pub fn cerrar_dialogo(&mut self) {
        if self.ocupado && self.dialogo != Dialogo::Acerca {
            return;
        }
        self.dialogo = Dialogo::Ninguno;
        if self.al_explicar.is_some() {
            self.mostrar();
            return self.red_local_explicada();
        }
        if let Some((archivo, motivo)) = self.espera_clave.take() {
            self.ver(|_, e| e.set_clave(SharedString::new()));
            return self.no_se_abrio(archivo, &motivo);
        }
        (self.reenviar_al_conectar, self.seguir_al_conectar) = (false, false);
        self.error_dialogo.clear();
        self.mostrar();
        self.seguir_revisando();
    }

    // Página y zoom

    fn ajustar_zoom(&mut self) {
        if let Some(m) = self.medidas() {
            self.zoom = ajustar(m, self.mesa);
            self.ajustado = true;
        }
    }

    fn ir_a_pagina(&mut self, i: i32) {
        let Some(d) = &self.documento else { return };
        let nueva = i.clamp(0, d.medidas.len() as i32 - 1) as usize;
        if nueva != self.pagina {
            self.pagina = nueva;
            self.lugares.llegar(nueva);
            if self.ajustado {
                self.ajustar_zoom();
            }
            self.pagina_nueva();
            self.mostrar();
        }
    }

    fn arrastrar(&mut self, tipo: i32, dx: f64, dy: f64) {
        let (Some(toma), Some(medidas)) = (self.toma, self.medidas()) else { return };
        let (dx, dy) = (dx / self.zoom, dy / self.zoom);
        if tipo == 0 {
            self.lugares.mover(self.pagina, medidas, toma.x + dx, toma.y + dy, toma.escala);
        } else {
            let (ancho, alto) = toma.medidas();
            self.lugares.estirar(self.pagina, medidas, toma.x, toma.y, ancho + dx, alto + dy);
        }
        self.mostrar();
    }

    fn con_teclado(&mut self, x: i32, y: i32, tamano: bool) {
        let Some(medidas) = self.medidas() else { return };
        let Some(l) = self.lugares.en(self.pagina, medidas) else { return };
        if tamano {
            self.lugares.agrandar(self.pagina, medidas, f64::from(x + y) * 0.04);
        } else {
            self.lugares.mover(self.pagina, medidas, l.x + f64::from(x) * 4.0, l.y + f64::from(y) * 4.0, l.escala);
        }
        self.mostrar();
    }

    fn elegir_aviso(&mut self, i: usize) {
        self.lugares.elegir(i);
        self.mostrar();
    }

    /// Pone otro aviso de la misma firma en una página.
    fn repetir_aviso(&mut self, destino: usize) {
        let Some(d) = &self.documento else { return };
        let (Some(aca), Some(alla)) = (d.medidas.get(self.pagina), d.medidas.get(destino)) else { return };
        let origen = self.lugares.elegido();
        if self.ocupado || self.archivos[d.archivo].firmado || !self.lugares.repetir(self.pagina, *aca, destino, *alla) {
            return;
        }
        // Es igual al otro: así se ve desde el primer momento.
        self.dibujados.extend(self.dibujados.get(origen).cloned());
        self.traer_aviso(destino);
    }

    fn quitar_aviso(&mut self) {
        let i = self.lugares.elegido();
        if !self.ocupado
            && let Some(pagina) = self.lugares.quitar()
        {
            self.dibujados.remove(i);
            // Los que siguen cambiaron de número, y con eso de pedido.
            self.dibujados[i..].iter_mut().for_each(|d| d.clave.clear());
            self.traer_aviso(pagina);
        }
    }

    /// Lleva a la página del aviso elegido y lo deja a la vista.
    fn traer_aviso(&mut self, pagina: usize) {
        self.traer += 1;
        if pagina == self.pagina { self.mostrar() } else { self.ir_a_pagina(pagina as i32) }
    }

    fn elegir_formato(&mut self, formato: Formato) {
        // Se cambia el aviso elegido, así que tiene que verse.
        if let Some(pagina) = self.lugares.pagina_elegida().filter(|p| *p != self.pagina) {
            self.traer_aviso(pagina);
        }
        if let Some(m) = self.medidas() {
            self.lugares.cambiar_formato(self.pagina, m, formato);
            self.mostrar();
        }
    }

    /// Cambió la imagen de un estilo: hay que dibujarlo otra vez y revisar los avisos del lote que lo usaban.
    pub fn olvidar_estilo(&mut self, id: &str, sigue: bool) {
        self.dibujados.iter_mut().for_each(|d| d.clave.clear());
        self.muestras_pedidas.clear();
        for a in &mut self.archivos {
            a.aviso.take_if(|v| v.estilo == id);
            if let Some(b) = a.borrador.as_mut().filter(|b| !sigue && b.estilo == id) {
                b.estilo = Preferencias::default().estilo;
            }
        }
    }

    /// Aplica una elección y la recuerda para la próxima vez.
    pub fn elegir(&mut self, cambio: impl FnOnce(&mut Preferencias)) {
        cambio(&mut self.preferencias);
        self.mostrar();
        _ = self.preferencias.guardar(&self.carpeta);
    }
}

/// Abre el diálogo sin tener tomada la aplicación, porque mientras está abierto siguen llegando eventos.
fn elegir_archivos() {
    let Some((ventana, carpeta)) = App::mirar(|a| {
        let actual = a.documento.as_ref().map(|d| &a.archivos[d.archivo].ruta);
        a.puede_agregar().then_some((a.ventana()?, actual.and_then(|r| r.parent()).map(Path::to_path_buf)))
    }) else {
        return;
    };
    let rutas = dialogos::abrir_varios(ventana.window(), dialogos::PDF, carpeta.as_deref());
    if !rutas.is_empty() {
        con_app(move |app| app.agregar(rutas));
    }
}

/// Una copia con el aviso marcado como muestra, para ver cómo queda sin firmar.
fn exportar() {
    if App::mirar(|a| Some(a.archivos[a.documento.as_ref()?.archivo].protegido)) == Some(true) {
        return con_app(|a| a.error("La muestra no se puede exportar de un PDF con contraseña."));
    }
    let Some((ventana, propuesta)) = App::mirar(|a| {
        let d = a.documento.as_ref()?;
        Some((a.ventana()?, nombre_libre(&a.archivos[d.archivo].ruta, "-vista-previa")))
    }) else {
        return;
    };
    let Some(mut destino) = dialogos::guardar(ventana.window(), dialogos::PDF, &propuesta) else { return };
    if !destino.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
        destino.as_mut_os_string().push(".pdf");
    }
    con_app(move |a| {
        let Some(aviso) = a.aviso_actual() else { return };
        let (Some(estilo), Some(d)) = (a.estilo_de(&aviso), &a.documento) else { return };
        let datos = Datos { muestra: true, ..a.datos_de_muestra() };
        let origen = a.archivos[d.archivo].ruta.clone();
        a.ocupar(None);
        std::thread::spawn(move || {
            let hecho = std::fs::read(&origen)
                .map_err(Into::into)
                .and_then(|original| gaudi::exportar_muestra(&original, &aviso.sitios(), &estilo, &datos))
                .and_then(|copia| sistema::guardar_firmado(&copia, &destino, &origen))
                .map_err(|e| e.to_string());
            en_la_ventana(move |a| {
                a.desocupar();
                match hecho {
                    Ok(()) => {
                        a.nota = format!("Muestra guardada en {}", partes(&destino).0);
                        a.mostrar();
                    }
                    Err(e) => a.error(&e),
                }
            });
        });
    });
}

fn conectar(v: &Ventana) {
    let e = v.global::<Estado>();
    e.set_razones(ModelRc::new(VecModel::from_iter(RAZONES.map(SharedString::from))));
    e.on_abrir(|| slint::Timer::single_shot(Duration::ZERO, elegir_archivos));
    e.on_buscar_tarjeta(|| con_app(App::buscar_tarjeta));
    e.on_cambiar_tema(|| con_app(|a| { let nuevo = !a.oscuro(); a.elegir(|p| p.oscuro = Some(nuevo)); a.vestir_marco() }));
    e.on_ir_a_pagina(|i| con_app(move |a| a.ir_a_pagina(i)));
    e.on_acercar(|cerca| {
        con_app(move |a| {
            if let Some(z) = siguiente_zoom(a.zoom, cerca) {
                (a.zoom, a.ajustado) = (z, false);
                a.mostrar();
            }
        })
    });
    e.on_ajustar_zoom(|| con_app(|a| { a.ajustar_zoom(); a.mostrar() }));
    e.on_mesa_cambio(|ancho, alto| {
        con_app(move |a| {
            a.mesa = (ancho.into(), alto.into());
            if a.ajustado && a.documento.is_some() {
                a.ajustar_zoom();
                a.mostrar();
            }
        })
    });
    e.on_pide_miniatura(|i| con_app(move |a| a.pedir_miniatura(i as usize)));
    e.on_tomar_aviso(|i| {
        con_app(move |a| {
            a.elegir_aviso(i as usize);
            a.toma = a.medidas().and_then(|m| a.lugares.en(a.pagina, m));
        })
    });
    e.on_elegir_aviso(|i| con_app(move |a| a.elegir_aviso(i as usize)));
    e.on_repetir_aviso(|i| con_app(move |a| a.repetir_aviso(i as usize)));
    e.on_quitar_aviso(|| con_app(App::quitar_aviso));
    e.on_arrastrar_aviso(|tipo, dx, dy| con_app(move |a| a.arrastrar(tipo, dx.into(), dy.into())));
    e.on_mover_aviso(|x, y, tamano| con_app(move |a| a.con_teclado(x, y, tamano)));
    e.on_elegir_estilo(|i| {
        con_app(move |a| {
            let id = a.estilos[i as usize].0.clone();
            a.elegir(|p| p.estilo = id);
        })
    });
    e.on_alternar_fondo(|| con_app(|a| a.elegir(|p| p.claro = !p.claro)));
    e.on_elegir_formato(|i| {
        con_app(move |a| a.elegir_formato(FORMATOS[i as usize]))
    });
    e.on_elegir_modo(|i| {
        con_app(move |a| {
            let gaudi = i == 1;
            if a.ocupado || gaudi == a.preferencias.gaudi {
                return;
            }
            a.archivos.iter_mut().for_each(|f| f.hecho = None);
            a.error.clear();
            a.elegir(|p| p.gaudi = gaudi);
            if gaudi {
                a.pedir_conexion(false);
            }
        })
    });
    e.on_elegir_razon(|i| con_app(move |a| { a.razon = i as usize; a.mostrar() }));
    e.on_alternar_razon(|| con_app(|a| { a.mostrar_razon = !a.mostrar_razon; a.mostrar() }));
    e.on_exportar(|| slint::Timer::single_shot(Duration::ZERO, exportar));
    e.on_seguir(|| {
        con_app(|a| {
            if a.ocupado {
                return;
            }
            a.guardar_borrador();
            if a.preferencias.gaudi {
                a.seguir_al_conectar = !a.gaudi_conectado;
                a.continuar_con_gaudi();
            } else {
                a.continuar_con_tarjeta();
            }
        })
    });
    e.on_elegir_del_lote(|i| {
        con_app(move |a| {
            if let Some(&elegido) = a.vigentes().get(i as usize)
                && !a.ocupado
                && a.pantalla == Pantalla::Editor
                && a.archivos[elegido].hecho.is_none()
            {
                a.activar(elegido);
            }
        })
    });
    e.on_quitar_del_lote(|| con_app(App::quitar_del_lote));
    e.on_guardar_aviso(|| con_app(App::guardar_aviso));

    e.on_volver(|| con_app(|a| if !a.ocupado { a.ir(Pantalla::Editor) }));
    e.on_cambiar_destino(|| slint::Timer::single_shot(Duration::ZERO, con_tarjeta::cambiar_destino));
    e.on_pin_editado(|| con_app(|a| { a.fallo_tarjeta = None; a.mostrar() }));
    e.on_firmar_con_tarjeta(|| con_app(App::firmar_con_tarjeta));
    e.on_volver_a_detectar(|| con_app(App::volver_a_detectar));
    e.on_ir_a_gaudi(|| con_app(|a| a.abrir_afuera(Some(GAUDI.into()))));
    e.on_ir_a_soporte(|| con_app(|a| a.abrir_afuera(Some(SOPORTE.into()))));

    e.set_tipos(ModelRc::new(VecModel::from_iter(TIPOS.map(SharedString::from))));
    v.global::<Escritura>().on_cursor(|antes, lugar| formularios::cursor(&antes, lugar as usize) as i32);
    e.on_gaudi_editado(|| con_app(App::persona_editada));
    e.on_gaudi_elegir_tipo(|i| con_app(move |a| { a.gaudi_tipo = i as usize; a.persona_editada() }));
    e.on_alternar_acrobat(|| con_app(|a| { a.gaudi_acrobat = !a.gaudi_acrobat; a.mostrar() }));
    e.on_preparar_gaudi(|| con_app(App::preparar_gaudi));
    e.on_abrir_agente(|| con_app(App::abrir_agente));
    e.on_gaudi_conectado(|| con_app(App::ya_conectado));
    e.on_comprobar_gaudi(|| con_app(|a| a.comprobar(None, true)));
    e.on_elegir_gaudi(|| slint::Timer::single_shot(Duration::ZERO, con_gaudi::elegir_firmado));
    e.on_reenviar_gaudi(|| con_app(|a| a.pedir_conexion(true)));
    e.on_cancelar_gaudi(|| con_app(App::cancelar_gaudi));
    e.on_mostrar_copia_gaudi(|| con_app(App::mostrar_copia_de_gaudi));
    e.on_gaudi_siguiente(|| con_app(App::enviar_siguiente));
    e.on_pausar_lote(|| con_app(|a| a.lote_terminado(None, None)));

    e.on_abrir_copia(|| con_app(|a| { let ruta = a.copia.clone(); a.abrir_afuera(ruta) }));
    e.on_abrir_resultado(|i| {
        con_app(move |a| {
            let hechos = a.archivos.iter().filter(|a| !a.quitado).filter_map(|a| a.hecho.as_ref());
            let ruta = hechos.map(|h| h.ruta.clone()).nth(i as usize);
            a.abrir_afuera(ruta);
        })
    });
    e.on_mostrar_en_carpeta(|| {
        con_app(|a| {
            if a.copia.as_deref().is_some_and(|c| sistema::mostrar_en_carpeta(c).is_err()) {
                a.error_pasos = "No se pudo abrir la carpeta.".into();
                a.mostrar();
            }
        })
    });
    e.on_abrir_validador(|| con_app(|a| a.abrir_afuera(Some(VALIDADOR.into()))));
    e.on_regresar(|| con_app(App::regresar));
    e.on_nuevo(|| con_app(App::nuevo));
    e.on_salir(|| _ = slint::quit_event_loop());

    let previa = if env!("CARGO_PKG_VERSION_MAJOR") == "0" { " · vista previa" } else { "" };
    e.set_version(format!("{}{previa}", env!("CARGO_PKG_VERSION")).into());
    e.on_cerrar_dialogo(|| con_app(App::cerrar_dialogo));
    e.on_usar_clave(|| con_app(App::usar_clave));
    acerca::conectar(&e);
    recientes::conectar(&e);
    mi_firma::conectar(&e);
    con_office::conectar(&e);
    e.on_ver_licencia(|| con_app(|a| a.abrir_afuera(Some(LICENCIA.into()))));

    // Cerrar a mitad de una firma dejaría a la persona sin saber qué pasó.
    v.window().on_close_requested(|| {
        let firmando = App::mirar(|a| Some(a.ocupado && a.pantalla == Pantalla::Pasos)).unwrap_or(false);
        if firmando { slint::CloseRequestResponse::KeepWindowShown } else { slint::CloseRequestResponse::HideWindow }
    });

    // Los archivos que se sueltan llegan de a uno, todos seguidos: se juntan antes de abrirlos.
    let soltados = Rc::new(RefCell::new(Vec::new()));
    let mut vestida = false;
    v.window().on_winit_window_event(move |ventana, evento| {
        if !vestida && let Some(tema) = ventana.with_winit_window(|w| w.theme()) {
            vestida = true;
            con_app(move |a| {
                a.tema_del_sistema(tema.unwrap_or(Theme::Light));
                a.vestir_marco();
            });
        }
        let arrastrando = |si: bool| con_app(move |a| _ = a.ver(|_, e| e.set_arrastrando(si)));
        match evento {
            WindowEvent::ThemeChanged(tema) => {
                let tema = *tema;
                con_app(move |a| a.tema_del_sistema(tema));
            }
            // Slint pone su menú al atender este mismo evento.
            #[cfg(target_os = "macos")]
            WindowEvent::Focused(true) => slint::Timer::single_shot(Duration::ZERO, crate::mac::menu),
            WindowEvent::HoveredFile(_) => arrastrando(true),
            WindowEvent::HoveredFileCancelled => arrastrando(false),
            WindowEvent::DroppedFile(ruta) => {
                arrastrando(false);
                soltados.borrow_mut().push(ruta.clone());
                if soltados.borrow().len() == 1 {
                    let soltados = soltados.clone();
                    slint::Timer::single_shot(Duration::from_millis(30), move || {
                        let rutas = soltados.take();
                        con_app(move |a| a.agregar(rutas));
                    });
                }
            }
            _ => {}
        }
        EventResult::Propagate
    });
}

/// PDFium va junto al programa.
fn biblioteca() -> PathBuf {
    let nombre = if cfg!(windows) { "pdfium.dll" } else if cfg!(target_os = "macos") { "libpdfium.dylib" } else { "libpdfium.so" };
    std::env::current_exe().unwrap_or_default().with_file_name(nombre)
}

/// `unica` dice que esta es la ventana que recibe los archivos de los demás procesos.
/// Devuelve si hay que instalar la versión descargada.
pub fn ejecutar(
    carpeta: PathBuf,
    archivos: Vec<PathBuf>,
    unica: bool,
    acerca: Acerca,
) -> Result<bool, slint::PlatformError> {
    // Se empieza a escuchar cuanto antes; lo que llegue espera a que la ventana esté lista.
    if unica && let Err(e) = instancia::escuchar(&carpeta, |rutas| en_la_ventana(move |a| a.recibir(rutas))) {
        eprintln!("eSign no va a recibir archivos de otras ventanas: {e}");
    }
    // Solo la instancia principal. Leer las copias vencidas no debe demorar la ventana.
    if unica {
        std::thread::spawn(|| sistema::limpiar_copias(&sistema::carpeta_gaudi()));
    }
    let dibujante = Dibujante::nuevo(biblioteca());
    let ventana = Ventana::new()?;
    let personal = std::fs::read(carpeta.join("aviso-personal.json")).ok().and_then(|c| AvisoPersonal::leer(&c));
    let firma = FirmaPropia::cargar(&carpeta);
    let mut estilos: Vec<(String, String)> = ESTILOS.iter().map(|(id, n)| (id.to_string(), n.to_string())).collect();
    if let Some(p) = &personal {
        estilos.push(("personalizado".into(), p.nombre.clone()));
    }
    if firma.is_some() {
        estilos.push(("mifirma".into(), "Mi firma".into()));
    }
    let mut preferencias = Preferencias::cargar(&carpeta);
    let recientes = Recientes::cargar(&carpeta);
    if !estilos.iter().any(|(id, _)| *id == preferencias.estilo) {
        preferencias.estilo = Preferencias::default().estilo;
    }
    let muestras = Rc::new(VecModel::from_iter(
        estilos.iter().map(|(_, nombre)| Muestra { nombre: nombre.into(), ..Default::default() }),
    ));
    let miniaturas = Rc::new(VecModel::default());
    conectar(&ventana);
    let e = Estado::get(&ventana);
    e.set_muestras(muestras.clone().into());
    e.set_miniaturas(miniaturas.clone().into());
    let (avisos, marcas) = (Rc::new(VecModel::default()), Rc::new(VecModel::default()));
    e.set_avisos(avisos.clone().into());
    e.set_marcas(marcas.clone().into());
    let mut app = App {
        ventana: ventana.as_weak(),
        dibujante,
        persona: cargar_persona(&carpeta),
        carpeta,
        preferencias,
        estilos,
        personal: personal.map(Arc::new),
        firma: firma.map(Arc::new),
        pantalla: Pantalla::Inicio,
        ocupado: false,
        espera: None,
        archivos: Vec::new(),
        recibidos: Vec::new(),
        desde: Instant::now(),
        documento: None,
        al_abrir: None,
        pagina: 0,
        lugares: Lugares::default(),
        zoom: 1.0,
        ajustado: true,
        mesa: (832.0, 800.0),
        razon: 0,
        mostrar_razon: true,
        firmada: false,
        pagina_lista: false,
        toma: None,
        error: String::new(),
        nota: String::new(),
        tarjeta: None,
        destino: None,
        fallo_tarjeta: None,
        sesion: None,
        lote_gaudi: None,
        gaudi_conectado: false,
        gaudi_tipo: 0,
        gaudi_etiquetado: false,
        gaudi_acrobat: false,
        error_gaudi: String::new(),
        reenviar_al_conectar: false,
        seguir_al_conectar: false,
        turno: 0,
        pasos: &con_tarjeta::PASOS,
        pasos_titulo: String::new(),
        paso: 0,
        pasos_fallo: false,
        pasos_hechos: Vec::new(),
        en_firma: String::new(),
        pie: 0,
        nota_pasos: String::new(),
        error_pasos: String::new(),
        copia: None,
        fallo_del_lote: None,
        sistema_oscuro: false,
        dialogo: Dialogo::Ninguno,
        al_explicar: None,
        error_dialogo: String::new(),
        espera_clave: None,
        edicion: Edicion::default(),
        office: Office::default(),
        acerca,
        recientes,
        reiniciar: false,
        muestras,
        miniaturas,
        avisos,
        marcas,
        traer: 0,
        pagina_pedida: String::new(),
        dibujados: Vec::new(),
        muestras_pedidas: String::new(),
    };
    app.mostrar();
    if !archivos.is_empty() {
        app.agregar(archivos);
    }
    APP.set(Some(app));
    pantalla::acomodar(&ventana);
    ventana.show()?;
    con_app(App::primera_busqueda);
    acerca::buscar_mas_tarde();
    // La vista previa muestra la hora: se revisa cada tanto si cambió el minuto.
    let reloj = slint::Timer::default();
    reloj.start(slint::TimerMode::Repeated, Duration::from_secs(20), || con_app(App::mostrar));
    let resultado = slint::run_event_loop();
    let reiniciar = APP.take().is_some_and(|a| a.reiniciar);
    resultado.map(|()| reiniciar)
}
