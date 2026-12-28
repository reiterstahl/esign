//! Lee un PDF y le agrega revisiones sin tocar los bytes que ya tiene.

use crate::{R, falla};
use lopdf::encryption::encrypt_object;
use lopdf::xref::{XrefEntry, XrefType};
use lopdf::{Dictionary, Document, EncryptionState, Error, LoadOptions, Object, ObjectId, Permissions, Stream};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;

pub struct Pdf {
    pub bytes: Vec<u8>,
    pub doc: Document,
    cifrado: Option<Cifrado>,
}

/// Con qué se cifra lo que se agrega a un PDF con contraseña. Al abrirlo, `doc` queda descifrado.
struct Cifrado {
    clave: String,
    estado: EncryptionState,
    /// Dónde está el diccionario /Encrypt.
    id: ObjectId,
}

impl Cifrado {
    fn cifrar(&self, c: &mut Cambio) -> R<()> {
        Ok(encrypt_object(&self.estado, (c.numero, c.generacion), &mut c.cuerpo)?)
    }
}

/// Un objeto nuevo o una versión nueva de uno existente.
pub struct Cambio {
    pub numero: u32,
    pub generacion: u16,
    pub cuerpo: Object,
}

impl Pdf {
    pub fn abrir(bytes: Vec<u8>) -> R<Self> {
        Self::abrir_con(bytes, None)
    }

    /// Con la contraseña, lo que se agregue queda cifrado igual que el resto. Puede ser la de abrirlo o la de permisos,
    /// o estar vacía si el PDF se abre sin escribir ninguna. Sin contraseña, un PDF cifrado se rechaza.
    pub fn abrir_con(bytes: Vec<u8>, clave: Option<&str>) -> R<Self> {
        const CIFRADO: &str = "El PDF está protegido o cifrado. Guardá una copia sin protección para poder firmarla.";
        let leer = |clave: Option<&str>| {
            let opciones = LoadOptions { strict: true, password: clave.map(String::from), ..Default::default() };
            Document::load_mem_with_options(&bytes, opciones)
        };
        let mut doc = match leer(clave) {
            // Si el cifrado está escrito en el mismo pie, la biblioteca no lo reconoce y culpa a la contraseña.
            Err(Error::InvalidPassword) if leer(None).is_ok_and(|d| d.trailer.has(b"Encrypt") && !d.is_encrypted()) => {
                return falla(CIFRADO);
            }
            Err(Error::InvalidPassword) => return falla("La contraseña del PDF no es correcta."),
            doc => doc?,
        };
        let cifrado = match (doc.encryption_state.take(), clave) {
            (None, _) if !doc.trailer.has(b"Encrypt") => None,
            (Some(estado), Some(clave)) => {
                let id = estado.encrypt_object_id().ok_or("No se encontró /Encrypt.")?;
                // Al descifrar, saltea en silencio los objetos que no pudo leer.
                let falta = doc.reference_table.entries.iter().find(|(n, e)| match e {
                    XrefEntry::Normal { generation, .. } => {
                        **n != id.0 && !doc.objects.contains_key(&(**n, *generation))
                    }
                    XrefEntry::Compressed { .. } => !doc.objects.contains_key(&(**n, 0)),
                    _ => false,
                });
                if let Some((n, _)) = falta {
                    return falla(format!("No se pudo leer el objeto {n} del PDF cifrado."));
                }
                Some(Cifrado { clave: clave.into(), estado, id })
            }
            _ => return falla(CIFRADO),
        };
        Ok(Self { bytes, doc, cifrado })
    }

    pub fn esta_cifrado(&self) -> bool {
        self.cifrado.is_some()
    }

    /// Agregar una firma es crear un campo de formulario: hacen falta los dos permisos, o la contraseña de quien lo
    /// protegió (ISO 32000-1, tabla 22).
    pub fn permite_firmar(&self) -> R<bool> {
        let Some(c) = &self.cifrado else { return Ok(true) };
        if c.estado.permissions().contains(Permissions::MODIFIABLE | Permissions::ANNOTABLE) {
            return Ok(true);
        }
        let mut sin_abrir = Document::new();
        sin_abrir.objects.insert(c.id, c.estado.encode()?.into());
        sin_abrir.trailer.set("Encrypt", Object::Reference(c.id));
        if let Ok(id) = self.doc.trailer.get(b"ID") {
            sin_abrir.trailer.set("ID", self.resolver(id)?.clone());
        }
        // Una contraseña vacía no demuestra nada: es lo que queda cuando no se puso ninguna.
        Ok(!c.clave.is_empty() && sin_abrir.authenticate_owner_password(&c.clave).is_ok())
    }

    /// El diccionario de cifrado, tal como está en el archivo.
    fn dicc_de_cifrado(&self, id: ObjectId) -> R<Dictionary> {
        match self.doc.reference_table.get(id.0) {
            Some(XrefEntry::Normal { offset, .. }) => {
                diccionario(self.bytes.get(*offset as usize..).unwrap_or_default())
            }
            _ => falla("No se encontró /Encrypt."),
        }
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
            objetos.push(Cambio { numero: siguiente as u32, generacion: 0, cuerpo: objeto });
        }
        let mut pie = pie.as_dict()?.clone();
        if let Some(c) = &self.cifrado {
            // La clave de cada objeto depende de su número, que acaba de cambiar.
            objetos.iter_mut().try_for_each(|o| c.cifrar(o))?;
            let numero = objetos.len() as u32 + 1;
            objetos.push(Cambio { numero, generacion: 0, cuerpo: self.dicc_de_cifrado(c.id)?.into() });
            pie.set("Encrypt", Object::Reference((numero, 0)));
        }
        let mut salida = nuevo(objetos, pie)?;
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
            escribir(&mut salida, &c.cuerpo);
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
        if let Some(c) = &self.cifrado {
            pie.set("Encrypt", Object::Reference(c.id));
        }
        // La clave de un PDF cifrado depende del primer /ID: si no lo tiene, agregarlo la cambiaría.
        if original.is_some() || self.cifrado.is_none() {
            pie.set("ID", vec![original.unwrap_or_else(|| nuevo.clone()), nuevo]);
        }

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
            escribir(&mut salida, &flujo(pie, datos));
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

    pub fn poner(&mut self, numero: u32, cuerpo: impl Into<Object>) {
        self.nuevos.push(Cambio { numero, generacion: 0, cuerpo: cuerpo.into() });
    }

    pub fn agregar(&mut self, cuerpo: impl Into<Object>) -> Object {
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
        cambios.extend(self.editados.into_iter().map(|(id, cuerpo)| Cambio { numero: id.0, generacion: id.1, cuerpo }));
        if let Some(c) = &self.pdf.cifrado {
            cambios.iter_mut().try_for_each(|o| c.cifrar(o))?;
        }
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
        escribir(&mut salida, &o.cuerpo);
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

pub fn flujo(dicc: Dictionary, datos: impl Into<Vec<u8>>) -> Object {
    Stream::new(dicc, datos.into()).into()
}

/// El primer diccionario escrito en `bytes`, sin referencias a otros objetos. Lo lee la biblioteca, en un PDF aparte.
fn diccionario(bytes: &[u8]) -> R<Dictionary> {
    let desde = bytes.windows(2).position(|v| v == b"<<").ok_or("Falta un diccionario.")?;
    let (mut nivel, mut i) = (0, desde);
    loop {
        match bytes.get(i..).unwrap_or_default() {
            [b'<', b'<', ..] => (nivel, i) = (nivel + 1, i + 2),
            [b'>', b'>', ..] => (nivel, i) = (nivel - 1, i + 2),
            [b'(', ..] => {
                // Los paréntesis de adentro van de a pares, o con una barra delante.
                let mut abiertos = 0;
                loop {
                    match bytes.get(i) {
                        Some(b'\\') => i += 1,
                        Some(b'(') => abiertos += 1,
                        Some(b')') => abiertos -= 1,
                        Some(_) => {}
                        None => return falla("Un texto no termina."),
                    }
                    i += 1;
                    if abiertos == 0 {
                        break;
                    }
                }
            }
            [_, ..] => i += 1,
            [] => return falla("Un diccionario no termina."),
        }
        if nivel == 0 {
            break;
        }
    }
    let mut solo = b"%PDF-1.7\n1 0 obj\n".to_vec();
    solo.extend_from_slice(&bytes[desde..i]);
    solo.extend_from_slice(b"\nendobj\n");
    let tabla = solo.len();
    write!(solo, "xref\n0 2\n0000000000 65535 f \n0000000009 00000 n \n")?;
    write!(solo, "trailer\n<</Size 2 /Root 1 0 R>>\nstartxref\n{tabla}\n%%EOF")?;
    let mut leido = Document::load_mem_with_options(&solo, LoadOptions { strict: true, ..Default::default() })?;
    let mut objeto = leido.objects.remove(&(1, 0)).ok_or("Falta un diccionario.")?;
    let mut referencias = 0;
    cada_referencia(&mut objeto, &mut |_| referencias += 1);
    if referencias > 0 {
        return falla("El diccionario de cifrado está repartido en varios objetos.");
    }
    Ok(objeto.as_dict()?.clone())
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
        Object::Stream(s) => {
            let mut dicc = s.dict.clone();
            dicc.set("Length", s.content.len() as i64);
            escribir(v, &Object::Dictionary(dicc));
            v.extend_from_slice(b"\nstream\n");
            v.extend_from_slice(&s.content);
            v.extend_from_slice(b"\nendstream");
        }
        Object::Reference((n, g)) => v.extend_from_slice(format!("{n} {g} R").as_bytes()),
    }
}
