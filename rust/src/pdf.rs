//! Lee un PDF y le agrega revisiones sin tocar los bytes que ya tiene.

use crate::{R, falla};
use lopdf::xref::XrefType;
use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;

pub struct Pdf {
    pub bytes: Vec<u8>,
    pub doc: Document,
}

/// Un objeto nuevo o una versión nueva de uno existente, ya serializado.
pub struct Cambio {
    pub numero: u32,
    pub generacion: u16,
    pub cuerpo: Vec<u8>,
}

impl Pdf {
    pub fn abrir(bytes: Vec<u8>) -> R<Self> {
        let doc = Document::load_mem_with_options(&bytes, LoadOptions { strict: true, ..Default::default() })?;
        if doc.is_encrypted() || doc.was_encrypted() {
            return falla("El PDF está protegido o cifrado. Guardá una copia sin protección para poder firmarla.");
        }
        Ok(Self { bytes, doc })
    }

    /// Acrobat repara los huecos al abrir y después da por alterada la firma (eSign 1.3.8).
    pub fn tiene_huecos(&self) -> bool {
        let tabla = &self.doc.reference_table;
        (1..self.siguiente()).any(|n| !tabla.entries.contains_key(&n))
    }

    pub fn siguiente(&self) -> u32 {
        // /Size manda: puede haber números reservados por encima del último objeto.
        let declarado = self.doc.trailer.get(b"Size").and_then(Object::as_i64).unwrap_or(0);
        self.doc.reference_table.max_id().saturating_add(1).max(u32::try_from(declarado).unwrap_or(0))
    }

    pub fn resolver<'a>(&'a self, objeto: &'a Object) -> R<&'a Object> {
        Ok(self.doc.dereference(objeto)?.1)
    }

    pub fn raiz(&self) -> R<ObjectId> {
        Ok(self.doc.trailer.get(b"Root")?.as_reference()?)
    }

    /// Copia completa en una sola revisión, con los objetos en uso numerados sin saltos.
    ///
    /// Algunos programas dejan huecos en la tabla. Acrobat los repara al abrir y, cuando compara lo que se agregó
    /// después de la firma, toma su propia reparación por un cambio: «Document has been altered or corrupted».
    pub fn reescribir(&self) -> R<Vec<u8>> {
        let mut numeros: HashMap<ObjectId, u32> = HashMap::new();
        let mut orden: Vec<ObjectId> = Vec::new();
        let mut pie = Dictionary::new();
        for clave in ["Root", "Info", "ID"] {
            if let Ok(valor) = self.doc.trailer.get(clave.as_bytes()) {
                pie.set(clave, valor.clone());
            }
        }
        let mut pie = Object::Dictionary(pie);
        let mut visitar = |objeto: &mut Object, orden: &mut Vec<ObjectId>| {
            cada_referencia(objeto, &mut |o| {
                let Ok(id) = o.as_reference() else { return };
                if !self.doc.objects.contains_key(&id) {
                    *o = Object::Null; // Según la norma, apuntar a un objeto que no existe es apuntar a null.
                    return;
                }
                let numero = *numeros.entry(id).or_insert_with(|| {
                    orden.push(id);
                    orden.len() as u32
                });
                *o = Object::Reference((numero, 0));
            });
        };
        visitar(&mut pie, &mut orden);
        let mut objetos = Vec::new();
        let mut siguiente = 0;
        while let Some(id) = orden.get(siguiente) {
            let mut objeto = self.doc.objects[id].clone();
            if let Object::Stream(s) = &mut objeto {
                s.dict.remove(b"Length"); // Se vuelve a escribir con el flujo.
            }
            visitar(&mut objeto, &mut orden);
            siguiente += 1;
            objetos.push(Cambio { numero: siguiente as u32, generacion: 0, cuerpo: serializar(&objeto) });
        }
        let mut salida = nuevo(objetos, pie.as_dict()?.clone())?;
        if self.doc.version.starts_with('2') {
            salida[..8].copy_from_slice(b"%PDF-2.0");
        }
        Ok(salida)
    }

    /// Agrega una revisión al final, con el mismo tipo de tabla que usa el archivo.
    fn agregar(&self, mut cambios: Vec<Cambio>, info: Option<ObjectId>) -> R<Vec<u8>> {
        let mut salida = self.bytes.clone();
        if !salida.ends_with(b"\n") {
            salida.push(b'\n');
        }
        cambios.sort_by_key(|c| c.numero);
        let mut entradas = Vec::new();
        for c in &cambios {
            entradas.push((c.numero, c.generacion, salida.len()));
            writeln!(salida, "{} {} obj", c.numero, c.generacion)?;
            salida.extend_from_slice(&c.cuerpo);
            salida.extend_from_slice(b"\nendobj\n");
        }
        let por_flujo = matches!(self.doc.reference_table.cross_reference_type, XrefType::CrossReferenceStream);
        let inicio = salida.len();
        let ultimo = cambios.last().map_or(0, |c| c.numero + 1);
        let mut tamano = self.siguiente().max(ultimo);
        if por_flujo {
            entradas.push((tamano, 0, inicio));
            tamano += 1;
        }

        let mut pie = Dictionary::new();
        pie.set("Size", i64::from(tamano));
        pie.set("Prev", i64::try_from(self.doc.xref_start)?);
        for clave in ["Root", "Info"] {
            if let Ok(valor) = self.doc.trailer.get(clave.as_bytes()) {
                pie.set(clave, valor.clone());
            }
        }
        if let Some(id) = info {
            pie.set("Info", Object::Reference(id));
        }
        let mut nuevo = [0; 16];
        getrandom::fill(&mut nuevo).map_err(|e| e.to_string())?;
        let nuevo = Object::string_literal(nuevo.to_vec());
        let original =
            self.doc.trailer.get(b"ID").ok().and_then(|id| self.resolver(id).ok()?.as_array().ok()?.first().cloned());
        pie.set("ID", vec![original.unwrap_or_else(|| nuevo.clone()), nuevo]);

        // Tramos de números seguidos.
        let mut tramos: Vec<Vec<(u32, u16, usize)>> = Vec::new();
        for e in entradas {
            match tramos.last_mut() {
                Some(t) if t[t.len() - 1].0 + 1 == e.0 => t.push(e),
                _ => tramos.push(vec![e]),
            }
        }
        if por_flujo {
            let (mut indice, mut datos) = (Vec::new(), Vec::new());
            for t in &tramos {
                indice.push(Object::from(i64::from(t[0].0)));
                indice.push(Object::from(i64::try_from(t.len())?));
                for (_, generacion, posicion) in t {
                    datos.push(1);
                    datos.extend_from_slice(&u32::try_from(*posicion)?.to_be_bytes());
                    datos.extend_from_slice(&generacion.to_be_bytes());
                }
            }
            pie.set("Type", Object::Name(b"XRef".to_vec()));
            pie.set("W", vec![Object::from(1), Object::from(4), Object::from(2)]);
            pie.set("Index", indice);
            writeln!(salida, "{} 0 obj", tamano - 1)?;
            salida.extend_from_slice(&flujo(pie, &datos));
            salida.extend_from_slice(b"\nendobj\n");
        } else {
            salida.extend_from_slice(b"xref\n");
            for t in &tramos {
                writeln!(salida, "{} {}", t[0].0, t.len())?;
                for (_, generacion, posicion) in t {
                    writeln!(salida, "{posicion:010} {generacion:05} n ")?;
                }
            }
            salida.extend_from_slice(b"trailer\n");
            escribir(&mut salida, &Object::Dictionary(pie));
            salida.push(b'\n');
        }
        writeln!(salida, "startxref\n{inicio}\n%%EOF")?;
        Ok(salida)
    }
}

fn cada_referencia(objeto: &mut Object, f: &mut impl FnMut(&mut Object)) {
    match objeto {
        Object::Reference(_) => f(objeto),
        Object::Array(a) => a.iter_mut().for_each(|o| cada_referencia(o, f)),
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, o)| cada_referencia(o, f)),
        Object::Stream(s) => s.dict.iter_mut().for_each(|(_, o)| cada_referencia(o, f)),
        _ => {}
    }
}

/// Los cambios de una revisión nueva, antes de escribirla.
pub struct Edicion<'a> {
    pub pdf: &'a Pdf,
    editados: BTreeMap<ObjectId, Object>,
    nuevos: Vec<Cambio>,
    siguiente: u32,
    info: Option<ObjectId>,
}

impl<'a> Edicion<'a> {
    pub fn nueva(pdf: &'a Pdf) -> Self {
        Self { pdf, editados: BTreeMap::new(), nuevos: Vec::new(), siguiente: pdf.siguiente(), info: None }
    }

    /// Un número para un objeto que se escribe después con `poner`.
    pub fn reservar(&mut self) -> u32 {
        self.siguiente += 1;
        self.siguiente - 1
    }

    pub fn poner(&mut self, numero: u32, cuerpo: Vec<u8>) {
        self.nuevos.push(Cambio { numero, generacion: 0, cuerpo });
    }

    pub fn agregar(&mut self, cuerpo: Vec<u8>) -> Object {
        let numero = self.reservar();
        self.poner(numero, cuerpo);
        Object::Reference((numero, 0))
    }

    /// Objetos ya numerados desde `self.siguiente`, como los de un aviso. Devuelve la referencia al primero.
    pub fn agregar_varios(&mut self, armar: impl FnOnce(u32) -> R<Vec<Cambio>>) -> R<Object> {
        let primero = self.siguiente;
        let cambios = armar(primero)?;
        self.siguiente += u32::try_from(cambios.len())?;
        self.nuevos.extend(cambios);
        Ok(Object::Reference((primero, 0)))
    }

    /// La lista de datos del documento (/Info), para un PDF que no la trae.
    pub fn crear_info(&mut self) -> ObjectId {
        let id = (self.reservar(), 0);
        self.editados.insert(id, Dictionary::new().into());
        self.info = Some(id);
        id
    }

    pub fn objeto(&mut self, id: ObjectId) -> R<&mut Object> {
        if !self.editados.contains_key(&id) {
            self.editados.insert(id, self.pdf.doc.get_object(id)?.clone());
        }
        Ok(self.editados.get_mut(&id).expect("recién agregado"))
    }

    /// El diccionario, para cambiarlo en la revisión nueva.
    pub fn dicc(&mut self, id: ObjectId) -> R<&mut Dictionary> {
        Ok(self.objeto(id)?.as_dict_mut()?)
    }

    /// Aplica un cambio al valor de una clave, esté escrito ahí mismo o en otro objeto. Si falta, parte de `vacio`.
    pub fn cambiar(
        &mut self,
        id: ObjectId,
        clave: &str,
        vacio: Object,
        cambio: impl FnOnce(&mut Object) -> R<()>,
    ) -> R<()> {
        let valor = self.dicc(id)?.get(clave.as_bytes()).cloned();
        match valor {
            Ok(Object::Reference(otro)) if self.pdf.doc.objects.contains_key(&otro) => cambio(self.objeto(otro)?),
            valor => {
                let mut valor = valor.ok().filter(|v| v.as_reference().is_err()).unwrap_or(vacio);
                cambio(&mut valor)?;
                self.dicc(id)?.set(clave, valor);
                Ok(())
            }
        }
    }

    pub fn terminar(self) -> R<Vec<u8>> {
        let mut cambios = self.nuevos;
        cambios.extend(self.editados.iter().map(|(id, o)| Cambio {
            numero: id.0,
            generacion: id.1,
            cuerpo: serializar(o),
        }));
        self.pdf.agregar(cambios, self.info)
    }
}

pub fn real(objeto: &Object) -> Option<f64> {
    match objeto {
        Object::Integer(n) => Some(*n as f64),
        Object::Real(n) => Some(*n),
        _ => None,
    }
}

/// Una cadena de texto: ASCII tal cual, y lo demás en UTF-16.
pub fn texto(t: &str) -> Object {
    if t.is_ascii() {
        return Object::string_literal(t);
    }
    let bytes: Vec<u8> = [0xfeff].into_iter().chain(t.encode_utf16()).flat_map(u16::to_be_bytes).collect();
    Object::string_literal(bytes)
}

/// Un PDF completo en una sola revisión. Los objetos se numeran desde 1 y sin saltos; `pie` lleva al menos /Root.
pub fn nuevo(mut objetos: Vec<Cambio>, mut pie: Dictionary) -> R<Vec<u8>> {
    objetos.sort_by_key(|o| o.numero);
    if objetos.iter().zip(1..).any(|(o, n)| o.numero != n) {
        return falla("La numeración del PDF tiene saltos.");
    }
    let mut salida = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut tabla = format!("xref\n0 {}\n0000000000 65535 f \n", objetos.len() + 1);
    for o in &objetos {
        tabla.push_str(&format!("{:010} 00000 n \n", salida.len()));
        writeln!(salida, "{} 0 obj", o.numero)?;
        salida.extend_from_slice(&o.cuerpo);
        salida.extend_from_slice(b"\nendobj\n");
    }
    let inicio = salida.len();
    salida.extend_from_slice(tabla.as_bytes());
    salida.extend_from_slice(b"trailer\n");
    pie.set("Size", i64::try_from(objetos.len() + 1)?);
    escribir(&mut salida, &Object::Dictionary(pie));
    writeln!(salida, "\nstartxref\n{inicio}\n%%EOF")?;
    Ok(salida)
}

pub fn serializar(objeto: &Object) -> Vec<u8> {
    let mut v = Vec::new();
    escribir(&mut v, objeto);
    v
}

pub fn flujo(mut dicc: Dictionary, datos: &[u8]) -> Vec<u8> {
    dicc.set("Length", datos.len() as i64);
    let mut v = serializar(&Object::Dictionary(dicc));
    v.extend_from_slice(b"\nstream\n");
    v.extend_from_slice(datos);
    v.extend_from_slice(b"\nendstream");
    v
}

fn nombre(v: &mut Vec<u8>, texto: &[u8]) {
    v.push(b'/');
    for &b in texto {
        if b.is_ascii_graphic() && !b"#/()<>[]{}%".contains(&b) {
            v.push(b);
        } else {
            v.extend_from_slice(format!("#{b:02X}").as_bytes());
        }
    }
}

pub fn hexadecimal(datos: &[u8]) -> String {
    datos.iter().map(|b| format!("{b:02x}")).collect()
}

fn escribir(v: &mut Vec<u8>, objeto: &Object) {
    match objeto {
        Object::Null => v.extend_from_slice(b"null"),
        Object::Boolean(b) => v.extend_from_slice(b.to_string().as_bytes()),
        Object::Integer(n) => v.extend_from_slice(n.to_string().as_bytes()),
        Object::Real(n) => v.extend_from_slice(n.to_string().as_bytes()),
        Object::Name(n) => nombre(v, n),
        Object::String(s, _) => {
            v.push(b'<');
            v.extend_from_slice(hexadecimal(s).as_bytes());
            v.push(b'>');
        }
        Object::Array(a) => {
            v.push(b'[');
            for (i, o) in a.iter().enumerate() {
                if i > 0 {
                    v.push(b' ');
                }
                escribir(v, o);
            }
            v.push(b']');
        }
        Object::Dictionary(d) => {
            v.extend_from_slice(b"<<");
            for (clave, valor) in d.iter() {
                nombre(v, clave);
                v.push(b' ');
                escribir(v, valor);
                v.push(b' ');
            }
            v.extend_from_slice(b">>");
        }
        Object::Stream(s) => v.extend_from_slice(&flujo(s.dict.clone(), &s.content)),
        Object::Reference((n, g)) => v.extend_from_slice(format!("{n} {g} R").as_bytes()),
    }
}
