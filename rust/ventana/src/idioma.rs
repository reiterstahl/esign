//! eSign en español o en inglés.
//!
//! El programa piensa en español: los mensajes se arman, se guardan y se comparan así, y recién se traducen al mostrarlos.
//! El inglés está en un solo catálogo, `idiomas/en/LC_MESSAGES/esign.po`. Slint saca de ahí los textos `@tr` de la interfaz,
//! y este módulo, los que arma Rust. Lo que se estampa en el documento va siempre en español.

use crate::guardado::Preferencias;
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

const CATALOGO: &str = include_str!("../idiomas/en/LC_MESSAGES/esign.po");
static INGLES: AtomicBool = AtomicBool::new(false);

/// Lo que eligió la persona en «Acerca de eSign».
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Idioma {
    /// El del sistema: español si está en español, y si no, inglés.
    #[default]
    Sistema,
    Espanol,
    Ingles,
}

impl Idioma {
    pub const TODOS: [Self; 3] = [Self::Sistema, Self::Espanol, Self::Ingles];

    pub fn leer(codigo: Option<&str>) -> Self {
        match codigo {
            Some("es") => Self::Espanol,
            Some("en") => Self::Ingles,
            _ => Self::Sistema,
        }
    }

    pub fn codigo(self) -> Option<&'static str> {
        match self {
            Self::Sistema => None,
            Self::Espanol => Some("es"),
            Self::Ingles => Some("en"),
        }
    }

    fn es_ingles(self) -> bool {
        match self {
            Self::Sistema => {
                let sistema = crate::mundo::idioma().or_else(sys_locale::get_locale);
                sistema.is_some_and(|l| !l.to_lowercase().starts_with("es"))
            }
            otro => otro == Self::Ingles,
        }
    }
}

/// Antes de la ventana, porque también hay avisos sin ella.
pub fn iniciar(carpeta: &Path) {
    INGLES.store(Preferencias::cargar(carpeta).idioma.es_ingles(), Ordering::Relaxed);
}

/// Con la ventana ya creada. La interfaz cambia en el momento; lo que puso Rust se vuelve a mostrar aparte.
pub fn poner(idioma: Idioma) {
    INGLES.store(idioma.es_ingles(), Ordering::Relaxed);
    let elegido = slint::select_bundled_translation(if en_ingles() { "en" } else { "" });
    debug_assert!(elegido.is_ok(), "{elegido:?}");
}

pub fn en_ingles() -> bool {
    INGLES.load(Ordering::Relaxed)
}

/// El texto en el idioma de la persona. Si no está en el catálogo, queda como vino: puede ser un mensaje del sistema.
pub fn t(texto: &str) -> String {
    if en_ingles() { catalogo().traducir(texto) } else { texto.into() }
}

fn catalogo() -> &'static Catalogo {
    static LEIDO: OnceLock<Catalogo> = OnceLock::new();
    LEIDO.get_or_init(|| Catalogo::leer(CATALOGO))
}

/// Un texto con huecos, como «Tarjeta conectada: {}».
struct Plantilla {
    partes: Vec<&'static str>,
    traduccion: &'static str,
    letras: usize,
}

struct Catalogo {
    textos: HashMap<&'static str, &'static str>,
    /// Primero las que dicen más, que son las más seguras.
    plantillas: Vec<Plantilla>,
}

/// Con menos letras, una plantilla podría coincidir por casualidad con el nombre de un archivo. Para lo que va en un hueco no
/// se usan, y en lo demás tienen que ser cuentas o fechas: «2 de 3 · contrato.pdf».
const LETRAS_SEGURAS: usize = 10;

impl Catalogo {
    fn leer(po: &'static str) -> Self {
        let textos: HashMap<_, _> = entradas(po).into_iter().map(|(a, b)| (&*a.leak(), &*b.leak())).collect();
        let plantilla = |(texto, traduccion): (&&'static str, &&'static str)| Plantilla {
            partes: texto.split("{}").collect(),
            traduccion,
            letras: texto.chars().filter(|c| c.is_alphabetic()).count(),
        };
        let mut plantillas: Vec<_> = textos.iter().filter(|(t, _)| t.contains("{}")).map(plantilla).collect();
        plantillas.sort_by_key(|p| (std::cmp::Reverse(p.letras), p.partes.clone()));
        Self { textos, plantillas }
    }

    fn traducir(&self, texto: &str) -> String {
        self.buscar(texto, 0).unwrap_or_else(|| {
            // «contrato.pdf: No se pudo leer el archivo.»
            let partes =
                texto.split_once(": ").and_then(|(que, error)| Some((que, self.buscar(error, LETRAS_SEGURAS)?)));
            partes.map_or_else(|| texto.into(), |(que, error)| format!("{que}: {error}"))
        })
    }

    fn buscar(&self, texto: &str, letras: usize) -> Option<String> {
        self.entero(texto, letras).or_else(|| {
            // Dos mensajes seguidos. Si el segundo es de otro programa, queda como vino.
            texto.match_indices(". ").find_map(|(i, _)| {
                let (uno, otro) = (self.entero(&texto[..=i], letras)?, &texto[i + 2..]);
                Some(format!("{uno} {}", self.buscar(otro, letras).as_deref().unwrap_or(otro)))
            })
        })
    }

    fn entero(&self, texto: &str, letras: usize) -> Option<String> {
        if let Some(t) = self.textos.get(texto) {
            return Some(t.to_string());
        }
        self.plantillas.iter().take_while(|p| p.letras >= letras).find_map(|p| {
            // Lo que va en un hueco puede ser otro mensaje.
            let huecos = p.huecos(texto)?;
            let huecos: Vec<_> =
                huecos.iter().map(|h| self.buscar(h, LETRAS_SEGURAS).unwrap_or_else(|| h.to_string())).collect();
            Some(llenar(p.traduccion, &huecos))
        })
    }
}

impl Plantilla {
    /// Lo que hay en cada hueco, si el texto salió de esta plantilla.
    fn huecos<'a>(&self, texto: &'a str) -> Option<Vec<&'a str>> {
        let [primera, medio @ .., ultima] = &self.partes[..] else { return None };
        let mut resto = texto.strip_prefix(primera)?.strip_suffix(ultima)?;
        let mut huecos = Vec::new();
        for parte in medio {
            let (hueco, sigue) = resto.split_once(parte)?;
            huecos.push(hueco);
            resto = sigue;
        }
        let numeros = huecos.iter().all(|h| h.bytes().all(|b| b.is_ascii_digit()));
        huecos.push(resto);
        (huecos.iter().all(|h| !h.is_empty()) && (numeros || self.letras >= LETRAS_SEGURAS)).then_some(huecos)
    }
}

/// `{}` toma el hueco que sigue, y `{1}`, el que dice: en inglés el orden puede ser otro.
fn llenar(traduccion: &str, huecos: &[String]) -> String {
    let mut partes = traduccion.split('{');
    let mut texto = partes.next().unwrap_or_default().to_string();
    for (i, parte) in partes.enumerate() {
        let (cual, sigue) = parte.split_once('}').unwrap_or(("", parte));
        texto += huecos.get(cual.parse().unwrap_or(i)).map_or("", String::as_str);
        texto += sigue;
    }
    texto
}

/// Los pares del catálogo. Un texto largo puede seguir en varios renglones.
fn entradas(po: &str) -> Vec<(String, String)> {
    let mut pares: Vec<(String, String)> = Vec::new();
    let mut traduccion = false;
    for renglon in po.lines() {
        let texto = if let Some(resto) = renglon.strip_prefix("msgid ") {
            pares.push(Default::default());
            traduccion = false;
            resto
        } else if let Some(resto) = renglon.strip_prefix("msgstr ") {
            traduccion = true;
            resto
        } else {
            renglon
        };
        let Some(texto) = texto.strip_prefix('"').and_then(|t| t.strip_suffix('"')) else { continue };
        let Some(par) = pares.last_mut() else { continue };
        let destino = if traduccion { &mut par.1 } else { &mut par.0 };
        *destino += &texto.replace("\\n", "\n").replace("\\\"", "\"");
    }
    // El encabezado no tiene texto original.
    pares.retain(|(original, _)| !original.is_empty());
    pares
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn traduce_lo_que_se_arma() {
        for (espanol, ingles) in [
            ("Firmar todos", "Sign all"),
            ("Tarjeta conectada: Ana Pérez", "Card connected: Ana Pérez"),
            ("Una firma, 3 avisos en las páginas 1, 2 y 5.", "One signature, 3 stamps on pages 1, 2 and 5."),
            ("27/12/2026 07:00:00 · Costa Rica", "2026-12-27 07:00:00 · Costa Rica"),
            ("contrato.pdf: No se pudo leer el archivo.", "contrato.pdf: Couldn’t read the file."),
            (
                "No se pudo verificar la firma de GAUDI. «CA SINPE» no es de confianza.",
                "Couldn’t verify the GAUDI signature. “CA SINPE” isn’t trusted.",
            ),
            (
                "La copia es para-gaudi-1.pdf y está en /tmp/a. Guardá la copia firmada en esa misma carpeta.",
                "The copy is para-gaudi-1.pdf and it’s in /tmp/a. Save the signed copy in that same folder.",
            ),
            (
                "No se pudo guardar tu firma. Access is denied. (os error 5)",
                "Couldn’t save your signature. Access is denied. (os error 5)",
            ),
        ] {
            assert_eq!(catalogo().traducir(espanol), ingles);
        }
    }

    #[test]
    fn no_toca_lo_que_no_conoce() {
        for texto in ["", "Ana Pérez", "/casa/Acta de junta · final.pdf", "a: b", "Permission denied (os error 13)"] {
            assert_eq!(catalogo().traducir(texto), texto);
        }
        // Un nombre de archivo que se parece a un mensaje corto queda como está.
        let nombre = "1 de 2 · Acta de junta · final.pdf";
        assert_eq!(catalogo().traducir(nombre), "1 of 2 · Acta de junta · final.pdf");
    }

    #[test]
    fn el_idioma_se_elige_o_sigue_al_sistema() {
        assert!(Idioma::Ingles.es_ingles() && !Idioma::Espanol.es_ingles());
        for idioma in Idioma::TODOS {
            assert_eq!(Idioma::leer(idioma.codigo()), idioma);
        }
        assert_eq!(Idioma::leer(Some("fr")), Idioma::Sistema);
    }

    /// Las cadenas de un archivo de Rust o de Slint, sin comentarios ni pruebas, con los huecos vacíos.
    fn cadenas(fuente: &str) -> Vec<String> {
        let fuente = fuente.split("#[cfg(test)]\nmod pruebas").next().unwrap_or_default();
        let sin_comentarios =
            fuente.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        let (mut hechas, mut letras) = (Vec::new(), sin_comentarios.chars().peekable());
        while let Some(c) = letras.next() {
            if c == '\'' && letras.next_if_eq(&'"').is_some() {
                continue;
            }
            if c != '"' {
                continue;
            }
            let (mut texto, mut hueco) = (String::new(), false);
            while let Some(c) = letras.next() {
                match c {
                    '"' => break,
                    '\\' => match letras.next() {
                        Some('\n') => while letras.next_if(|c| c.is_whitespace()).is_some() {},
                        Some('n') => texto.push('\n'),
                        Some(c) => texto.push(c),
                        None => break,
                    },
                    '{' => (hueco, texto) = (true, texto + "{"),
                    '}' => (hueco, texto) = (false, texto + "}"),
                    c if !hueco => texto.push(c),
                    _ => {}
                }
            }
            hechas.push(texto);
        }
        hechas
    }

    fn fuentes(carpeta: &str, extension: &str) -> Vec<(String, String)> {
        let carpeta = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(carpeta);
        let mut archivos: Vec<_> = std::fs::read_dir(carpeta).unwrap().map(|e| e.unwrap().path()).collect();
        archivos.retain(|r| r.extension().is_some_and(|e| e == extension));
        archivos.sort();
        let nombre = |r: &PathBuf| r.file_name().unwrap().to_string_lossy().into_owned();
        archivos.iter().map(|r| (nombre(r), std::fs::read_to_string(r).unwrap().replace("\r\n", "\n"))).collect()
    }

    /// Si esto falla, falta el inglés de un texto nuevo en `idiomas/en/LC_MESSAGES/esign.po`.
    #[test]
    fn todo_lo_que_se_ve_tiene_ingles() {
        // Lo que no llega a la ventana: registros, lo que va estampado en el PDF y lo que se compara.
        const APARTE: [&str; 8] =
            ["actualizar.rs", "idioma.rs", "mac.rs", "cielo.rs", "dibujo.rs", "fractales.rs", "lienzo.rs", "mod.rs"];
        const INTERNOS: [&str; 21] = [
            " · vista previa",
            "eSign no va a recibir archivos de otras ventanas: {}",
            "Las DLL se siguen buscando en la carpeta actual: {}",
            "No se pudo verificar el canal: {}",
            "Andrea Morales Vega",
            "{}/{}/{} {}:{}:{} · Costa Rica",
            "quién emitió",
            "no es de confianza",
            "Sáb",
            "Mié",
            "Today, {}",
            "Yesterday, {}",
            "Abrir el panel de firmas digitales",
            "Agente GAUDI Firmar",
            "Application Support",
            "C:Program Files",
            "Smart Card MiddlewarebinidoPKCS.dll",
            "CA SINPE",
            "PERSONA FISICA",
            "PERSONA JURIDICA",
            "Q ",
        ];
        let conocidos = &catalogo().textos;
        let mut faltan = Vec::new();
        for (archivo, fuente) in fuentes("ui", "slint") {
            for resto in fuente.split("@tr(").skip(1) {
                let texto = cadenas(resto).swap_remove(0);
                if !conocidos.contains_key(texto.as_str()) {
                    faltan.push(format!("{archivo}: {texto}"));
                }
            }
            // Un texto sin `@tr` se ve siempre en español. En estos dos no hay: son valores que pone Rust y las fuentes.
            if ["estado.slint", "tema.slint"].contains(&archivo.as_str()) {
                continue;
            }
            for linea in fuente.lines().map(str::trim).filter(|l| !l.starts_with("import") && !l.starts_with("//")) {
                for texto in cadenas(&linea.replace("@tr(\"", "@tr(\"@")) {
                    let dibujo = texto.starts_with('M') && texto[1..].starts_with(|c: char| c.is_ascii_digit());
                    let frase = texto.contains(' ')
                        && texto.starts_with(char::is_uppercase)
                        && !dibujo
                        && !texto.starts_with("Ctrl");
                    if frase || conocidos.contains_key(texto.as_str()) {
                        faltan.push(format!("{archivo}, sin @tr: {texto}"));
                    }
                }
            }
        }
        for (archivo, fuente) in ["src", "../src", "../src/aviso"].iter().flat_map(|c| fuentes(c, "rs")) {
            // Los programas de consola del motor no son la ventana.
            if APARTE.contains(&archivo.as_str()) || fuente.contains("rpassword") || archivo == "medir.rs" {
                continue;
            }
            for texto in cadenas(&fuente) {
                let primera = texto.chars().find(|c| c.is_alphanumeric() || *c == '{' || *c == '/');
                let frase = texto.contains(' ') && primera.is_some_and(|c| c.is_uppercase());
                let raro = texto.contains(['\\', '<', '%']) || texto.starts_with(['/', '%']);
                if (frase && !raro) && !conocidos.contains_key(texto.as_str()) && !INTERNOS.contains(&texto.as_str()) {
                    faltan.push(format!("{archivo}: {texto}"));
                }
            }
        }
        assert!(faltan.is_empty(), "sin inglés:\n{}", faltan.join("\n"));
    }

    #[test]
    fn cada_traduccion_usa_todos_los_huecos() {
        for (original, traduccion) in entradas(CATALOGO) {
            assert!(!traduccion.is_empty(), "sin traducir: {original}");
            let huecos: Vec<_> = (0..original.matches("{}").count()).map(|n| format!("<{n}>")).collect();
            let hecha = llenar(&traduccion, &huecos);
            assert!(huecos.iter().all(|h| hecha.contains(h)) && !hecha.contains(['{', '}']), "{original}: {hecha}");
        }
    }
}
