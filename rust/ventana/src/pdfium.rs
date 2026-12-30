//! Lo justo de PDFium para mostrar páginas y avisos. Es la misma biblioteca que usa la versión en Python.
//!
//! PDFium no admite varios hilos: quien crea un `Pdfium` lo usa siempre desde el mismo, y por eso no es `Send`.

use libloading::Library;
use std::ffi::{CString, c_char, c_int, c_ulong, c_void};
use std::marker::PhantomData;
use std::path::Path;
use std::ptr::null_mut;
use std::rc::Rc;

type Puntero = *mut c_void;

const CON_ANOTACIONES: c_int = 0x01;
const ORDEN_RGB: c_int = 0x10;
const BGR: c_int = 2;
const BGRA: c_int = 4;
const FORMULARIO_ACROBAT: c_int = 1;
/// El error de un PDF que no se abre sin contraseña, o con una equivocada.
pub const PIDE_CLAVE: &str = "El PDF está protegido con contraseña.";
/// Píxeles por lado de la imagen de una página.
const LADO_MAXIMO: f64 = 5000.0;

macro_rules! funciones {
    ($($campo:ident = $simbolo:literal: fn($($tipo:ty),*) $(-> $salida:ty)?;)+) => {
        struct Funciones { $($campo: unsafe extern "C" fn($($tipo),*) $(-> $salida)?),+ }
        impl Funciones {
            unsafe fn cargar(b: &Library) -> Result<Self, libloading::Error> {
                unsafe { Ok(Self { $($campo: *b.get(concat!($simbolo, "\0").as_bytes())?),+ }) }
            }
        }
    };
}

funciones! {
    iniciar = "FPDF_InitLibrary": fn();
    abrir = "FPDF_LoadMemDocument64": fn(*const c_void, usize, *const c_char) -> Puntero;
    cerrar = "FPDF_CloseDocument": fn(Puntero);
    ultimo_error = "FPDF_GetLastError": fn() -> c_ulong;
    paginas = "FPDF_GetPageCount": fn(Puntero) -> c_int;
    medidas = "FPDF_GetPageSizeByIndexF": fn(Puntero, c_int, *mut [f32; 2]) -> c_int;
    abrir_pagina = "FPDF_LoadPage": fn(Puntero, c_int) -> Puntero;
    cerrar_pagina = "FPDF_ClosePage": fn(Puntero);
    crear_mapa = "FPDFBitmap_CreateEx": fn(c_int, c_int, c_int, *mut c_void, c_int) -> Puntero;
    pintar_fondo = "FPDFBitmap_FillRect": fn(Puntero, c_int, c_int, c_int, c_int, c_ulong) -> c_int;
    destruir_mapa = "FPDFBitmap_Destroy": fn(Puntero);
    dibujar = "FPDF_RenderPageBitmap": fn(Puntero, Puntero, c_int, c_int, c_int, c_int, c_int, c_int);
    dibujar_campos = "FPDF_FFLDraw": fn(Puntero, Puntero, Puntero, c_int, c_int, c_int, c_int, c_int, c_int);
    tipo_de_formulario = "FPDF_GetFormType": fn(Puntero) -> c_int;
    abrir_formulario = "FPDFDOC_InitFormFillEnvironment": fn(Puntero, *mut c_void) -> Puntero;
    cerrar_formulario = "FPDFDOC_ExitFormFillEnvironment": fn(Puntero);
    etiquetado = "FPDFCatalog_IsTagged": fn(Puntero) -> c_int;
}

#[derive(Clone)]
pub struct Pdfium {
    f: Rc<Funciones>,
    _un_solo_hilo: PhantomData<*const ()>,
}

/// Píxeles seguidos, sin relleno entre filas: 3 bytes por punto si es opaca y 4 si es transparente.
#[derive(Clone, Debug, PartialEq)]
pub struct Mapa {
    pub ancho: u32,
    pub alto: u32,
    pub datos: Vec<u8>,
}

impl Pdfium {
    /// `ruta` tiene que ser completa: así Windows no busca la DLL en otras carpetas.
    pub fn cargar(ruta: &Path) -> Result<Self, String> {
        let error = |e: libloading::Error| format!("No se pudo cargar el visor de PDF: {e}");
        if !ruta.is_absolute() {
            return Err("La ruta del visor de PDF no está completa.".into());
        }
        #[cfg(windows)]
        let biblioteca: Library = {
            use libloading::os::windows::{LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, Library};
            // La ruta completa elige PDFium. Los flags acotan dónde se buscan sus dependencias.
            let busqueda = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
            unsafe { Library::load_with_flags(ruta, busqueda) }.map_err(error)?.into()
        };
        #[cfg(not(windows))]
        let biblioteca = unsafe { Library::new(ruta) }.map_err(error)?;
        // Queda cargada hasta que el programa termina.
        let biblioteca = Box::leak(Box::new(biblioteca));
        let f = unsafe { Funciones::cargar(biblioteca) }.map_err(error)?;
        unsafe { (f.iniciar)() };
        Ok(Self { f: Rc::new(f), _un_solo_hilo: PhantomData })
    }

    pub fn abrir(&self, contenido: Vec<u8>, clave: Option<&str>) -> Result<Documento, String> {
        let f = self.f.clone();
        let clave = clave.map(CString::new).transpose().map_err(|_| PIDE_CLAVE)?;
        let puntero = clave.as_ref().map_or(std::ptr::null(), |c| c.as_ptr());
        let doc = unsafe { (f.abrir)(contenido.as_ptr().cast(), contenido.len(), puntero) };
        if doc.is_null() {
            return Err(match unsafe { (f.ultimo_error)() } {
                4 => PIDE_CLAVE,
                5 => "El PDF usa una protección que eSign no admite.",
                _ => "No se pudo leer el PDF. Puede estar dañado.",
            }
            .into());
        }
        let mut documento = Documento { f, doc, formulario: null_mut(), config: Box::new([0; 64]), _contenido: contenido };
        // Los campos se dibujan aparte, y hay que prepararlos antes de abrir cualquier página.
        if unsafe { (documento.f.tipo_de_formulario)(doc) } == FORMULARIO_ACROBAT {
            // FPDF_FORMFILLINFO, versión 2 y sin funciones propias. Mide menos de 64 punteros.
            unsafe { documento.config.as_mut_ptr().cast::<c_int>().write(2) };
            documento.formulario = unsafe { (documento.f.abrir_formulario)(doc, documento.config.as_mut_ptr().cast()) };
        }
        if documento.paginas() == 0 {
            return Err("El documento no tiene páginas.".into());
        }
        Ok(documento)
    }
}

pub struct Documento {
    f: Rc<Funciones>,
    doc: Puntero,
    formulario: Puntero,
    // PDFium sigue leyendo los dos mientras el documento está abierto.
    config: Box<[usize; 64]>,
    _contenido: Vec<u8>,
}

impl Drop for Documento {
    fn drop(&mut self) {
        unsafe {
            if !self.formulario.is_null() {
                (self.f.cerrar_formulario)(self.formulario);
            }
            (self.f.cerrar)(self.doc);
        }
    }
}

impl Documento {
    pub fn paginas(&self) -> usize {
        unsafe { (self.f.paginas)(self.doc) }.try_into().unwrap_or(0)
    }

    /// Ancho y alto en puntos, con la rotación aplicada.
    pub fn medidas(&self, indice: usize) -> Result<(f64, f64), String> {
        let mut m = [0f32; 2];
        let bien = unsafe { (self.f.medidas)(self.doc, indice as c_int, &mut m) } != 0;
        if !bien || !(m[0] > 0.0 && m[1] > 0.0) {
            return Err(format!("No se pudo leer la página {}.", indice + 1));
        }
        Ok((m[0].into(), m[1].into()))
    }

    pub fn etiquetado(&self) -> bool {
        unsafe { (self.f.etiquetado)(self.doc) != 0 }
    }

    /// La página sobre papel blanco.
    pub fn pagina(&self, indice: usize, escala: f64) -> Result<Mapa, String> {
        self.dibujar(indice, escala, BGR, 0xFFFF_FFFF)
    }

    /// La página sin papel: para los avisos, que se ponen encima de otra.
    pub fn transparente(&self, indice: usize, escala: f64) -> Result<Mapa, String> {
        self.dibujar(indice, escala, BGRA, 0x00FF_FFFF)
    }

    fn dibujar(&self, indice: usize, escala: f64, formato: c_int, fondo: c_ulong) -> Result<Mapa, String> {
        let (ancho, alto) = self.medidas(indice)?;
        let escala = escala.min(LADO_MAXIMO / ancho.max(alto));
        let lado = |puntos: f64| ((puntos * escala).ceil() as c_int).max(1);
        let (w, h) = (lado(ancho), lado(alto));
        let paso = w * if formato == BGR { 3 } else { 4 };
        let mut datos = vec![0u8; paso as usize * h as usize];
        let f = &self.f;
        unsafe {
            let pagina = (f.abrir_pagina)(self.doc, indice as c_int);
            if pagina.is_null() {
                return Err(format!("No se pudo leer la página {}.", indice + 1));
            }
            let mapa = (f.crear_mapa)(w, h, formato, datos.as_mut_ptr().cast(), paso);
            if !mapa.is_null() {
                (f.pintar_fondo)(mapa, 0, 0, w, h, fondo);
                let opciones = CON_ANOTACIONES | ORDEN_RGB;
                (f.dibujar)(mapa, pagina, 0, 0, w, h, 0, opciones);
                if !self.formulario.is_null() {
                    (f.dibujar_campos)(self.formulario, mapa, pagina, 0, 0, w, h, 0, opciones);
                }
                (f.destruir_mapa)(mapa);
            }
            (f.cerrar_pagina)(pagina);
            if mapa.is_null() {
                return Err("No alcanzó la memoria para mostrar la página.".into());
            }
        }
        Ok(Mapa { ancho: w as u32, alto: h as u32, datos })
    }
}
