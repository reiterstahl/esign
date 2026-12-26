//! Firma PAdES B-LTA: firma con sello, datos de validación en /DSS y sello del documento.

use crate::cms_pades::{armar, atributos_firmados, pedir_sello};
use crate::pdf::{Cambio, Pdf, flujo, hexadecimal, serializar};
use crate::pki::{Cert, Evidencia, Validador, verificar};
use crate::red::Red;
use crate::tarjeta::Tarjeta;
use crate::{R, ahora, falla};
use const_oid::db::rfc5912::SHA_256_WITH_RSA_ENCRYPTION;
use cryptoki::types::AuthPin;
use der::Encode;
use lopdf::{Dictionary, Object, ObjectId};
use sha2::{Digest, Sha256};
use std::time::Instant;

/// Bytes reservados para la firma y para el sello del documento.
const ESPACIO_FIRMA: usize = 24 * 1024;
const ESPACIO_SELLO: usize = 12 * 1024;

pub struct Opciones<'a> {
    pub red: &'a Red,
    pub raices: &'a [Cert],
    pub tsa: &'a str,
}

/// Deja anotado cuánto tardó cada etapa.
pub struct Etapas(Instant, pub Vec<(&'static str, f64)>);

impl Etapas {
    pub fn nuevas() -> Self {
        Self(Instant::now(), Vec::new())
    }

    fn marcar(&mut self, nombre: &'static str) {
        self.1.push((nombre, self.0.elapsed().as_secs_f64() * 1000.0));
        self.0 = Instant::now();
    }
}

pub fn firmar(original: Vec<u8>, tarjeta: &Tarjeta, pin: AuthPin, o: &Opciones, etapas: &mut Etapas) -> R<Vec<u8>> {
    let pdf = Pdf::abrir(original)?;
    if pdf.tiene_huecos() {
        return falla("El PDF tiene huecos en su tabla de objetos y el prototipo todavía no lo reescribe.");
    }
    if tiene_firmas(&pdf)? {
        return falla("El PDF ya tiene una firma y el prototipo todavía no agrega otra.");
    }
    etapas.marcar("leer el PDF");

    // La cadena y la revocación se comprueban antes de usar la tarjeta.
    let mut v = Validador { red: o.red, raices: o.raices, conocidos: Vec::new(), evidencia: Evidencia::default() };
    let cadena = v.validar(&tarjeta.certificado)?;
    etapas.marcar("validar el certificado");

    let quien = tarjeta.certificado.comun();
    let mut preparado = preparar(&pdf, "Firma", ESPACIO_FIRMA, Some(&quien))?;
    let atributos = atributos_firmados(&preparado.resumen(), &tarjeta.certificado)?;
    let a_firmar = atributos.to_der()?;
    let firma = tarjeta.firmar(pin, &a_firmar)?;
    verificar(&tarjeta.certificado.clave()?, SHA_256_WITH_RSA_ENCRYPTION, None, &a_firmar, &firma)?;
    etapas.marcar("firmar en la tarjeta");

    let sello = pedir_sello(o.red, o.tsa, &firma)?;
    // La raíz no viaja en la firma: quien valida tiene que tenerla.
    let sin_raiz = &cadena[..cadena.len() - 1];
    preparado.completar(&armar(atributos, &firma, &sello, sin_raiz)?)?;
    etapas.marcar("sello de la firma");

    v.conocidos.extend(sello.otros);
    v.validar(&sello.autoridad)?;
    let pdf = Pdf::abrir(preparado.bytes)?;
    let pdf = Pdf::abrir(agregar_evidencia(&pdf, &v.evidencia)?)?;
    etapas.marcar("datos de validación");

    let mut preparado = preparar(&pdf, "Sello", ESPACIO_SELLO, None)?;
    let final_ = pedir_sello(o.red, o.tsa, &preparado.contenido())?;
    if final_.autoridad.der != sello.autoridad.der {
        // Otra autoridad necesitaría sus propios datos de validación en el documento.
        return falla("El servicio de sellos cambió de certificado a mitad de la firma. Probá de nuevo.");
    }
    preparado.completar(&final_.der)?;
    etapas.marcar("sello del documento");
    Ok(preparado.bytes)
}

fn tiene_firmas(pdf: &Pdf) -> R<bool> {
    // Cualquier diccionario de firma cuenta, aunque su campo esté mal armado.
    Ok(pdf.doc.objects.values().any(|o| {
        let d = match o {
            Object::Dictionary(d) => d,
            _ => return false,
        };
        d.has(b"ByteRange") || (d.has(b"V") && d.get(b"FT").and_then(Object::as_name).is_ok_and(|n| n == b"Sig"))
    }) || pdf.doc.catalog()?.has(b"Perms"))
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

/// Agrega un campo de firma. Con `quien`, visible y para una persona; sin él, el sello invisible del documento.
fn preparar(pdf: &Pdf, prefijo: &str, espacio: usize, quien: Option<&str>) -> R<Preparado> {
    let raiz = pdf.doc.trailer.get(b"Root")?.as_reference()?;
    let pagina = pdf.doc.page_iter().next().ok_or("El PDF no tiene páginas.")?;
    let numero_firma = pdf.siguiente();
    let numero_campo = numero_firma + 1;
    let mut cambios = Vec::new();
    let mut azar = [0; 8];
    getrandom::fill(&mut azar).map_err(|e| e.to_string())?;

    let mut campo = Dictionary::new();
    campo.set("Type", Object::Name(b"Annot".to_vec()));
    campo.set("Subtype", Object::Name(b"Widget".to_vec()));
    campo.set("FT", Object::Name(b"Sig".to_vec()));
    campo.set("T", Object::string_literal(format!("{prefijo}_{}", hexadecimal(&azar))));
    campo.set("V", Object::Reference((numero_firma, 0)));
    campo.set("P", Object::Reference(pagina));
    campo.set("F", 132); // Se imprime y no se puede mover.
    let mut rect = [0.0; 4];
    if let Some(quien) = quien {
        let [x, y] = esquina(pdf, pagina)?;
        rect = [x + 36.0, y + 36.0, x + 276.0, y + 90.0];
        campo.set("AP", Dictionary::from_iter([("N", Object::Reference((numero_campo + 1, 0)))]));
        cambios.push(nuevo(numero_campo + 1, apariencia(quien)));
    }
    campo.set("Rect", rect.map(Object::Real).to_vec());
    cambios.push(nuevo(numero_campo, serializar(&Object::Dictionary(campo))));

    // El catálogo lleva el formulario; la página, la lista de anotaciones.
    let campo = Object::Reference((numero_campo, 0));
    let mut catalogo = pdf.doc.get_dictionary(raiz)?.clone();
    let mut formulario = match catalogo.get(b"AcroForm") {
        Ok(f) => pdf.resolver(f)?.as_dict()?.clone(),
        Err(_) => Dictionary::new(),
    };
    formulario.set("Fields", con_uno_mas(pdf, &formulario, b"Fields", campo.clone())?);
    formulario.set("SigFlags", 3);
    match pdf.doc.get_dictionary(raiz)?.get(b"AcroForm").and_then(Object::as_reference) {
        Ok(id) => cambios.push(version(id, &Object::Dictionary(formulario))),
        Err(_) => {
            catalogo.set("AcroForm", formulario);
            cambios.push(version(raiz, &Object::Dictionary(catalogo)));
        }
    }
    let mut hoja = pdf.doc.get_dictionary(pagina)?.clone();
    let anotaciones = con_uno_mas(pdf, &hoja, b"Annots", campo)?;
    match hoja.get(b"Annots").and_then(Object::as_reference) {
        Ok(id) => cambios.push(version(id, &Object::Array(anotaciones))),
        Err(_) => {
            hoja.set("Annots", anotaciones);
            cambios.push(version(pagina, &Object::Dictionary(hoja)));
        }
    }

    let detalle = if quien.is_some() {
        format!("/Type /Sig /Filter /Adobe.PPKLite /SubFilter /ETSI.CAdES.detached /M (D:{}Z)", fecha(ahora(), false))
    } else {
        "/Type /DocTimeStamp /Filter /Adobe.PPKLite /SubFilter /ETSI.RFC3161".into()
    };
    const RANGO: &str = "/ByteRange [0 ";
    let ancho = 3 * 11;
    let cuerpo = format!("<<{detalle} {RANGO}{:ancho$}] /Contents <{}>>>", "", "0".repeat(espacio * 2));
    cambios.push(nuevo(numero_firma, cuerpo.into_bytes()));

    let mut bytes = pdf.agregar(cambios)?;
    // Se busca solo en lo recién agregado: el original puede contener el mismo texto.
    let buscar = |que: &str, desde: usize| {
        bytes[desde..]
            .windows(que.len())
            .position(|v| v == que.as_bytes())
            .map(|p| p + desde)
            .ok_or("No se encontró la firma.")
    };
    let inicio = buscar(&format!("\n{numero_firma} 0 obj\n"), pdf.bytes.len().saturating_sub(1))?;
    let rango = buscar(RANGO, inicio)? + RANGO.len();
    let hueco = buscar("/Contents <", rango)? + "/Contents ".len();
    let hueco = hueco..hueco + espacio * 2 + 2;
    let valores = format!("{} {} {}", hueco.start, hueco.end, bytes.len() - hueco.end);
    if valores.len() > ancho {
        return falla("El PDF es demasiado grande para el prototipo.");
    }
    bytes[rango..rango + valores.len()].copy_from_slice(valores.as_bytes());
    Ok(Preparado { bytes, hueco })
}

fn nuevo(numero: u32, cuerpo: Vec<u8>) -> Cambio {
    Cambio { numero, generacion: 0, cuerpo }
}

fn version((numero, generacion): ObjectId, objeto: &Object) -> Cambio {
    Cambio { numero, generacion, cuerpo: serializar(objeto) }
}

fn con_uno_mas(pdf: &Pdf, dicc: &Dictionary, clave: &[u8], ultimo: Object) -> R<Vec<Object>> {
    let mut lista = match dicc.get(clave) {
        Ok(l) => pdf.resolver(l)?.as_array()?.clone(),
        Err(_) => Vec::new(),
    };
    lista.push(ultimo);
    Ok(lista)
}

/// La esquina inferior izquierda de la página. /MediaBox puede venir heredada de una carpeta de páginas.
fn esquina(pdf: &Pdf, pagina: ObjectId) -> R<[f64; 2]> {
    let mut nodo = pdf.doc.get_dictionary(pagina)?;
    for _ in 0..50 {
        if let Ok(caja) = nodo.get(b"CropBox").or_else(|_| nodo.get(b"MediaBox")) {
            let caja = pdf.resolver(caja)?.as_array()?;
            let n = |i: usize| -> R<f64> {
                match pdf.resolver(caja.get(i).ok_or("Página sin tamaño")?)? {
                    Object::Integer(n) => Ok(*n as f64),
                    Object::Real(n) => Ok(*n),
                    _ => falla("Página sin tamaño"),
                }
            };
            return Ok([n(0)?.min(n(2)?), n(1)?.min(n(3)?)]);
        }
        nodo = pdf.doc.get_dictionary(nodo.get(b"Parent")?.as_reference()?)?;
    }
    falla("Página sin tamaño")
}

/// Un aviso mínimo. Los avisos vectoriales de eSign quedan para la fase 1.
fn apariencia(quien: &str) -> Vec<u8> {
    let texto = |t: &str| -> Vec<u8> {
        // WinAnsi coincide con Latin-1 en las letras del español.
        t.chars()
            .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
            .flat_map(|b| match b {
                b'(' | b')' | b'\\' => vec![b'\\', b],
                _ => vec![b],
            })
            .collect()
    };
    let mut c = b"0.95 0.97 0.95 rg 0 0 240 54 re f 0.12 0.32 0.22 RG 0.5 0.5 239 53 re S 0.1 0.15 0.12 rg BT /F 9 Tf 8 36 Td (".to_vec();
    c.extend(texto(&quien.chars().take(44).collect::<String>()));
    c.extend_from_slice(b") Tj /F 7 Tf 0 -13 Td (Firmado digitalmente: ");
    c.extend(texto(&fecha(ahora() - 6 * 3600, true)));
    c.extend_from_slice(b", hora de Costa Rica) Tj 0 -11 Td (Prototipo de eSign en Rust, fase 0) Tj ET");
    let nombre = |n: &str| Object::Name(n.as_bytes().to_vec());
    let fuente = Dictionary::from_iter([
        ("Type", nombre("Font")),
        ("Subtype", nombre("Type1")),
        ("BaseFont", nombre("Helvetica")),
        ("Encoding", nombre("WinAnsiEncoding")),
    ]);
    let recursos = Dictionary::from_iter([(
        "Font",
        Object::Dictionary(Dictionary::from_iter([("F", Object::Dictionary(fuente))])),
    )]);
    let mut d = Dictionary::new();
    d.set("Type", nombre("XObject"));
    d.set("Subtype", nombre("Form"));
    d.set("BBox", [0, 0, 240, 54].map(Object::from).to_vec());
    d.set("Resources", recursos);
    flujo(d, &c)
}

fn agregar_evidencia(pdf: &Pdf, evidencia: &Evidencia) -> R<Vec<u8>> {
    let raiz = pdf.doc.trailer.get(b"Root")?.as_reference()?;
    let mut numero = pdf.siguiente();
    let mut dss = Dictionary::from_iter([("Type", Object::Name(b"DSS".to_vec()))]);
    let mut cambios = Vec::new();
    for (clave, datos) in [("Certs", &evidencia.certificados), ("OCSPs", &evidencia.ocsp), ("CRLs", &evidencia.crl)] {
        let mut lista = Vec::new();
        for d in datos {
            cambios.push(nuevo(numero, flujo(Dictionary::new(), d)));
            lista.push(Object::Reference((numero, 0)));
            numero += 1;
        }
        if !lista.is_empty() {
            dss.set(clave, lista);
        }
    }
    cambios.push(nuevo(numero, serializar(&Object::Dictionary(dss))));
    let mut catalogo = pdf.doc.get_dictionary(raiz)?.clone();
    catalogo.set("DSS", Object::Reference((numero, 0)));
    cambios.push(version(raiz, &Object::Dictionary(catalogo)));
    pdf.agregar(cambios)
}

/// Segundos desde 1970 como `AAAAMMDDhhmmss`, o `DD/MM/AAAA hh:mm` si es para leer.
pub fn fecha(segundos: u64, legible: bool) -> String {
    let d = der::DateTime::from_unix_duration(std::time::Duration::from_secs(segundos)).expect("fecha fuera de rango");
    let (a, m, dia, h, min, s) = (d.year(), d.month(), d.day(), d.hour(), d.minutes(), d.seconds());
    if legible {
        format!("{dia:02}/{m:02}/{a} {h:02}:{min:02}")
    } else {
        format!("{a:04}{m:02}{dia:02}{h:02}{min:02}{s:02}")
    }
}
