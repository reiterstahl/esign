//! Firma desde el teléfono con el Agente GAUDI: se le prepara una copia con el aviso y se comprueba lo que devuelve.

use crate::aviso::{Datos, Diseno, Estilo, Formato, Momento, dibujar};
use crate::cambios::{Etiquetas, revisar};
use crate::cms_pades::{verificar_firma, verificar_sello};
use crate::firmar::{definir_productor, tiene_firmas};
use crate::pagina::{Pagina, Sitio, admite_firmas, heredado};
use crate::pdf::{Edicion, Pdf, flujo, texto};
use crate::persona::Persona;
use crate::pki::{Cert, Evidencia, Validador, largo};
use crate::{R, ahora, falla};
use lopdf::{Dictionary, Object, ObjectId};
use sha2::{Digest, Sha256};

/// Topes al descomprimir, para que un archivo mal hecho no agote la memoria.
const CONTENIDO_MAXIMO: usize = 256 * 1024 * 1024;
const DATO_MAXIMO: usize = 20 * 1024 * 1024;

pub struct Pedido<'a> {
    /// Dónde va el aviso. Puede repetirse. Si no va en ningún lado, la copia es idéntica al original: es la única forma de
    /// firmar un PDF que ya tiene firmas sin alterarlas.
    pub sitios: &'a [Sitio],
    pub estilo: &'a Estilo,
    pub persona: &'a Persona,
    /// Saca las etiquetas de accesibilidad: en algunos PDF, el sello que agrega GAUDI hace que Acrobat reclame.
    pub sin_etiquetas: bool,
    /// La hora que muestra el aviso, en segundos desde 1970. La oficial la pone el sello.
    pub instante: u64,
}

/// Dibuja el mismo aviso en cada sitio, encima de lo que ya tienen las páginas.
pub(crate) fn poner_avisos(edicion: &mut Edicion, sitios: &[Sitio], estilo: &Estilo, datos: &Datos) -> R<()> {
    let mut formas: Vec<(Formato, Object)> = Vec::new();
    let mut paginas: Vec<(ObjectId, Vec<Puesta>)> = Vec::new();
    for s in sitios {
        let forma = match formas.iter().find(|(formato, _)| *formato == s.formato) {
            Some((_, forma)) => forma.clone(),
            None => {
                let diseno = Diseno { estilo: estilo.clone(), formato: s.formato };
                let forma = edicion.agregar_varios(|n| dibujar(&diseno, datos, 0).objetos(n))?;
                formas.push((s.formato, forma.clone()));
                forma
            }
        };
        let pagina = Pagina::leer(edicion.pdf, s.pagina)?;
        let (ancho, alto) = s.formato.medidas();
        let [a, b, c, d, e, f] = pagina.matriz(s.recuadro);
        let puesta = (forma, [a / ancho, b / ancho, c / alto, d / alto, e, f]);
        // Todos los de una página van juntos, porque la página se cambia una sola vez.
        match paginas.iter_mut().find(|(id, _)| *id == pagina.id) {
            Some((_, puestas)) => puestas.push(puesta),
            None => paginas.push((pagina.id, vec![puesta])),
        }
    }
    paginas.into_iter().try_for_each(|(id, puestas)| poner_en_pagina(edicion, id, &puestas))
}

/// Pone sobre cada aviso dibujado un enlace al panel de firmas.
pub(crate) fn enlazar(edicion: &mut Edicion, sitios: &[Sitio]) -> R<()> {
    let nombre = |n: &str| Object::Name(n.as_bytes().to_vec());
    for s in sitios {
        let pagina = Pagina::leer(edicion.pdf, s.pagina)?;
        let enlace = Dictionary::from_iter([
            ("Type", nombre("Annot")),
            ("Subtype", nombre("Link")),
            ("Rect", pagina.rect(s.recuadro).map(Object::Real).to_vec().into()),
            ("Border", vec![Object::from(0); 3].into()),
            ("H", nombre("N")),
            ("Contents", texto("Abrir el panel de firmas digitales")),
            ("A", Dictionary::from_iter([("S", nombre("Named")), ("N", nombre("ShowHideSignatures"))]).into()),
        ]);
        let enlace = edicion.agregar(enlace);
        edicion.cambiar(pagina.id, "Annots", Object::Array(Vec::new()), |lista| {
            lista.as_array_mut()?.push(enlace);
            Ok(())
        })?;
    }
    Ok(())
}

/// Una copia sin firmar, para ver cómo queda el aviso. `datos` tiene que decir que es una muestra.
pub fn exportar_muestra(original: &[u8], sitios: &[Sitio], estilo: &Estilo, datos: &Datos) -> R<Vec<u8>> {
    if !datos.muestra {
        return falla("Una copia sin firmar tiene que decir que es una vista previa.");
    }
    let pdf = Pdf::abrir(original.to_vec())?;
    let mut edicion = Edicion::nueva(&pdf);
    poner_avisos(&mut edicion, sitios, estilo, datos)?;
    edicion.terminar()
}

/// La copia para GAUDI: cada aviso dibujado en su página y encima un enlace al panel de firmas, porque el agente firma con
/// un campo invisible. Sale en una sola revisión y sin huecos, para que Acrobat no tenga nada que reparar.
pub fn preparar(original: &[u8], p: &Pedido) -> R<Vec<u8>> {
    let pdf = Pdf::abrir(original.to_vec())?;
    if p.sitios.is_empty() {
        admite_firmas(&pdf)?;
        return Ok(original.to_vec());
    }
    if tiene_firmas(&pdf) {
        return falla("El PDF ya tiene una firma. Agregar el aviso de GAUDI cambiaría su contenido firmado.");
    }
    let datos = Datos {
        nombre: p.persona.nombre.clone(),
        identificacion: p.persona.identificacion.clone(),
        tipo: p.persona.tipo.clone(),
        huella: Sha256::digest(original).into(),
        momento: Momento::Solicitud(p.instante),
        razon: String::new(),
        cadena: ["Raíz nacional de Costa Rica", "Política persona física", "CA SINPE"].map(String::from).to_vec(),
        muestra: false,
    };
    let mut edicion = Edicion::nueva(&pdf);
    definir_productor(&mut edicion, p.instante)?;
    if p.sin_etiquetas {
        quitar_etiquetas(&mut edicion)?;
    }

    poner_avisos(&mut edicion, p.sitios, p.estilo, &datos)?;
    enlazar(&mut edicion, p.sitios)?;
    Pdf::abrir(edicion.terminar()?)?.reescribir()
}

fn quitar_etiquetas(edicion: &mut Edicion) -> R<()> {
    let pdf = edicion.pdf;
    let raiz = edicion.dicc(pdf.raiz()?)?;
    raiz.remove(b"StructTreeRoot");
    raiz.remove(b"MarkInfo");
    for id in pdf.doc.page_iter() {
        let pagina = edicion.dicc(id)?;
        pagina.remove(b"StructParents");
        if pagina.get(b"Tabs").and_then(Object::as_name).is_ok_and(|n| n == b"S") {
            pagina.remove(b"Tabs");
        }
        if !pagina.has(b"Annots") {
            continue;
        }
        let mut sueltas: Vec<ObjectId> = Vec::new();
        edicion.cambiar(id, "Annots", Object::Array(Vec::new()), |lista| {
            for a in lista.as_array_mut()? {
                match a {
                    Object::Reference(id) => sueltas.push(*id),
                    Object::Dictionary(d) => _ = d.remove(b"StructParent"),
                    _ => {}
                }
            }
            Ok(())
        })?;
        for a in sueltas {
            if let Ok(d) = edicion.dicc(a) {
                d.remove(b"StructParent");
            }
        }
    }
    Ok(())
}

/// Un dibujo y la matriz que lo lleva a su lugar.
type Puesta = (Object, [f64; 6]);

/// Dibuja encima de lo que ya tiene la página, sin que la afecte el estado gráfico que quedó abierto.
fn poner_en_pagina(edicion: &mut Edicion, id: ObjectId, puestas: &[Puesta]) -> R<()> {
    let pdf = edicion.pdf;
    let mut recursos = match heredado(pdf, id, b"Resources") {
        Some(r) => r.as_dict()?.clone(),
        None => Dictionary::new(),
    };
    let mut objetos = match recursos.get(b"XObject") {
        Ok(x) => pdf.resolver(x)?.as_dict()?.clone(),
        Err(_) => Dictionary::new(),
    };
    let mut dibujos = Vec::new();
    for (forma, matriz) in puestas {
        let nombre =
            (0..).map(|n| format!("eSign{n}")).find(|n| !objetos.has(n.as_bytes())).expect("siempre hay uno libre");
        objetos.set(nombre.as_str(), forma.clone());
        let numeros: Vec<String> = matriz.iter().map(f64::to_string).collect();
        dibujos.push(format!("q {} cm /{nombre} Do Q", numeros.join(" ")));
    }
    recursos.set("XObject", objetos);

    let partes = match pdf.doc.get_dictionary(id)?.get(b"Contents") {
        Err(_) => Vec::new(),
        Ok(c) => match pdf.resolver(c)? {
            Object::Array(partes) => partes.clone(),
            Object::Null => Vec::new(),
            _ => vec![c.clone()],
        },
    };
    let mut contenido = Vec::new();
    for parte in &partes {
        let flujo = pdf.resolver(parte)?.as_stream()?;
        contenido.extend(flujo.get_plain_content_with_limit(CONTENIDO_MAXIMO).unwrap_or_default());
        contenido.push(b'\n');
    }
    let (faltan, sobran) = estados_abiertos(&contenido);
    let abrir = "q ".repeat(faltan + 1);
    let cerrar = format!("\n{}{}", "Q ".repeat(sobran + 1), dibujos.join("\n"));
    let mut nuevas = vec![edicion.agregar(flujo(Dictionary::new(), abrir))];
    nuevas.extend(partes);
    nuevas.push(edicion.agregar(flujo(Dictionary::new(), cerrar)));
    let pagina = edicion.dicc(id)?;
    pagina.set("Contents", nuevas);
    pagina.set("Resources", recursos);
    Ok(())
}

/// Cuántos `q` le faltan al principio para sus `Q`, y cuántos deja abiertos si se le agregan.
fn estados_abiertos(contenido: &[u8]) -> (usize, usize) {
    let (mut nivel, mut minimo) = (0isize, 0isize);
    let delimita = |b: u8| b.is_ascii_whitespace() || b == 0 || b"()<>[]{}/%".contains(&b);
    let mut i = 0;
    while i < contenido.len() {
        match contenido[i] {
            b'%' => i += contenido[i..].iter().position(|b| b"\r\n".contains(b)).unwrap_or(contenido.len() - i),
            b'(' => {
                let mut dentro = 0;
                while i < contenido.len() {
                    match contenido[i] {
                        b'\\' => i += 1,
                        b'(' => dentro += 1,
                        b')' => dentro -= 1,
                        _ => {}
                    }
                    i += 1;
                    if dentro == 0 {
                        break;
                    }
                }
            }
            b'/' => {
                i += 1;
                i += contenido[i..].iter().position(|b| delimita(*b)).unwrap_or(contenido.len() - i);
            }
            b if delimita(b) => i += 1,
            _ => {
                let fin = i + contenido[i..].iter().position(|b| delimita(*b)).unwrap_or(contenido.len() - i);
                match &contenido[i..fin] {
                    b"q" => nivel += 1,
                    b"Q" => {
                        nivel -= 1;
                        minimo = minimo.min(nivel);
                    }
                    b"ID" => {
                        // Una imagen dentro del contenido: sus bytes pueden parecer cualquier cosa.
                        let resto = &contenido[fin..];
                        let final_ = resto
                            .windows(4)
                            .position(|v| v[0].is_ascii_whitespace() && &v[1..3] == b"EI" && delimita(v[3]));
                        i = final_.map_or(contenido.len(), |p| fin + p + 3);
                        continue;
                    }
                    _ => {}
                }
                i = fin;
            }
        }
    }
    (minimo.unsigned_abs(), (nivel - minimo).unsigned_abs())
}

#[derive(Debug, PartialEq)]
pub enum Respuesta {
    /// Todavía no hay una firma completa que revisar.
    Pendiente(&'static str),
    Firmada(Firmada),
}

#[derive(Debug, PartialEq)]
pub struct Firmada {
    /// Hora certificada, en segundos desde 1970.
    pub hora: u64,
    /// La hora sale del sello del documento, porque la firma no trae uno propio.
    pub sello_del_documento: bool,
}

/// Comprueba el PDF que devolvió GAUDI, sin red y solo con lo que trae: que sea la copia preparada, que lo único nuevo
/// sean firmas y sellos, que valgan, que nadie estuviera revocado y que firmara la persona del aviso.
pub fn verificar(preparado: &[u8], respuesta: &[u8], persona: &Persona, raices: &[Cert]) -> R<Respuesta> {
    if respuesta == preparado {
        return Ok(Respuesta::Pendiente("GAUDI todavía no ha firmado esta copia."));
    }
    if !respuesta.starts_with(preparado) {
        return falla("El archivo firmado debe corresponder al PDF que preparó eSign.");
    }
    // Un lector puede recuperar una revisión anterior mientras se escribe la última.
    if !termina(respuesta) {
        return Ok(Respuesta::Pendiente("GAUDI todavía está escribiendo el PDF."));
    }
    let copia = Pdf::abrir(preparado.to_vec())?;
    let pdf = Pdf::abrir(respuesta.to_vec())?;
    let (mut firmas, mut sellos) = (Vec::new(), Vec::new());
    for campo in revisar(&copia, &pdf, Etiquetas::Libres).map_err(|e| format!("GAUDI cambió el documento. {e}"))? {
        let Ok(valor) = pdf.doc.get_dictionary(campo)?.get(b"V") else { continue };
        let parte = Parte::leer(respuesta, pdf.resolver(valor)?.as_dict()?)?;
        if parte.es_sello { &mut sellos } else { &mut firmas }.push(parte);
    }
    if firmas.is_empty() {
        return Ok(Respuesta::Pendiente("El PDF todavía no contiene una firma de GAUDI."));
    }
    let evidencia = datos_de_validacion(&pdf)?;

    // Cada sello prueba que todo lo anterior a él ya existía a esa hora.
    let mut horas = Vec::new();
    for s in &sellos {
        let hora = sello_valido(&verificar_sello(&s.cms, &s.firmado)?, &evidencia, raices)
            .map_err(|e| format!("No se pudo verificar el sello de tiempo del documento. {e}"))?;
        horas.push((s.fin, hora));
    }
    let (mut propias, mut prestadas) = (Vec::new(), Vec::new());
    for f in &firmas {
        // Lo que pasó antes de firmar quedó firmado; lo de después solo pueden ser sellos y datos de validación.
        let firmado = Pdf::abrir(respuesta[..f.fin].to_vec())?;
        revisar(&copia, &firmado, Etiquetas::Libres).map_err(|e| format!("GAUDI cambió el documento. {e}"))?;
        revisar(&firmado, &pdf, Etiquetas::Estrictas)
            .map_err(|e| format!("El PDF contiene cambios posteriores a la firma que eSign no pudo validar. {e}"))?;

        let firma =
            verificar_firma(&f.cms, &f.firmado).map_err(|e| format!("No se pudo verificar la firma de GAUDI. {e}"))?;
        let hora = match &firma.sello {
            Some(sello) => {
                let hora = sello_valido(sello, &evidencia, raices)
                    .map_err(|e| format!("No se pudo verificar el sello de tiempo de la firma. {e}"))?;
                propias.push(hora);
                hora
            }
            None => {
                let posteriores = horas.iter().filter(|(fin, _)| *fin > f.fin).map(|(_, hora)| *hora);
                let hora = posteriores
                    .min()
                    .ok_or("La firma no tiene un sello de tiempo verificable que cubra su revisión.")?;
                prestadas.push(hora);
                hora
            }
        };
        if !firma.firmante.usos().is_some_and(|u| u.non_repudiation()) {
            return falla("El certificado que usó GAUDI no es de firma.");
        }
        let mut v = Validador::del_documento(&evidencia, hora, raices);
        v.conocidos.extend(firma.otros);
        v.validar(&firma.firmante).map_err(|e| format!("No se pudo verificar la firma de GAUDI. {e}"))?;
        if !persona.coincide(&firma.firmante)? {
            return falla("El nombre o la identificación del certificado difiere de los datos que indicaste.");
        }
    }
    let sello_del_documento = propias.is_empty();
    let hora = propias.into_iter().min().or(prestadas.into_iter().min()).ok_or("La firma no tiene hora.")?;
    Ok(Respuesta::Firmada(Firmada { hora, sello_del_documento }))
}

fn sello_valido(sello: &crate::cms_pades::Sello, evidencia: &Evidencia, raices: &[Cert]) -> R<u64> {
    if sello.hora > ahora() + 300 {
        return falla("Tiene una hora futura. Revisá el reloj del equipo.");
    }
    let mut v = Validador::del_documento(evidencia, sello.hora, raices);
    v.conocidos.extend(sello.otros.iter().cloned());
    v.validar(&sello.autoridad)?;
    Ok(sello.hora)
}

fn termina(contenido: &[u8]) -> bool {
    let fin = contenido.iter().rposition(|b| !b.is_ascii_whitespace() && *b != 0).map_or(0, |p| p + 1);
    contenido[..fin].ends_with(b"%%EOF")
}

/// Un diccionario de firma o de sello, con los bytes que cubre.
struct Parte {
    es_sello: bool,
    cms: Vec<u8>,
    firmado: Vec<u8>,
    /// Hasta dónde llega: el final de su revisión.
    fin: usize,
}

impl Parte {
    fn leer(contenido: &[u8], d: &Dictionary) -> R<Self> {
        let subtipo = d.get(b"SubFilter")?.as_name()?;
        let es_sello = match (d.get(b"Type").and_then(Object::as_name).unwrap_or(b"Sig"), subtipo) {
            (b"DocTimeStamp", b"ETSI.RFC3161") => true,
            (b"Sig", b"ETSI.CAdES.detached" | b"adbe.pkcs7.detached") => false,
            _ => return falla("El PDF tiene una firma de un tipo que eSign no reconoce."),
        };
        let rango = d.get(b"ByteRange")?.as_array()?.iter().map(|n| Ok(usize::try_from(n.as_i64()?)?));
        let rango = rango.collect::<R<Vec<_>>>()?;
        let [0, a, b, largo_final] = rango[..] else { return falla("La firma cubre un rango raro del archivo.") };
        let fin = b.checked_add(largo_final).filter(|f| *f <= contenido.len() && a + 2 <= b && b < *f);
        let fin = fin.ok_or("La firma cubre un rango que no está en el archivo.")?;

        // Lo único sin cubrir tiene que ser la propia firma, y nada más.
        let hueco = &contenido[a..b];
        let hex =
            hueco.strip_prefix(b"<").and_then(|h| h.strip_suffix(b">")).ok_or("La firma deja bytes sin cubrir.")?;
        let guardado = d.get(b"Contents")?.as_str()?;
        if !hexadecimal(hex).is_some_and(|h| h == guardado) {
            return falla("La firma deja bytes sin cubrir.");
        }
        if !termina(&contenido[..fin]) {
            return falla("La firma no cubre su revisión completa.");
        }
        let (e, l) = largo(guardado)?;
        let (cms, relleno) = guardado.split_at_checked(e + l).ok_or("La firma está cortada.")?;
        if relleno.iter().any(|b| *b != 0) {
            return falla("La firma trae datos de más.");
        }
        Ok(Self { es_sello, cms: cms.to_vec(), firmado: [&contenido[..a], &contenido[b..fin]].concat(), fin })
    }
}

fn hexadecimal(texto: &[u8]) -> Option<Vec<u8>> {
    let cifra = |b: u8| char::from(b).to_digit(16);
    let (pares, []) = texto.as_chunks::<2>() else { return None };
    pares.iter().map(|[a, b]| u8::try_from(cifra(*a)? << 4 | cifra(*b)?).ok()).collect()
}

fn datos_de_validacion(pdf: &Pdf) -> R<Evidencia> {
    let mut evidencia = Evidencia::default();
    let Ok(dss) = pdf.doc.catalog()?.get(b"DSS") else { return Ok(evidencia) };
    let dss = pdf.resolver(dss)?.as_dict()?;
    for (clave, destino) in
        [(&b"Certs"[..], &mut evidencia.certificados), (b"OCSPs", &mut evidencia.ocsp), (b"CRLs", &mut evidencia.crl)]
    {
        let Ok(lista) = dss.get(clave) else { continue };
        for dato in pdf.resolver(lista)?.as_array()? {
            destino.insert(pdf.resolver(dato)?.as_stream()?.get_plain_content_with_limit(DATO_MAXIMO)?);
        }
    }
    Ok(evidencia)
}

#[cfg(test)]
mod pruebas {
    use super::estados_abiertos;

    #[test]
    fn cuenta_los_estados_graficos() {
        assert_eq!(estados_abiertos(b""), (0, 0));
        assert_eq!(estados_abiertos(b"q 1 0 0 1 0 0 cm Q"), (0, 0));
        assert_eq!(estados_abiertos(b"q q Q"), (0, 1));
        assert_eq!(estados_abiertos(b"Q Q q"), (2, 1));
        assert_eq!(estados_abiertos(b"(q \\) q (q) Q) Tj /q gs % Q Q\nq <71> Tj"), (0, 1));
        assert_eq!(estados_abiertos(b"q BI /W 1 ID Q Q Q \nEI Q"), (0, 0));
    }
}
