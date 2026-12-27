//! Firma de documentos de Word, Excel y PowerPoint con GAUDI: comprueba que el documento sea el mismo y que la firma nueva
//! valga. La verificación es propia, así que no depende de .NET y funciona igual en macOS.

use crate::persona::Persona;
use crate::pki::{Cert, Validador, verificar as verificar_rsa};
use crate::red::Red;
use crate::xml::{Canonica, decodificar, escapar, leer as leer_xml};
use crate::zip::{Entrada, entradas};
use crate::{R, falla};
use const_oid::ObjectIdentifier;
use const_oid::db::rfc5912;
use roxmltree::Node;
use sha2::{Digest, Sha256, Sha384, Sha512};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const DS: &str = "http://www.w3.org/2000/09/xmldsig#";
const NS_TIPOS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const NS_RELACIONES: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const NS_FIRMA: &str = "http://schemas.openxmlformats.org/package/2006/digital-signature";
const RELACION_ORIGEN: &str = "http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/origin";
const RELACION_FIRMA: &str = "http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/signature";
const RELACION_CERTIFICADO: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/certificate";
const TIPO_RELACIONES: &str = "application/vnd.openxmlformats-package.relationships+xml";
const TIPO_FIRMA: &str = "application/vnd.openxmlformats-package.digital-signature-xmlsignature+xml";
const TIPO_ORIGEN: &str = "application/vnd.openxmlformats-package.digital-signature-origin";
const TIPO_CERTIFICADO: &str = "application/vnd.openxmlformats-package.digital-signature-certificate";
const TRANSFORMAR_RELACIONES: &str = "http://schemas.openxmlformats.org/package/2006/RelationshipTransform";
const PRINCIPAL: [&str; 2] = [
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument",
    "http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tipo {
    Word,
    Excel,
    PowerPoint,
}

impl Tipo {
    pub fn de_extension(extension: &str) -> Option<Self> {
        Some(match extension.to_ascii_lowercase().as_str() {
            "docx" => Self::Word,
            "xlsx" => Self::Excel,
            "pptx" => Self::PowerPoint,
            _ => return None,
        })
    }

    fn contenido(self) -> &'static str {
        match self {
            Self::Word => "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
            Self::Excel => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
            Self::PowerPoint => "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Relacion {
    origen: String,
    id: String,
    tipo: String,
    destino: String,
    externa: bool,
}

/// Lo que importa de un documento, sin lo que agregan las firmas.
struct Paquete<'a> {
    principal: String,
    /// Tipo de contenido y SHA-256 de cada parte.
    partes: BTreeMap<String, (String, [u8; 32])>,
    relaciones: BTreeSet<Relacion>,
    /// Las relaciones que llegan a las firmas o salen de ellas.
    de_firmas: Vec<Relacion>,
    /// Los XML de firma y su SHA-256.
    firmas: BTreeMap<String, [u8; 32]>,
    crudas: HashMap<String, (Entrada<'a>, String)>,
}

/// Los nombres de las partes no distinguen mayúsculas.
fn ruta(nombre: &str) -> R<String> {
    let mut bytes = Vec::new();
    let mut resto = nombre.as_bytes();
    while let [b, cola @ ..] = resto {
        let codificado = match (b, cola) {
            (b'%', [a, b, ..]) => char::from(*a).to_digit(16).zip(char::from(*b).to_digit(16)),
            _ => None,
        };
        if let Some((a, b)) = codificado {
            bytes.push(u8::try_from(a << 4 | b)?);
            resto = &cola[2..];
        } else {
            bytes.push(*b);
            resto = cola;
        }
    }
    let nombre = String::from_utf8(bytes)?;
    Ok(format!("/{}", nombre.trim_start_matches('/').to_lowercase()))
}

/// De qué parte son las relaciones que guarda un archivo `.rels`.
fn origen_de_relaciones(uri: &str) -> R<String> {
    if uri == "/_rels/.rels" {
        return Ok("/".into());
    }
    uri.rsplit_once('/')
        .and_then(|(carpeta, archivo)| {
            Some(format!("{}/{}", carpeta.strip_suffix("/_rels")?, archivo.strip_suffix(".rels")?))
        })
        .ok_or("El documento contiene relaciones de Office mal ubicadas.".into())
}

/// Resuelve los `.` y `..` de un destino.
fn destino(origen: &str, ruta_: &str) -> R<String> {
    let base = if ruta_.starts_with('/') { "" } else { origen.rsplit_once('/').map_or("", |(c, _)| c) };
    let mut partes: Vec<&str> = Vec::new();
    for p in base.split('/').chain(ruta_.split('/')) {
        match p {
            "" | "." => {}
            ".." => _ = partes.pop(),
            otro => partes.push(otro),
        }
    }
    ruta(&partes.join("/"))
}

fn exigido<'a>(n: Node<'a, '_>, nombre: &str) -> R<&'a str> {
    n.attribute(nombre).ok_or_else(|| format!("Al documento le falta el dato «{nombre}».").into())
}

fn relaciones_de(datos: &[u8], origen: &str) -> R<Vec<Relacion>> {
    let doc = leer_xml(decodificar(datos)?)?;
    if !doc.root_element().has_tag_name((NS_RELACIONES, "Relationships")) {
        return falla("El documento contiene relaciones de Office inválidas.");
    }
    let mut ids = BTreeSet::new();
    let mut lista = Vec::new();
    for n in doc.root_element().children().filter(|n| n.has_tag_name((NS_RELACIONES, "Relationship"))) {
        let (id, tipo, hacia) = (exigido(n, "Id")?, exigido(n, "Type")?, exigido(n, "Target")?);
        let externa = match n.attribute("TargetMode") {
            None | Some("Internal") => false,
            Some("External") => true,
            _ => return falla("El documento contiene relaciones de Office ambiguas."),
        };
        if id.is_empty() || !ids.insert(id) {
            return falla("El documento contiene relaciones de Office ambiguas.");
        }
        let destino = if externa {
            hacia.to_string()
        } else {
            let corte = hacia.find('#').unwrap_or(hacia.len());
            destino(origen, &hacia[..corte])? + &hacia[corte..]
        };
        lista.push(Relacion { origen: origen.into(), id: id.into(), tipo: tipo.into(), destino, externa });
    }
    Ok(lista)
}

impl<'a> Paquete<'a> {
    fn leer(contenido: &'a [u8], tipo: Tipo) -> R<Self> {
        Self::abrir(contenido, tipo)
            .map_err(|e| format!("No se pudo leer el documento como un archivo de Office válido. {e}").into())
    }

    fn abrir(contenido: &'a [u8], tipo: Tipo) -> R<Self> {
        const INDICE: &str = "[Content_Types].xml";
        let entradas = entradas(contenido)?;
        let mut indices = entradas.iter().filter(|e| e.nombre == INDICE);
        let (Some(indice), None) = (indices.next(), indices.next()) else { return falla("No trae su tabla de tipos.") };
        let datos = indice.leer()?;
        let doc = leer_xml(decodificar(&datos)?)?;
        if !doc.root_element().has_tag_name((NS_TIPOS, "Types")) {
            return falla("El documento no tiene una tabla de tipos de Office válida.");
        }
        let (mut por_extension, mut por_parte) = (HashMap::new(), HashMap::new());
        for n in doc.root_element().children() {
            let repetido = if n.has_tag_name((NS_TIPOS, "Default")) {
                por_extension.insert(exigido(n, "Extension")?.to_lowercase(), exigido(n, "ContentType")?.to_string())
            } else if n.has_tag_name((NS_TIPOS, "Override")) {
                por_parte.insert(ruta(exigido(n, "PartName")?)?, exigido(n, "ContentType")?.to_string())
            } else {
                None
            };
            if repetido.is_some() {
                return falla("El documento define dos veces el tipo de una parte.");
            }
        }

        let mut crudas = HashMap::new();
        for e in entradas.into_iter().filter(|e| e.nombre != INDICE && !e.nombre.ends_with('/')) {
            let uri = ruta(&e.nombre)?;
            let tipo = por_parte
                .get(&uri)
                .or_else(|| por_extension.get(uri.rsplit_once('.').map_or("", |(_, x)| x)))
                .ok_or("El documento contiene una parte sin tipo de contenido.")?;
            if crudas.insert(uri, (e, tipo.clone())).is_some() {
                return falla("El documento contiene partes de Office duplicadas.");
            }
        }

        let es_de_firma = |uri: &str| {
            crudas.get(uri).is_some_and(|(_, t)| [TIPO_FIRMA, TIPO_ORIGEN, TIPO_CERTIFICADO].contains(&t.as_str()))
        };
        let (mut partes, mut firmas) = (BTreeMap::new(), BTreeMap::new());
        let (mut relaciones, mut de_firmas) = (BTreeSet::new(), Vec::new());
        for (uri, (entrada, tipo)) in &crudas {
            if tipo == TIPO_RELACIONES {
                let origen = origen_de_relaciones(uri)?;
                for r in relaciones_de(&entrada.leer()?, &origen)? {
                    if es_de_firma(&origen) || (origen == "/" && r.tipo == RELACION_ORIGEN && es_de_firma(&r.destino)) {
                        de_firmas.push(r);
                    } else {
                        relaciones.insert(r);
                    }
                }
                continue;
            }
            let huella = || -> R<[u8; 32]> { Ok(Sha256::digest(entrada.leer()?).into()) };
            if tipo == TIPO_FIRMA {
                firmas.insert(uri.clone(), huella()?);
            } else if !es_de_firma(uri) {
                partes.insert(uri.clone(), (tipo.clone(), huella()?));
            }
        }
        let principales: Vec<&Relacion> = relaciones
            .iter()
            .filter(|r| r.origen == "/" && PRINCIPAL.contains(&r.tipo.as_str()) && !r.externa)
            .collect();
        let [principal] = principales[..] else { return falla("No se sabe cuál es su parte principal.") };
        if partes.get(&principal.destino).is_none_or(|(t, _)| t != tipo.contenido()) {
            return falla("El contenido del documento no coincide con su formato de Office.");
        }
        Ok(Self { principal: principal.destino.clone(), partes, relaciones, de_firmas, firmas, crudas })
    }

    fn parte(&self, uri: &str) -> R<(Vec<u8>, &str)> {
        let (entrada, tipo) = self.crudas.get(uri).ok_or("La firma cubre una parte que no está en el documento.")?;
        Ok((entrada.leer()?, tipo))
    }

    /// Si Office llega a esta firma siguiendo las relaciones. Una firma suelta en el ZIP no se muestra.
    fn enlazada(&self, uri: &str) -> bool {
        self.de_firmas.iter().any(|r| {
            r.tipo == RELACION_FIRMA
                && r.destino == uri
                && self.de_firmas.iter().any(|o| o.tipo == RELACION_ORIGEN && o.destino == r.origen)
        })
    }
}

/// Comprueba que un archivo sea un documento de Office que se pueda firmar.
pub fn revisar_documento(contenido: &[u8], tipo: Tipo) -> R<()> {
    Paquete::leer(contenido, tipo).map(|_| ())
}

/// Comprueba el documento que devolvió GAUDI: que el contenido sea el mismo, que la firma nueva lo cubra todo y que sea de
/// la persona indicada, con un certificado vigente. Devuelve `false` si todavía no hay una firma nueva.
pub fn verificar(
    original: &[u8],
    respuesta: &[u8],
    tipo: Tipo,
    persona: &Persona,
    red: &Red,
    raices: &[Cert],
) -> R<bool> {
    let (antes, ahora) = (Paquete::leer(original, tipo)?, Paquete::leer(respuesta, tipo)?);
    if ahora.partes != antes.partes || ahora.relaciones != antes.relaciones {
        return falla("La copia de GAUDI no coincide con el contenido del documento de Office que seleccionaste.");
    }
    if antes.firmas.values().any(|f| !ahora.firmas.values().any(|g| f == g)) {
        return falla("La copia de GAUDI cambió las firmas que ya estaban en el documento.");
    }
    let nuevas: Vec<&String> =
        ahora.firmas.iter().filter(|(_, f)| !antes.firmas.values().any(|g| g == *f)).map(|(uri, _)| uri).collect();
    for uri in &nuevas {
        if !ahora.enlazada(uri) {
            return falla("La firma nueva no está enlazada al documento, así que Office no la mostraría.");
        }
        let (datos, _) = ahora.parte(uri)?;
        let firma = Firma::verificar(&ahora, uri, decodificar(&datos)?)
            .map_err(|e| format!("No se pudo verificar la firma del documento de Office. {e}"))?;
        firma.cubre(&antes)?;
        if !persona.coincide(&firma.firmante)? {
            return falla("El certificado que firmó el documento difiere de la identidad indicada.");
        }
        if !firma.firmante.usos().is_some_and(|u| u.non_repudiation()) {
            return falla("El certificado que usó GAUDI no es de firma.");
        }
        let mut v = Validador::en_linea(red, raices);
        v.conocidos.extend(firma.otros);
        v.validar(&firma.firmante).map_err(|e| format!("No se pudo verificar el certificado de firma. {e}"))?;
    }
    Ok(!nuevas.is_empty())
}

/// Una firma XML ya comprobada contra el documento.
struct Firma {
    firmante: Cert,
    otros: Vec<Cert>,
    partes: BTreeSet<String>,
    /// Relaciones cubiertas: origen, si se eligió por tipo, y el identificador o el tipo.
    relaciones: BTreeSet<(String, bool, String)>,
}

impl Firma {
    fn verificar(paquete: &Paquete, uri: &str, texto: &str) -> R<Self> {
        let doc = leer_xml(texto)?;
        let raiz = doc.root_element();
        if !raiz.has_tag_name((DS, "Signature")) {
            return falla("No es una firma XML.");
        }
        let datos = hijo(raiz, "SignedInfo")?;

        // Primero la firma en sí: hasta que no se comprueba, nada de lo que dice el XML vale.
        let (metodo, comentarios) = canonica(hijo(datos, "CanonicalizationMethod")?)?;
        let firmado = metodo.como().aplicar(datos, comentarios);
        let algoritmo = match exigido(hijo(datos, "SignatureMethod")?, "Algorithm")? {
            "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256" => rfc5912::SHA_256_WITH_RSA_ENCRYPTION,
            "http://www.w3.org/2001/04/xmldsig-more#rsa-sha384" => rfc5912::SHA_384_WITH_RSA_ENCRYPTION,
            "http://www.w3.org/2001/04/xmldsig-more#rsa-sha512" => rfc5912::SHA_512_WITH_RSA_ENCRYPTION,
            otro => return falla(format!("Usa un algoritmo no admitido: {otro}")),
        };
        let valor = base64(contenido(hijo(raiz, "SignatureValue")?))?;
        let mut certificados = Vec::new();
        if let Ok(clave) = hijo(raiz, "KeyInfo") {
            for c in clave.descendants().filter(|n| n.has_tag_name((DS, "X509Certificate"))) {
                certificados.push(Cert::leer(&base64(contenido(c))?)?);
            }
        }
        for r in paquete.de_firmas.iter().filter(|r| r.origen == uri && r.tipo == RELACION_CERTIFICADO) {
            certificados.push(Cert::leer(&paquete.parte(&r.destino)?.0)?);
        }
        let vale = |c: &Cert, algoritmo: ObjectIdentifier| {
            c.clave().is_ok_and(|clave| verificar_rsa(&clave, algoritmo, None, &firmado, &valor).is_ok())
        };
        let posicion = certificados
            .iter()
            .position(|c| vale(c, algoritmo))
            .ok_or("La firma no coincide con ninguno de sus certificados.")?;
        let firmante = certificados.swap_remove(posicion);

        // Después, lo que cubre: elementos del propio XML y, en sus listas, las partes del documento.
        let mut firma = Self { firmante, otros: certificados, partes: BTreeSet::new(), relaciones: BTreeSet::new() };
        for referencia in hijos(datos, "Reference") {
            let id = exigido(referencia, "URI")?.strip_prefix('#').ok_or("Cubre algo que no se reconoce.")?;
            let mut iguales = doc.descendants().filter(|n| n.attribute("Id") == Some(id));
            let (Some(objeto), None) = (iguales.next(), iguales.next()) else {
                return falla("No se sabe qué parte del XML cubre.");
            };
            let (metodo, comentarios) = match transformaciones(referencia)[..] {
                [] => (Metodo::default(), false),
                [t] => canonica(t)?,
                _ => return falla("Usa más de una transformación."),
            };
            comparar(referencia, &metodo.como().aplicar(objeto, comentarios))?;
            for lista in objeto.descendants().filter(|n| n.has_tag_name((DS, "Manifest"))) {
                for referencia in hijos(lista, "Reference") {
                    firma.parte(paquete, referencia)?;
                }
            }
        }
        Ok(firma)
    }

    /// Una parte del documento: `/word/document.xml?ContentType=…`.
    fn parte(&mut self, paquete: &Paquete, referencia: Node) -> R<()> {
        let (nombre, tipo) = exigido(referencia, "URI")?
            .split_once("?ContentType=")
            .ok_or("La firma cubre una parte sin decir su tipo.")?;
        let uri = ruta(nombre)?;
        let (datos, real) = paquete.parte(&uri)?;
        if tipo != real {
            return falla(format!("La firma declara otro tipo para {uri}."));
        }
        let pasos = transformaciones(referencia);
        if real != TIPO_RELACIONES {
            let listo = match pasos[..] {
                [] => datos,
                [t] => {
                    let (metodo, comentarios) = canonica(t)?;
                    metodo.como().aplicar(leer_xml(decodificar(&datos)?)?.root(), comentarios)
                }
                _ => return falla("Usa más de una transformación."),
            };
            comparar(referencia, &listo)?;
            self.partes.insert(uri);
            return Ok(());
        }

        // De un archivo de relaciones se firman solo las elegidas, ordenadas y sin espacios: el resto puede cambiar,
        // porque al agregar una firma aparece la relación que lleva a ella.
        let ([seleccion], canonicas) = pasos.split_at_checked(1).ok_or("La firma cubre relaciones sin elegirlas.")?
        else {
            return falla("La firma cubre relaciones sin elegirlas.");
        };
        if seleccion.attribute("Algorithm") != Some(TRANSFORMAR_RELACIONES) || canonicas.len() > 1 {
            return falla("La firma cubre relaciones de una forma que no se reconoce.");
        }
        let origen = origen_de_relaciones(&uri)?;
        let mut elegidas = Vec::new();
        for n in seleccion.children().filter(Node::is_element) {
            let por_tipo = n.has_tag_name((NS_FIRMA, "RelationshipsGroupReference"));
            if !por_tipo && !n.has_tag_name((NS_FIRMA, "RelationshipReference")) {
                return falla("La firma elige relaciones de una forma que no se reconoce.");
            }
            let valor = exigido(n, if por_tipo { "SourceType" } else { "SourceId" })?;
            elegidas.push((por_tipo, valor));
            self.relaciones.insert((origen.clone(), por_tipo, valor.into()));
        }
        let relaciones = leer_xml(decodificar(&datos)?)?;
        let mut firmadas: Vec<Node> = relaciones
            .root_element()
            .children()
            .filter(|n| n.has_tag_name((NS_RELACIONES, "Relationship")))
            .filter(|n| elegidas.iter().any(|(tipo, v)| n.attribute(if *tipo { "Type" } else { "Id" }) == Some(v)))
            .collect();
        firmadas.sort_by_key(|n| n.attribute("Id"));
        let mut xml = format!("<Relationships xmlns=\"{NS_RELACIONES}\">");
        for n in firmadas {
            xml.push_str("<Relationship");
            for clave in ["Id", "Target", "TargetMode", "Type"] {
                let valor = n.attribute(clave).unwrap_or(if clave == "TargetMode" { "Internal" } else { "" });
                xml.push_str(&format!(" {clave}=\""));
                escapar(&mut xml, valor, true);
                xml.push('"');
            }
            xml.push_str("></Relationship>");
        }
        xml.push_str("</Relationships>");
        comparar(referencia, xml.as_bytes())
    }

    /// Office deja afuera las propiedades descriptivas y la miniatura. Todo lo demás tiene que estar firmado.
    fn cubre(&self, original: &Paquete) -> R<()> {
        let hace_falta = |uri: &str| uri == original.principal || !uri.starts_with("/docprops/");
        let partes = original.partes.keys().all(|uri| !hace_falta(uri) || self.partes.contains(uri));
        let relaciones = original
            .relaciones
            .iter()
            .filter(|r| {
                (original.partes.contains_key(&r.origen) && hace_falta(&r.origen))
                    || (r.origen == "/" && PRINCIPAL.contains(&r.tipo.as_str()))
            })
            .all(|r| {
                self.relaciones.contains(&(r.origen.clone(), false, r.id.clone()))
                    || self.relaciones.contains(&(r.origen.clone(), true, r.tipo.clone()))
            });
        if !partes || !relaciones {
            return falla("La firma no protege todo el contenido del documento de Office.");
        }
        Ok(())
    }
}

fn hijos<'a, 'i>(n: Node<'a, 'i>, nombre: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(move |h| h.has_tag_name((DS, nombre)))
}

fn hijo<'a, 'i>(n: Node<'a, 'i>, nombre: &'static str) -> R<Node<'a, 'i>> {
    let mut todos = hijos(n, nombre);
    match (todos.next(), todos.next()) {
        (Some(h), None) => Ok(h),
        _ => falla(format!("La firma debe tener un solo «{nombre}».")),
    }
}

fn transformaciones<'a, 'i>(referencia: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    hijos(referencia, "Transforms").flat_map(|t| hijos(t, "Transform")).collect()
}

/// Todo el texto de un elemento: el lector puede partirlo si trae comentarios.
fn contenido(n: Node) -> String {
    n.descendants().filter(Node::is_text).filter_map(|t| t.text()).collect()
}

/// La forma canónica que pide un elemento, con su lista de prefijos.
#[derive(Default)]
struct Metodo<'a>(Option<Vec<&'a str>>);

impl Metodo<'_> {
    fn como(&self) -> Canonica<'_> {
        self.0.as_ref().map_or(Canonica::Inclusiva, |lista| Canonica::Exclusiva(lista))
    }
}

fn canonica<'a>(n: Node<'a, '_>) -> R<(Metodo<'a>, bool)> {
    const EXCLUSIVA: &str = "http://www.w3.org/2001/10/xml-exc-c14n#";
    let algoritmo = exigido(n, "Algorithm")?;
    let (base, comentarios) = match algoritmo.strip_suffix("WithComments") {
        Some(base) => (base, true),
        None => (algoritmo, false),
    };
    match base.trim_end_matches('#') {
        "http://www.w3.org/TR/2001/REC-xml-c14n-20010315" => Ok((Metodo(None), comentarios)),
        b if b == EXCLUSIVA.trim_end_matches('#') => {
            let lista = n.children().find(|h| h.has_tag_name((EXCLUSIVA, "InclusiveNamespaces")));
            let lista = lista.and_then(|h| h.attribute("PrefixList")).unwrap_or("").split_whitespace();
            Ok((Metodo(Some(lista.map(|p| if p == "#default" { "" } else { p }).collect())), comentarios))
        }
        otro => falla(format!("Usa una transformación no admitida: {otro}")),
    }
}

/// Compara el resumen que declara la referencia con el de los datos.
fn comparar(referencia: Node, datos: &[u8]) -> R<()> {
    let real = match exigido(hijo(referencia, "DigestMethod")?, "Algorithm")? {
        "http://www.w3.org/2001/04/xmlenc#sha256" => Sha256::digest(datos).to_vec(),
        "http://www.w3.org/2001/04/xmldsig-more#sha384" => Sha384::digest(datos).to_vec(),
        "http://www.w3.org/2001/04/xmlenc#sha512" => Sha512::digest(datos).to_vec(),
        otro => return falla(format!("Usa un resumen no admitido: {otro}")),
    };
    if base64(contenido(hijo(referencia, "DigestValue")?))? != real {
        let cual = referencia.attribute("URI").unwrap_or_default();
        return falla(format!(
            "El contenido no coincide con lo que se firmó: {}",
            cual.split('?').next().unwrap_or(cual)
        ));
    }
    Ok(())
}

fn base64(texto: String) -> R<Vec<u8>> {
    let limpio: Vec<u8> = texto.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut salida = Vec::with_capacity(limpio.len() / 4 * 3);
    let fin = limpio.iter().rposition(|b| *b != b'=').map_or(0, |p| p + 1);
    if !limpio.len().is_multiple_of(4) || limpio.len() - fin > 2 {
        return falla("Base64 inválido.");
    }
    for grupo in limpio[..fin].chunks(4) {
        let mut n = 0u32;
        for b in grupo {
            let v = match b {
                b'A'..=b'Z' => b - b'A',
                b'a'..=b'z' => b - b'a' + 26,
                b'0'..=b'9' => b - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return falla("Base64 inválido."),
            };
            n = n << 6 | u32::from(v);
        }
        let sobran = 4 - grupo.len();
        let bytes = (n << (6 * sobran)).to_be_bytes();
        salida.extend_from_slice(&bytes[1..4 - sobran]);
    }
    Ok(salida)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn decodifica_base64() {
        for (texto, datos) in [("", ""), ("Zg==", "f"), ("Zm8=", "fo"), ("Zm\n9v", "foo"), ("Zm9vYmE=", "fooba")] {
            assert_eq!(base64(texto.into()).unwrap(), datos.as_bytes());
        }
        assert!(base64("Zg".into()).is_err() && base64("Z===".into()).is_err() && base64("Zm9*".into()).is_err());
    }

    #[test]
    fn resuelve_destinos() {
        assert_eq!(destino("/word/document.xml", "../media/Foto%201.PNG").unwrap(), "/media/foto 1.png");
        assert_eq!(destino("/word/document.xml", "/a/./b").unwrap(), "/a/b");
        assert_eq!(destino("/", "word/document.xml").unwrap(), "/word/document.xml");
        assert_eq!(origen_de_relaciones("/word/_rels/document.xml.rels").unwrap(), "/word/document.xml");
        assert!(origen_de_relaciones("/word/document.xml.rels").is_err());
    }
}
