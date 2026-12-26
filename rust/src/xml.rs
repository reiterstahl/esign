//! Forma canónica del XML (C14N 1.0), sobre la que se calculan las firmas de Office.

use crate::{R, falla};
use roxmltree::{Document, Node, NodeType};
use std::collections::BTreeMap;

/// Alcanza de sobra para lo que trae una firma, y evita agotar la pila con un archivo mal hecho.
const PROFUNDIDAD: usize = 200;

/// Sin DTD, así que no hay entidades propias ni externas.
pub fn leer(texto: &str) -> R<Document<'_>> {
    let doc = Document::parse(texto)?;
    // Las herramientas de lectura recorren el árbol en forma recursiva.
    if doc.descendants().any(|n| n.ancestors().nth(PROFUNDIDAD).is_some()) {
        return falla("El XML tiene demasiados niveles.");
    }
    Ok(doc)
}

/// El texto de un archivo XML. Las partes de Office van en UTF-8 y pueden empezar con una marca.
pub fn decodificar(datos: &[u8]) -> R<&str> {
    Ok(std::str::from_utf8(datos.strip_prefix(b"\xef\xbb\xbf").unwrap_or(datos))?)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Canonica<'a> {
    Inclusiva,
    /// Solo declara los espacios de nombres que se usan, más los de esta lista.
    Exclusiva(&'a [&'a str]),
}

impl Canonica<'_> {
    pub fn aplicar(self, nodo: Node, comentarios: bool) -> Vec<u8> {
        let mut e = Escritor { modo: self, comentarios, salida: String::new() };
        if nodo.is_root() {
            // Lo que rodea al elemento principal va separado con saltos de línea.
            let raiz = nodo.document().root_element();
            for hijo in nodo.children() {
                let antes = e.salida.len();
                e.nodo(hijo, &BTreeMap::new(), false);
                if hijo.is_element() || e.salida.len() == antes {
                    continue;
                }
                if hijo.range().start < raiz.range().start {
                    e.salida.push('\n');
                } else {
                    e.salida.insert(antes, '\n');
                }
            }
        } else {
            e.nodo(nodo, &BTreeMap::new(), true);
        }
        e.salida.into_bytes()
    }
}

struct Escritor<'m> {
    modo: Canonica<'m>,
    comentarios: bool,
    salida: String,
}

impl Escritor<'_> {
    /// `escritos` son los espacios de nombres ya declarados en lo que lleva escrito, por prefijo.
    fn nodo<'a>(&mut self, n: Node<'a, '_>, escritos: &BTreeMap<&'a str, &'a str>, cima: bool) {
        match n.node_type() {
            NodeType::Element => self.elemento(n, escritos, cima),
            NodeType::Text => escapar(&mut self.salida, n.text().unwrap_or_default(), false),
            NodeType::Comment if self.comentarios => {
                self.salida.push_str(&format!("<!--{}-->", n.text().unwrap_or_default()));
            }
            NodeType::PI => {
                let pi = n.pi().expect("es una instrucción");
                let valor = pi.value.map(|v| format!(" {v}")).unwrap_or_default();
                self.salida.push_str(&format!("<?{}{valor}?>", pi.target));
            }
            _ => {}
        }
    }

    fn elemento<'a>(&mut self, n: Node<'a, '_>, escritos: &BTreeMap<&'a str, &'a str>, cima: bool) {
        // El lector resuelve los prefijos y no los conserva: se toman del texto original.
        let texto = n.document().input_text();
        let nombre = &texto[n.range().start + 1..];
        let nombre = &nombre[..nombre.find(|c: char| c.is_whitespace() || "/>".contains(c)).unwrap_or(nombre.len())];
        let mut atributos: Vec<(&str, &str, &str, &str)> = n
            .attributes()
            .map(|a| (a.namespace().unwrap_or(""), a.name(), &texto[a.range_qname()], a.value()))
            .collect();
        if cima && self.modo == Canonica::Inclusiva {
            // Un fragmento conserva los xml:lang, xml:space y demás que heredaba.
            const XML: &str = "http://www.w3.org/XML/1998/namespace";
            for a in n.ancestors().skip(1).flat_map(|p| p.attributes()).filter(|a| a.namespace() == Some(XML)) {
                if !atributos.iter().any(|(e, nombre, ..)| *e == XML && *nombre == a.name()) {
                    atributos.push((XML, a.name(), &texto[a.range_qname()], a.value()));
                }
            }
        }
        atributos.sort_unstable();

        let vigentes: BTreeMap<&str, &str> =
            n.namespaces().map(|e| (e.name().unwrap_or(""), e.uri())).filter(|(p, _)| *p != "xml").collect();
        let prefijo = |nombre: &'a str| nombre.split_once(':').map_or("", |(p, _)| p);
        let usados: Vec<&str> = std::iter::once(prefijo(nombre))
            .chain(atributos.iter().map(|a| prefijo(a.2)).filter(|p| !p.is_empty()))
            .collect();
        let mut escritos = escritos.clone();
        let mut declarar = Vec::new();
        for (p, uri) in std::iter::once((&"", &"")).chain(&vigentes) {
            let uri = if p.is_empty() { vigentes.get("").unwrap_or(uri) } else { uri };
            let toca = match self.modo {
                Canonica::Inclusiva => true,
                Canonica::Exclusiva(lista) => usados.contains(p) || lista.contains(p),
            };
            // `xmlns=""` solo hace falta para anular uno anterior.
            if toca && escritos.get(p).copied().unwrap_or(if p.is_empty() { "" } else { "\0" }) != *uri {
                escritos.insert(p, uri);
                declarar.push((*p, *uri));
            }
        }

        self.salida.push('<');
        self.salida.push_str(nombre);
        for (p, uri) in declarar {
            self.salida.push_str(if p.is_empty() { " xmlns" } else { " xmlns:" });
            self.salida.push_str(p);
            self.salida.push_str("=\"");
            escapar(&mut self.salida, uri, true);
            self.salida.push('"');
        }
        for (_, _, nombre, valor) in atributos {
            self.salida.push_str(&format!(" {nombre}=\""));
            escapar(&mut self.salida, valor, true);
            self.salida.push('"');
        }
        self.salida.push('>');
        for hijo in n.children() {
            self.nodo(hijo, &escritos, false);
        }
        self.salida.push_str(&format!("</{nombre}>"));
    }
}

pub fn escapar(salida: &mut String, texto: &str, atributo: bool) {
    for c in texto.chars() {
        match c {
            '&' => salida.push_str("&amp;"),
            '<' => salida.push_str("&lt;"),
            '>' if !atributo => salida.push_str("&gt;"),
            '"' if atributo => salida.push_str("&quot;"),
            '\t' if atributo => salida.push_str("&#x9;"),
            '\n' if atributo => salida.push_str("&#xA;"),
            '\r' => salida.push_str("&#xD;"),
            c => salida.push(c),
        }
    }
}
