//! Firma PAdES B-LTA: firma con sello, datos de validación en /DSS y sello del documento.

use crate::aviso::{Datos, Diseno, Estilo, Momento, dibujar};
use crate::cms_pades::{armar, atributos_firmados, pedir_sello};
use crate::gaudi::{enlazar, poner_avisos};
use crate::pagina::{Pagina, Sitio, admite_firmas};
use crate::pdf::{Edicion, Pdf, flujo, hexadecimal, texto};
use crate::persona::{Persona, cadena};
use crate::pki::{Cert, Evidencia, Validador, verificar};
use crate::red::Red;
use crate::tarjeta::Tarjeta;
use crate::{R, ahora, falla};
use const_oid::db::rfc5912::SHA_256_WITH_RSA_ENCRYPTION;
use cryptoki::types::AuthPin;
use der::Encode;
use lopdf::{Dictionary, Object};
use sha2::{Digest, Sha256};
use std::time::Instant;

/// Bytes reservados para la firma y para el sello del documento.
const ESPACIO_FIRMA: usize = 24 * 1024;
const ESPACIO_SELLO: usize = 12 * 1024;
pub const PRODUCTOR: &str = "eSign";

pub struct Opciones<'a> {
    pub red: &'a Red,
    pub raices: &'a [Cert],
    pub tsa: &'a str,
    /// La del PDF, si está cifrado. La copia firmada queda con la misma.
    pub clave: Option<&'a str>,
    /// Queda guardada en la firma.
    pub razon: Option<&'a str>,
    /// Sin aviso, la firma no se ve en la página.
    pub aviso: Option<AvisoEnPagina<'a>>,
    /// Se llama al empezar a pedir los sellos y al juntar los datos de validación.
    pub avance: Option<&'a dyn Fn(Avance)>,
}

#[derive(Clone, Copy)]
pub struct AvisoEnPagina<'a> {
    pub estilo: &'a Estilo,
    /// El primero es el recuadro de la firma, que según la norma es uno solo. En los demás se dibuja el mismo aviso antes de
    /// firmar, así que también quedan firmados.
    pub sitios: &'a [Sitio],
    pub mostrar_razon: bool,
}

/// El PIN se borra de la memoria al terminar.
pub fn pin(texto: &str) -> AuthPin {
    AuthPin::new(texto.into())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Avance {
    Sello,
    Validacion,
}

/// Deja anotado cuánto tardó cada etapa.
pub struct Etapas(Instant, pub Vec<(&'static str, f64)>);

impl Default for Etapas {
    fn default() -> Self {
        Self(Instant::now(), Vec::new())
    }
}

impl Etapas {
    fn marcar(&mut self, nombre: &'static str) {
        self.1.push((nombre, self.0.elapsed().as_secs_f64() * 1000.0));
        self.0 = Instant::now();
    }
}

pub fn firmar(original: Vec<u8>, tarjeta: &Tarjeta, pin: AuthPin, o: &Opciones, etapas: &mut Etapas) -> R<Vec<u8>> {
    let huella = Sha256::digest(&original).into();
    let mut pdf = Pdf::abrir_con(original, o.clave)?;
    admite_firmas(&pdf)?;
    let firmado = tiene_firmas(&pdf);
    if firmado && o.aviso.is_some_and(|a| a.sitios.len() > 1) {
        return falla("El PDF ya tiene una firma. Repetir el aviso haría que esa firma salga alterada.");
    }
    // Reescribir invalidaría las firmas y los permisos que ya tenga el PDF.
    if !firmado && !pdf.doc.catalog()?.has(b"Perms") && pdf.tiene_huecos() {
        pdf = Pdf::abrir_con(pdf.reescribir()?, o.clave)?;
    }
    etapas.marcar("leer el PDF");

    // La cadena y la revocación se comprueban antes de usar la tarjeta.
    let mut v = Validador::en_linea(o.red, o.raices);
    let autoridades = v.validar(&tarjeta.certificado)?;
    etapas.marcar("validar el certificado");

    let mut preparado = preparar_firma(&pdf, &tarjeta.certificado, huella, firmado, o)?;
    let atributos = atributos_firmados(&preparado.resumen(), &tarjeta.certificado)?;
    let a_firmar = atributos.to_der()?;
    etapas.marcar("dibujar el aviso");
    let firma = tarjeta.firmar(pin, &a_firmar)?;
    verificar(&tarjeta.certificado.clave()?, SHA_256_WITH_RSA_ENCRYPTION, None, &a_firmar, &firma)?;
    etapas.marcar("firmar en la tarjeta");
    let avisar = |a| o.avance.iter().for_each(|f| f(a));
    avisar(Avance::Sello);

    let sello = pedir_sello(o.red, o.tsa, &firma)?;
    // La raíz no viaja en la firma: quien valida tiene que tenerla.
    let sin_raiz = &autoridades[..autoridades.len() - 1];
    preparado.completar(&armar(atributos, &firma, &sello, sin_raiz)?)?;
    etapas.marcar("sello de la firma");
    avisar(Avance::Validacion);

    v.conocidos.extend(sello.otros);
    v.validar(&sello.autoridad)?;
    let pdf = Pdf::abrir_con(preparado.bytes, o.clave)?;
    let pdf = Pdf::abrir_con(agregar_evidencia(&pdf, &v.evidencia)?, o.clave)?;
    etapas.marcar("datos de validación");

    let detalle = detalle("DocTimeStamp", "ETSI.RFC3161");
    let mut preparado = preparar(Edicion::nueva(&pdf), "Sello", detalle, ESPACIO_SELLO, 0, |_, _| Ok(()))?;
    let final_ = pedir_sello(o.red, o.tsa, &preparado.contenido())?;
    if final_.autoridad.der != sello.autoridad.der {
        // Otra autoridad necesitaría sus propios datos de validación en el documento.
        return falla("El servicio de sellos cambió de certificado a mitad de la firma. Probá de nuevo.");
    }
    preparado.completar(&final_.der)?;
    etapas.marcar("sello del documento");
    Ok(preparado.bytes)
}

/// Cualquier diccionario de firma cuenta, aunque su campo esté mal armado o su formato no se reconozca.
pub fn tiene_firmas(pdf: &Pdf) -> bool {
    pdf.doc.objects.values().filter_map(|o| o.as_dict().ok()).any(|d| {
        d.has(b"ByteRange") || (d.has(b"V") && d.get(b"FT").and_then(Object::as_name).is_ok_and(|n| n == b"Sig"))
    })
}

/// Lo mismo a simple vista, sin leer el PDF entero: la ubicación de una firma nunca va comprimida.
pub fn parece_firmado(contenido: &[u8]) -> bool {
    contenido.split(|b| *b == b'/').skip(1).any(|r| r.starts_with(b"ByteRange"))
}

/// Un PDF con la firma en blanco. `hueco` es el rango de `<000…0>`.
struct Preparado {
    bytes: Vec<u8>,
    hueco: std::ops::Range<usize>,
}

impl Preparado {
    fn contenido(&self) -> Vec<u8> {
        [&self.bytes[..self.hueco.start], &self.bytes[self.hueco.end..]].concat()
    }

    fn resumen(&self) -> Vec<u8> {
        let mut h = Sha256::new();
        h.update(&self.bytes[..self.hueco.start]);
        h.update(&self.bytes[self.hueco.end..]);
        h.finalize().to_vec()
    }

    fn completar(&mut self, der: &[u8]) -> R<()> {
        let hex = hexadecimal(der);
        let inicio = self.hueco.start + 1;
        if inicio + hex.len() >= self.hueco.end {
            return falla(format!("La firma ocupa {} bytes y no entra en el espacio reservado.", der.len()));
        }
        self.bytes[inicio..inicio + hex.len()].copy_from_slice(hex.as_bytes());
        Ok(())
    }
}

fn preparar_firma(pdf: &Pdf, cert: &Cert, huella: [u8; 32], firmado: bool, o: &Opciones) -> R<Preparado> {
    let instante = ahora();
    let mut edicion = Edicion::nueva(pdf);
    if !firmado {
        definir_productor(&mut edicion, instante)?;
    }
    // Declara que el PDF usa las firmas de ETSI, que son posteriores a PDF 1.7.
    edicion.cambiar(pdf.raiz()?, "Extensions", Dictionary::new().into(), |e| {
        let esic =
            Dictionary::from_iter([("BaseVersion", Object::Name(b"1.7".to_vec())), ("ExtensionLevel", 1.into())]);
        e.as_dict_mut()?.set("ESIC", esic);
        Ok(())
    })?;
    let mut detalle = detalle("Sig", "ETSI.CAdES.detached");
    detalle.set("M", Object::string_literal(format!("D:{}Z", fecha(instante))));
    if let Some(razon) = o.razon {
        detalle.set("Reason", texto(razon));
    }
    let indice = o.aviso.and_then(|a| a.sitios.first()).map_or(0, |s| s.pagina);
    preparar(edicion, "Firma", detalle, ESPACIO_FIRMA, indice, |edicion, campo| {
        let Some((aviso, (sitio, copias))) = o.aviso.and_then(|a| Some((a, a.sitios.split_first()?))) else {
            return Ok(());
        };
        let persona = Persona::del_certificado(cert)?;
        let datos = Datos {
            nombre: persona.nombre,
            identificacion: persona.identificacion,
            tipo: persona.tipo,
            huella,
            momento: Momento::Firma(instante),
            razon: if aviso.mostrar_razon { o.razon.unwrap_or_default().to_string() } else { String::new() },
            cadena: cadena(cert),
            muestra: false,
        };
        let pagina = Pagina::leer(pdf, sitio.pagina)?;
        let diseno = Diseno { estilo: aviso.estilo.clone(), formato: sitio.formato };
        let dibujo = edicion.agregar_varios(|n| dibujar(&diseno, &datos, pagina.rotacion).objetos(n))?;
        campo.set("AP", Dictionary::from_iter([("N", dibujo)]));
        campo.set("Rect", pagina.rect(sitio.recuadro).map(Object::Real).to_vec());
        poner_avisos(edicion, copias, aviso.estilo, &datos)?;
        enlazar(edicion, copias)
    })
}

/// Cómo empieza un diccionario de firma.
fn detalle(tipo: &str, formato: &str) -> Dictionary {
    let nombre = |n: &str| Object::Name(n.as_bytes().to_vec());
    Dictionary::from_iter([("Type", nombre(tipo)), ("Filter", nombre("Adobe.PPKLite")), ("SubFilter", nombre(formato))])
}

/// Agrega un campo de firma en blanco. `vestir` le pone el aviso; sin él, es invisible.
fn preparar(
    mut edicion: Edicion,
    prefijo: &str,
    mut detalle: Dictionary,
    espacio: usize,
    pagina: usize,
    vestir: impl FnOnce(&mut Edicion, &mut Dictionary) -> R<()>,
) -> R<Preparado> {
    let pdf = edicion.pdf;
    let pagina = Pagina::leer(pdf, pagina)?.id;
    let mut azar = [0; 8];
    getrandom::fill(&mut azar).map_err(|e| e.to_string())?;
    let numero = edicion.reservar();

    let mut campo = Dictionary::from_iter([
        ("Type", Object::Name(b"Annot".to_vec())),
        ("Subtype", Object::Name(b"Widget".to_vec())),
        ("FT", Object::Name(b"Sig".to_vec())),
        ("T", Object::string_literal(format!("{prefijo}_{}", hexadecimal(&azar)))),
        ("V", Object::Reference((numero, 0))),
        ("P", Object::Reference(pagina)),
        ("F", 132.into()), // Se imprime y no se puede mover.
        ("Rect", [0, 0, 0, 0].map(Object::from).to_vec().into()),
    ]);
    vestir(&mut edicion, &mut campo)?;
    let campo = edicion.agregar(campo);

    // El catálogo lleva el formulario; la página, la lista de anotaciones.
    let raiz = pdf.raiz()?;
    let actual = pdf.doc.catalog()?.get(b"AcroForm").and_then(|f| Ok(pdf.doc.dereference(f)?.1.as_dict()?.clone()));
    // La lista de campos puede ser un objeto aparte: entonces cambia ese y no el formulario.
    let aparte = actual.and_then(|f| f.get(b"Fields")?.as_reference()).ok().filter(|id| pdf.doc.has_object(*id));
    if let Some(id) = aparte {
        edicion.objeto(id)?.as_array_mut()?.push(campo.clone());
    }
    let copia = campo.clone();
    edicion.cambiar(raiz, "AcroForm", Dictionary::new().into(), |formulario| {
        let formulario = formulario.as_dict_mut()?;
        if aparte.is_none() {
            let mut campos = formulario.get(b"Fields").and_then(Object::as_array).cloned().unwrap_or_default();
            campos.push(copia);
            formulario.set("Fields", campos);
        }
        formulario.set("SigFlags", 3);
        Ok(())
    })?;
    edicion.cambiar(pagina, "Annots", Object::Array(Vec::new()), |lista| {
        lista.as_array_mut()?.push(campo);
        Ok(())
    })?;

    const RANGO: &str = "/ByteRange [0 ";
    // Tres números de diez cifras: guardan el lugar de los verdaderos.
    let lugar = Object::from(9_999_999_999_i64);
    detalle.set("ByteRange", vec![0.into(), lugar.clone(), lugar.clone(), lugar]);
    detalle.set("Contents", Object::string_literal(vec![0; espacio]));
    edicion.poner(numero, detalle);

    let mut bytes = edicion.terminar()?;
    // Se busca solo en lo recién agregado: el original puede contener el mismo texto.
    let buscar = |que: &str, desde: usize| {
        bytes[desde..]
            .windows(que.len())
            .position(|v| v == que.as_bytes())
            .map(|p| p + desde)
            .ok_or("No se encontró la firma.")
    };
    let inicio = buscar(&format!("\n{numero} 0 obj\n"), pdf.bytes.len().saturating_sub(1))?;
    let rango = buscar(RANGO, inicio)? + RANGO.len();
    let hueco = buscar("/Contents <", rango)? + "/Contents ".len();
    let hueco = hueco..hueco + espacio * 2 + 2;
    let valores = format!("{:<32}", format!("{} {} {}", hueco.start, hueco.end, bytes.len() - hueco.end));
    bytes[rango..rango + valores.len()].copy_from_slice(valores.as_bytes());
    Ok(Preparado { bytes, hueco })
}

/// Anota a eSign como productor. Si el PDF trae metadatos XMP no se toca nada, para que las dos listas sigan iguales:
/// PDF/A lo exige.
pub fn definir_productor(edicion: &mut Edicion, instante: u64) -> R<()> {
    let pdf = edicion.pdf;
    if pdf.doc.catalog()?.has(b"Metadata") {
        return Ok(());
    }
    let id = pdf.doc.trailer.get(b"Info").and_then(Object::as_reference).ok();
    let id = match id.filter(|id| pdf.doc.get_dictionary(*id).is_ok()) {
        Some(id) => id,
        None => edicion.crear_info(),
    };
    let info = edicion.dicc(id)?;
    info.set("Producer", Object::string_literal(PRODUCTOR));
    info.set("ModDate", Object::string_literal(format!("D:{}Z", fecha(instante))));
    Ok(())
}

/// Suma los datos de validación a los que ya tenga el PDF.
fn agregar_evidencia(pdf: &Pdf, evidencia: &Evidencia) -> R<Vec<u8>> {
    let mut edicion = Edicion::nueva(pdf);
    let raiz = pdf.raiz()?;
    let mut dss = match pdf.doc.catalog()?.get(b"DSS") {
        Ok(d) => pdf.resolver(d)?.as_dict()?.clone(),
        Err(_) => Dictionary::from_iter([("Type", Object::Name(b"DSS".to_vec()))]),
    };
    for (clave, datos) in [("Certs", &evidencia.certificados), ("OCSPs", &evidencia.ocsp), ("CRLs", &evidencia.crl)] {
        let mut lista = match dss.get(clave.as_bytes()) {
            Ok(l) => pdf.resolver(l)?.as_array()?.clone(),
            Err(_) => Vec::new(),
        };
        lista.extend(datos.iter().map(|d| edicion.agregar(flujo(Dictionary::new(), d.clone()))));
        if !lista.is_empty() {
            dss.set(clave, lista);
        }
    }
    let dss = edicion.agregar(dss);
    edicion.dicc(raiz)?.set("DSS", dss);
    edicion.terminar()
}

/// Segundos desde 1970 como `AAAAMMDDhhmmss`.
fn fecha(segundos: u64) -> String {
    let d =
        der::DateTime::from_unix_duration(std::time::Duration::from_secs(segundos)).unwrap_or(der::DateTime::INFINITY);
    let (a, m, dia, h, min, s) = (d.year(), d.month(), d.day(), d.hour(), d.minutes(), d.seconds());
    format!("{a:04}{m:02}{dia:02}{h:02}{min:02}{s:02}")
}
