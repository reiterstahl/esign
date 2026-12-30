//! Qué cambió entre dos versiones de un PDF. Solo se acepta lo que agrega una firma: campos invisibles, datos de
//! validación y sus anotaciones. Todo lo demás tiene que ser idéntico, objeto por objeto.

use crate::pdf::{Pdf, real};
use crate::{R, falla};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::HashSet;

/// Lo que puede cambiar en el catálogo. De cada cosa se ocupa una comprobación aparte, salvo de lo que no se ve.
const DEL_CATALOGO: [&[u8]; 6] = [b"AcroForm", b"DSS", b"Extensions", b"Metadata", b"MarkInfo", b"Version"];
const DEL_FORMULARIO: [&[u8]; 5] = [b"Fields", b"SigFlags", b"DA", b"DR", b"Q"];
const DEL_CAMPO: [&[u8]; 16] = [
    b"AP",
    b"Border",
    b"BS",
    b"DA",
    b"F",
    b"Ff",
    b"FT",
    b"MK",
    b"P",
    b"Rect",
    b"StructParent",
    b"Subtype",
    b"T",
    b"TU",
    b"Type",
    b"V",
];

#[derive(Clone, Copy, PartialEq)]
pub enum Etiquetas {
    /// Antes de firmar, GAUDI puede acomodar el árbol de accesibilidad: no se ve en la página y queda firmado.
    Libres,
    /// Después de firmar, solo puede sumar la etiqueta de cada campo nuevo.
    Estrictas,
}

/// Falla si hay algún cambio que no sea de los permitidos. Devuelve los campos de firma nuevos.
pub fn revisar(antes: &Pdf, despues: &Pdf, etiquetas: Etiquetas) -> R<Vec<ObjectId>> {
    let raiz = antes.raiz()?;
    if despues.raiz()? != raiz {
        return falla("El PDF tiene otro catálogo.");
    }
    let (catalogo, nuevo) = (antes.doc.catalog()?, despues.doc.catalog()?);
    if !iguales_salvo(catalogo, nuevo, &DEL_CATALOGO) {
        return falla("Cambió el catálogo del PDF.");
    }
    let mut explicados = HashSet::from([raiz]);
    explicados.extend(datos_del_documento(antes, despues)?);

    let (formulario, nuevo) = (opcional(antes, catalogo, b"AcroForm")?, opcional(despues, nuevo, b"AcroForm")?);
    if !iguales_salvo(&formulario, &nuevo, &DEL_FORMULARIO) {
        return falla("Cambió el formulario del PDF.");
    }
    explicados.extend(catalogo.get(b"AcroForm").and_then(Object::as_reference));
    let campos = agregados(antes, &formulario, despues, &nuevo, b"Fields", &mut explicados)?;
    for campo in &campos {
        campo_invisible(antes, despues, *campo)?;
    }

    for pagina in antes.doc.page_iter() {
        let (vieja, nueva) = (antes.doc.get_dictionary(pagina)?, despues.doc.get_dictionary(pagina)?);
        let libres: &[&[u8]] =
            if etiquetas == Etiquetas::Libres { &[b"Annots", b"Tabs", b"StructParents"] } else { &[b"Annots"] };
        if !iguales_salvo(vieja, nueva, libres) {
            return falla("Cambió una página del PDF.");
        }
        let anotaciones = agregados(antes, vieja, despues, nueva, b"Annots", &mut explicados)?;
        if anotaciones.iter().any(|a| !campos.contains(a)) {
            return falla("El PDF tiene una anotación nueva.");
        }
        explicados.insert(pagina);
    }
    match etiquetas {
        Etiquetas::Libres => arbol(antes, &mut explicados),
        Etiquetas::Estrictas => explicados.extend(etiquetas_nuevas(antes, despues, &campos)?),
    }

    for (id, objeto) in &antes.doc.objects {
        if !explicados.contains(id) && !despues.doc.objects.get(id).is_some_and(|o| iguales(objeto, o)) {
            return falla(format!("Cambió el objeto {} del PDF.", id.0));
        }
    }
    Ok(campos)
}

/// Igualdad de contenido. No importa si un texto está escrito en hexadecimal ni si un número lleva decimales.
fn iguales(a: &Object, b: &Object) -> bool {
    match (a, b) {
        (Object::String(a, _), Object::String(b, _)) => a == b,
        (Object::Array(a), Object::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| iguales(a, b)),
        (Object::Dictionary(a), Object::Dictionary(b)) => iguales_salvo(a, b, &[]),
        (Object::Stream(a), Object::Stream(b)) => a.content == b.content && iguales_salvo(&a.dict, &b.dict, &[]),
        (Object::Integer(a), Object::Integer(b)) => a == b,
        _ => match (real(a), real(b)) {
            (Some(a), Some(b)) => a == b,
            _ => a == b,
        },
    }
}

fn iguales_salvo(a: &Dictionary, b: &Dictionary, salvo: &[&[u8]]) -> bool {
    // Una clave con null es lo mismo que no tenerla.
    let contiene = |a: &Dictionary, b: &Dictionary| {
        a.iter().all(|(clave, valor)| {
            salvo.contains(&clave.as_slice()) || iguales(valor, b.get(clave.as_slice()).unwrap_or(&Object::Null))
        })
    };
    contiene(a, b) && contiene(b, a)
}

fn opcional(pdf: &Pdf, dicc: &Dictionary, clave: &[u8]) -> R<Dictionary> {
    match dicc.get(clave) {
        Ok(valor) => Ok(pdf.resolver(valor)?.as_dict()?.clone()),
        Err(_) => Ok(Dictionary::new()),
    }
}

fn lista<'a>(pdf: &'a Pdf, dicc: &'a Dictionary, clave: &[u8]) -> R<&'a [Object]> {
    match dicc.get(clave) {
        Ok(valor) => Ok(pdf.resolver(valor)?.as_array()?),
        Err(_) => Ok(&[]),
    }
}

/// Lo que se sumó al final de una lista. Lo que ya estaba tiene que seguir igual y en el mismo orden.
fn agregados(
    antes: &Pdf,
    viejo: &Dictionary,
    despues: &Pdf,
    nuevo: &Dictionary,
    clave: &[u8],
    explicados: &mut HashSet<ObjectId>,
) -> R<Vec<ObjectId>> {
    let (vieja, nueva) = (lista(antes, viejo, clave)?, lista(despues, nuevo, clave)?);
    if nueva.len() < vieja.len() || vieja.iter().zip(nueva).any(|(a, b)| !iguales(a, b)) {
        return falla("Cambió lo que ya tenía el PDF.");
    }
    explicados.extend(viejo.get(clave).and_then(Object::as_reference));
    nueva[vieja.len()..]
        .iter()
        .map(|o| Ok(o.as_reference().map_err(|_| "El PDF tiene una anotación nueva sin identificar.")?))
        .collect()
}

/// Un campo de firma que no se ve ni ejecuta nada.
fn campo_invisible(antes: &Pdf, despues: &Pdf, id: ObjectId) -> R<()> {
    let campo = despues.doc.get_dictionary(id)?;
    let nombre = |clave: &[u8]| campo.get(clave).and_then(Object::as_name).unwrap_or_default();
    let area = lista(despues, campo, b"Rect")?.iter().map(|n| real(n).ok_or("Rect")).collect::<Result<Vec<_>, _>>()?;
    let [x1, y1, x2, y2] = area[..] else { return falla("Un campo de firma no dice dónde está.") };
    if antes.doc.objects.contains_key(&id)
        || nombre(b"FT") != b"Sig"
        || nombre(b"Subtype") != b"Widget"
        || (x1 != x2 && y1 != y2)
        || campo.iter().any(|(clave, _)| !DEL_CAMPO.contains(&clave.as_slice()))
    {
        return falla("El PDF tiene un campo nuevo que no es una firma invisible.");
    }
    Ok(())
}

/// Productor, fechas y metadatos: cada programa que guarda el PDF los actualiza.
fn datos_del_documento(antes: &Pdf, despues: &Pdf) -> R<Vec<ObjectId>> {
    let mut ids = Vec::new();
    if let Ok(id) = antes.doc.trailer.get(b"Info").and_then(Object::as_reference) {
        despues.doc.get_dictionary(id)?;
        ids.push(id);
    }
    if let Ok(id) = antes.doc.catalog()?.get(b"Metadata").and_then(Object::as_reference) {
        let datos = &despues.doc.get_object(id)?.as_stream()?.dict;
        if !datos.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"XML") {
            return falla("Cambiaron los metadatos del PDF.");
        }
        ids.push(id);
    }
    for clave in [&b"Extensions"[..], b"DSS", b"MarkInfo"] {
        ids.extend(antes.doc.catalog()?.get(clave).and_then(Object::as_reference));
    }
    ids.extend(datos_de_validacion(antes, despues)?);
    Ok(ids)
}

/// Las listas de certificados y de revocación que ya traía un PDF firmado. Se les puede sumar, pero no sacar ni cambiar.
fn datos_de_validacion(antes: &Pdf, despues: &Pdf) -> R<Vec<ObjectId>> {
    let mut ids = Vec::new();
    let dss = opcional(antes, antes.doc.catalog()?, b"DSS")?;
    for clave in [&b"Certs"[..], b"OCSPs", b"CRLs", b"VRI"] {
        let Ok(id) = dss.get(clave).and_then(Object::as_reference) else { continue };
        let sigue = match (antes.doc.get_object(id)?, despues.doc.get_object(id)?) {
            (Object::Array(a), Object::Array(b)) => a.iter().all(|x| b.iter().any(|y| iguales(x, y))),
            (Object::Dictionary(a), Object::Dictionary(b)) => {
                a.iter().all(|(clave, x)| b.get(clave).is_ok_and(|y| iguales(x, y)))
            }
            _ => false,
        };
        if !sigue {
            return falla("Cambiaron los datos de validación de una firma anterior.");
        }
        ids.push(id);
    }
    Ok(ids)
}

/// Los objetos del árbol de accesibilidad, sin salir hacia las páginas ni las anotaciones.
fn arbol(pdf: &Pdf, ids: &mut HashSet<ObjectId>) {
    let Ok(raiz) = pdf.doc.catalog().and_then(|c| c.get(b"StructTreeRoot")) else { return };
    let mut pendientes = vec![raiz];
    let mut vistos = HashSet::new();
    while let Some(objeto) = pendientes.pop() {
        match objeto {
            Object::Reference(id) => {
                let Ok(destino) = pdf.doc.get_object(*id) else { continue };
                if !vistos.insert(*id) {
                    continue;
                }
                let propio = match destino {
                    Object::Array(_) => true,
                    Object::Dictionary(d) => match d.get(b"Type").and_then(Object::as_name) {
                        Ok(tipo) => [&b"StructTreeRoot"[..], b"StructElem", b"Namespace"].contains(&tipo),
                        Err(_) => [&b"S"[..], b"Nums", b"Names", b"Kids"].iter().any(|c| d.has(c)),
                    },
                    _ => false,
                };
                if propio {
                    ids.insert(*id);
                    pendientes.push(destino);
                }
            }
            Object::Array(a) => pendientes.extend(a),
            Object::Dictionary(d) => {
                for clave in [&b"K"[..], b"ParentTree", b"IDTree", b"Nums", b"Names", b"Kids", b"Namespaces"] {
                    pendientes.extend(d.get(clave));
                }
            }
            _ => {}
        }
    }
}

/// Acrobat no reclama por la etiqueta que GAUDI le pone a su sello en los PDF accesibles, pero tiene que ser justo esa:
/// un /Form por cada campo nuevo, colgado del /Document que ya estaba.
fn etiquetas_nuevas(antes: &Pdf, despues: &Pdf, campos: &[ObjectId]) -> R<Vec<ObjectId>> {
    let Ok(raiz) = antes.doc.catalog()?.get(b"StructTreeRoot") else { return Ok(Vec::new()) };
    let (vieja, nueva) = (antes.resolver(raiz)?.as_dict()?, despues.resolver(raiz)?.as_dict()?);
    if iguales_salvo(vieja, nueva, &[]) {
        return Ok(Vec::new()); // Lo de adentro se compara con el resto de los objetos.
    }
    cambio_de_etiquetas(antes, despues, vieja, nueva, campos)
        .and_then(|mut ids| {
            ids.push(raiz.as_reference()?);
            Ok(ids)
        })
        .map_err(|e| format!("Cambió la estructura accesible del PDF. {e}").into())
}

fn cambio_de_etiquetas(
    antes: &Pdf,
    despues: &Pdf,
    vieja: &Dictionary,
    nueva: &Dictionary,
    campos: &[ObjectId],
) -> R<Vec<ObjectId>> {
    let exigir = |ok: bool, que: &str| if ok { Ok(()) } else { falla(que) };
    let creado = |id: ObjectId| !antes.doc.objects.contains_key(&id);
    exigir(iguales_salvo(vieja, nueva, &[b"ParentTree", b"ParentTreeNextKey"]), "La raíz es otra.")?;
    let [Object::Reference(padre)] = lista(antes, vieja, b"K")? else { return falla("Tiene más de una raíz.") };
    let (viejo, nuevo) = (antes.doc.get_dictionary(*padre)?, despues.doc.get_dictionary(*padre)?);
    exigir(iguales_salvo(viejo, nuevo, &[b"K"]) && viejo.get(b"S")?.as_name()? == b"Document", "No es un /Document.")?;
    let mut explicados = HashSet::from([*padre]);
    let elementos = agregados(antes, viejo, despues, nuevo, b"K", &mut explicados)?;
    let clave = vieja.get(b"ParentTreeNextKey")?.as_i64()?;
    let cantidad = i64::try_from(elementos.len())?;
    exigir(
        cantidad > 0 && nueva.get(b"ParentTreeNextKey")?.as_i64()? == clave + cantidad,
        "La cantidad de etiquetas no coincide.",
    )?;

    for (elemento, numero) in elementos.iter().zip(clave..) {
        let e = despues.doc.get_dictionary(*elemento)?;
        let marco = e.get(b"K")?.as_dict()?;
        let campo = marco.get(b"Obj")?.as_reference()?;
        let c = despues.doc.get_dictionary(campo)?;
        let nombre = |d: &Dictionary, clave: &[u8], valor: &[u8]| {
            d.get(clave).and_then(Object::as_name).is_ok_and(|n| n == valor)
        };
        let bien = creado(*elemento)
            && campos.contains(&campo)
            && c.get(b"StructParent")?.as_i64()? == numero
            && e.len() == 5
            && nombre(e, b"Type", b"StructElem")
            && nombre(e, b"S", b"Form")
            && e.get(b"P")?.as_reference()? == *padre
            && e.get(b"Pg")?.as_reference()? == c.get(b"P")?.as_reference()?
            && marco.len() == 2
            && nombre(marco, b"Type", b"OBJR");
        exigir(bien, "Una etiqueta nueva no es la de un sello.")?;
    }

    // El árbol que va de cada página o campo a su etiqueta: una lista de pares de número y destino.
    let (arbol, nuevo) = (
        antes.resolver(vieja.get(b"ParentTree")?)?.as_dict()?,
        despues.resolver(nueva.get(b"ParentTree")?)?.as_dict()?,
    );
    exigir(iguales_salvo(arbol, nuevo, &[b"Nums"]) && !arbol.has(b"Kids"), "El árbol de etiquetas es otro.")?;
    let (pares, nuevos) = (lista(antes, arbol, b"Nums")?, lista(despues, nuevo, b"Nums")?);
    exigir(pares.len() % 2 == 0 && nuevos.len() == pares.len() + 2 * elementos.len(), "Faltan o sobran etiquetas.")?;
    for (par, nuevo) in pares.chunks(2).zip(nuevos.chunks(2)) {
        exigir(iguales(&par[0], &nuevo[0]) && par[0].as_i64()? < clave, "Cambió el orden de las etiquetas.")?;
        if !iguales(&par[1], &nuevo[1]) {
            // GAUDI copia algunas listas del árbol a otro objeto, con el mismo contenido.
            let bien = creado(nuevo[1].as_reference()?)
                && matches!(antes.resolver(&par[1])?, Object::Array(_))
                && iguales(antes.resolver(&par[1])?, despues.resolver(&nuevo[1])?);
            exigir(bien, "Cambió una etiqueta que ya estaba.")?;
        }
    }
    for ((par, elemento), numero) in nuevos[pares.len()..].chunks(2).zip(&elementos).zip(clave..) {
        exigir(par[0].as_i64()? == numero && par[1].as_reference()? == *elemento, "Una etiqueta apunta a otro lado.")?;
    }
    explicados.extend(vieja.get(b"ParentTree")?.as_reference());
    explicados.extend(arbol.get(b"Nums")?.as_reference());
    Ok(explicados.into_iter().collect())
}
