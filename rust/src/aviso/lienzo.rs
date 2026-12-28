//! Superficie del aviso: junta las órdenes de dibujo y arma los objetos PDF con las fuentes incrustadas.

use super::formas::{Orden, Punto, Trazo, circulo, rectangulo};
use crate::R;
use crate::pdf::{Cambio, flujo, hexadecimal};
use flate2::{Compression, write::ZlibEncoder};
use harfrust::{Buffer, Font, ShapeOptions, ShaperFont, shape};
use lopdf::{Dictionary, Object};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::OnceLock;
use subsetter::{GlyphRemapper, subset};

macro_rules! fuentes {
    ($($variante:ident $archivo:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub enum Fuente { $($variante),+ }

        impl Fuente {
            pub fn nombre(self) -> &'static str {
                match self { $(Self::$variante => $archivo),+ }
            }

            fn archivo(self) -> &'static [u8] {
                match self { $(Self::$variante => include_bytes!(concat!("../../../web/fuentes/", $archivo, ".ttf"))),+ }
            }

            fn cargada(self) -> &'static Cargada {
                static CARGADAS: [OnceLock<Cargada>; [$(Fuente::$variante),+].len()] =
                    [$({ _ = Fuente::$variante; OnceLock::new() }),+];
                CARGADAS[self as usize].get_or_init(|| Cargada::leer(self.archivo()))
            }
        }
    };
}
fuentes! {
    Sans "HankenGrotesk-Regular", SansMedia "HankenGrotesk-SemiBold", SansNegrita "HankenGrotesk-Bold",
    Mono "JetBrainsMono-Regular", MonoNegrita "JetBrainsMono-Bold", Titular "SpaceGrotesk-Bold",
    Archivo "Archivo-Regular", ArchivoMedia "Archivo-SemiBold", ArchivoAncha "Archivo-ExpandedExtraBold",
    ArchivoAngosta "Archivo-SemiCondensedBold", ArchivoCondensada "Archivo-CondensedBold",
}

/// Una fuente del programa con las medidas que pide el PDF. Todas usan 1000 unidades por em, como el PDF.
struct Cargada {
    fuente: Font,
    ascendente: i16,
    descendente: i16,
    caja: [i16; 4],
    grosor: u16,
    mayusculas: i16,
    anchos: Vec<u16>,
}

impl Cargada {
    fn leer(datos: &'static [u8]) -> Self {
        let n = |p: usize| u16::from_be_bytes([datos[p], datos[p + 1]]);
        let i = |p: usize| n(p) as i16;
        let tabla = |nombre: &[u8; 4]| {
            let registro = (0..usize::from(n(4))).map(|t| 12 + t * 16).find(|&p| &datos[p..p + 4] == nombre);
            let p = registro.expect("la fuente tiene las tablas básicas") + 8;
            u32::from_be_bytes([datos[p], datos[p + 1], datos[p + 2], datos[p + 3]]) as usize
        };
        let (head, hhea, hmtx, os2) = (tabla(b"head"), tabla(b"hhea"), tabla(b"hmtx"), tabla(b"OS/2"));
        assert_eq!(n(head + 18), 1000, "las cuentas del aviso suponen 1000 unidades por em");
        let medidas = usize::from(n(hhea + 34));
        let glifos = usize::from(n(tabla(b"maxp") + 4));
        Self {
            fuente: Font::new(datos, 0).expect("la fuente viaja en el programa"),
            ascendente: i(hhea + 4),
            descendente: i(hhea + 6),
            caja: std::array::from_fn(|k| i(head + 36 + k * 2)),
            grosor: n(os2 + 4),
            mayusculas: i(os2 + 88),
            // Los últimos glifos comparten el ancho de la última medida.
            anchos: (0..glifos).map(|g| n(hmtx + g.min(medidas - 1) * 4)).collect(),
        }
    }

    fn componer(&self, texto: &str) -> Vec<Glifo> {
        let mut b = Buffer::new();
        b.push_str(texto);
        b.guess_segment_properties();
        // Solo falla sin dirección, y guess_segment_properties siempre la pone.
        shape(&ShaperFont::new(&self.fuente), &mut b, ShapeOptions::new()).expect("dirección definida");
        let pares = b.glyph_infos().iter().zip(b.glyph_positions());
        pares
            .map(|(g, p)| Glifo {
                id: u16::try_from(g.glyph_id).unwrap_or(0),
                desde: g.cluster as usize,
                avance: p.x_advance,
                dx: p.x_offset,
                dy: p.y_offset,
            })
            .collect()
    }
}

struct Glifo {
    id: u16,
    /// Posición en el texto, en bytes.
    desde: usize,
    avance: i32,
    dx: i32,
    dy: i32,
}

/// Los glifos de una fuente que usa el aviso y el texto que representa cada uno.
struct Uso {
    fuente: Fuente,
    glifos: GlyphRemapper,
    textos: BTreeMap<u16, String>,
}

/// Cómo se escribe una línea. `espaciado` se mide en em.
#[derive(Clone, Copy)]
pub struct Letra<'c> {
    pub fuente: Fuente,
    pub tamano: f64,
    pub color: &'c str,
    pub limite: f64,
    pub espaciado: f64,
    pub centrada: bool,
}

pub const fn letra(fuente: Fuente, tamano: f64, color: &str) -> Letra<'_> {
    Letra { fuente, tamano, color, limite: f64::INFINITY, espaciado: 0.0, centrada: false }
}

impl Letra<'_> {
    /// Se achica hasta que el texto entre en este ancho.
    pub const fn limite(self, limite: f64) -> Self {
        Self { limite, ..self }
    }
    pub const fn espaciado(self, espaciado: f64) -> Self {
        Self { espaciado, ..self }
    }
    pub const fn centrada(self) -> Self {
        Self { centrada: true, ..self }
    }
}

/// Píxeles ya comprimidos para el PDF.
#[derive(Clone)]
pub struct Imagen {
    pub ancho: u32,
    pub alto: u32,
    pub rgb: Vec<u8>,
    pub alfa: Vec<u8>,
}

pub fn comprimir(datos: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::new(6));
    z.write_all(datos).and_then(|()| z.finish()).expect("comprimir en memoria no falla")
}

/// Tres decimales como máximo.
pub fn numero(n: f64) -> String {
    let t = format!("{n:.3}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn color(hexadecimal: &str) -> String {
    let parte = |i: usize| f64::from(u8::from_str_radix(&hexadecimal[i..i + 2], 16).unwrap_or(0)) / 255.0;
    format!("{} {} {}", numero(parte(1)), numero(parte(3)), numero(parte(5)))
}

/// Página del tamaño del aviso. El origen está arriba a la izquierda y las medidas son puntos.
pub struct Lienzo<'a> {
    pub ancho: f64,
    pub alto: f64,
    /// Ancho y alto con la rotación aplicada.
    pagina: (f64, f64),
    ordenes: String,
    fuentes: Vec<Uso>,
    imagenes: Vec<&'a Imagen>,
}

impl<'a> Lienzo<'a> {
    /// `rotacion` es la de la página donde se va a insertar: 0, 90, 180 o 270.
    pub fn nuevo((ancho, alto): (f64, f64), rotacion: u16) -> Self {
        let (pagina, giro) = match rotacion {
            90 => ((alto, ancho), format!("0 1 -1 0 {alto} 0 cm")),
            180 => ((ancho, alto), format!("-1 0 0 -1 {ancho} {alto} cm")),
            270 => ((alto, ancho), format!("0 -1 1 0 0 {ancho} cm")),
            _ => ((ancho, alto), String::new()),
        };
        let ordenes = format!("{giro}\n1 0 0 -1 0 {alto} cm");
        Self { ancho, alto, pagina, ordenes, fuentes: Vec::new(), imagenes: Vec::new() }
    }

    fn agregar(&mut self, argumentos: std::fmt::Arguments) {
        self.ordenes.write_fmt(argumentos).expect("escribir en memoria no falla");
    }

    fn dibujar(&mut self, trazo: &[Orden], estilo: &str, cierre: &str) {
        if trazo.is_empty() {
            return;
        }
        self.agregar(format_args!("\nq\n{estilo}\n"));
        for orden in trazo {
            for (x, y) in orden.puntos() {
                self.agregar(format_args!("{} {} ", numero(x), numero(y)));
            }
            self.ordenes.push_str(match orden {
                Orden::Mover(_) => "m\n",
                Orden::Linea(_) => "l\n",
                Orden::Curva(..) => "c\n",
                Orden::Cerrar => "h\n",
            });
        }
        self.agregar(format_args!("{cierre}\nQ"));
    }

    pub fn rellenar(&mut self, trazo: &[Orden], relleno: &str) {
        self.dibujar(trazo, &format!("{} rg", color(relleno)), "f");
    }

    pub fn delinear(&mut self, trazo: &[Orden], linea: &str, grosor: f64) {
        self.dibujar(trazo, &format!("{} RG {} w", color(linea), numero(grosor)), "S");
    }

    /// Con las puntas y las uniones redondeadas.
    pub fn delinear_redondo(&mut self, trazo: &[Orden], linea: &str, grosor: f64) {
        self.dibujar(trazo, &format!("{} RG {} w 1 J 1 j", color(linea), numero(grosor)), "S");
    }

    pub fn rellenar_y_delinear(&mut self, trazo: &[Orden], relleno: &str, linea: &str, grosor: f64) {
        self.dibujar(trazo, &format!("{} rg\n{} RG {} w", color(relleno), color(linea), numero(grosor)), "B");
    }

    pub fn rectangulo(&mut self, x: f64, y: f64, ancho: f64, alto: f64, relleno: &str) {
        self.rellenar(&rectangulo(x, y, ancho, alto), relleno);
    }

    pub fn circulos(&mut self, centros: impl IntoIterator<Item = (Punto, f64)>, relleno: &str) {
        let trazo: Trazo = centros.into_iter().flat_map(|((x, y), radio)| circulo(x, y, radio)).collect();
        self.rellenar(&trazo, relleno);
    }

    /// Dibuja la imagen en el recuadro dado.
    pub fn imagen(&mut self, imagen: &'a Imagen, x: f64, y: f64, ancho: f64, alto: f64) {
        let n = self.imagenes.len();
        self.imagenes.push(imagen);
        let [ancho, alto, x, y] = [ancho, -alto, x, y + alto].map(numero);
        self.agregar(format_args!("\nq {ancho} 0 0 {alto} {x} {y} cm /Im{n} Do Q"));
    }

    /// Escribe una línea. `y` es su borde superior.
    pub fn texto(&mut self, texto: &str, mut x: f64, y: f64, alto_linea: f64, l: Letra) {
        if texto.is_empty() {
            return;
        }
        let tamano = ajustar(&[texto], l);
        if l.centrada {
            x -= medir(texto, l.fuente, tamano, l.espaciado) / 2.0;
        }
        let fuente = l.fuente.cargada();
        let (sube, baja) = (f64::from(fuente.ascendente) / 1000.0, -f64::from(fuente.descendente) / 1000.0);
        let base = y + (alto_linea + (sube - baja) * tamano) / 2.0;
        self.agregar(format_args!(
            "\nq {} rg BT /{} {} Tf {} Tc 1 0 0 -1 {} {} Tm ",
            color(l.color),
            l.fuente.nombre(),
            numero(tamano),
            numero(l.espaciado * tamano),
            numero(x),
            numero(base)
        ));
        self.glifos(texto, l.fuente, tamano);
        self.ordenes.push_str(" ET Q");
    }

    pub fn lineas(&mut self, textos: &[&str], x: f64, y: f64, alto_linea: f64, l: Letra) {
        for (i, texto) in textos.iter().enumerate() {
            self.texto(texto, x, y + i as f64 * alto_linea, alto_linea, l);
        }
    }

    /// Escribe los glifos con su interletrado y anota qué texto representa cada uno.
    fn glifos(&mut self, texto: &str, fuente: Fuente, tamano: f64) {
        let cargada = fuente.cargada();
        let glifos = cargada.componer(texto);
        let i = self.fuentes.iter().position(|u| u.fuente == fuente).unwrap_or_else(|| {
            self.fuentes.push(Uso { fuente, glifos: GlyphRemapper::new(), textos: BTreeMap::new() });
            self.fuentes.len() - 1
        });
        let uso = &mut self.fuentes[i];
        let mut salida = String::from("[");
        let mut codigos = String::new();
        let mut ajuste = 0;
        for g in &glifos {
            ajuste -= g.dx;
            if ajuste != 0 {
                _ = write!(salida, "<{codigos}> {ajuste} ");
                codigos.clear();
            }
            let id = uso.glifos.remap(g.id);
            if g.dy != 0 {
                // Un acento que la fuente no trae unido a su letra se sube con Ts.
                let altura = numero(f64::from(g.dy) / 1000.0 * tamano);
                _ = write!(salida, "<{codigos}>] TJ {altura} Ts <{id:04x}> Tj 0 Ts [");
                codigos.clear();
            } else {
                _ = write!(codigos, "{id:04x}");
            }
            ajuste = i32::from(cargada.anchos.get(usize::from(g.id)).copied().unwrap_or(0)) - g.avance + g.dx;
        }
        _ = write!(salida, "<{codigos}>] TJ");

        for grupo in glifos.chunk_by(|a, b| a.desde == b.desde) {
            let desde = grupo[0].desde;
            let hasta = glifos.iter().map(|g| g.desde).filter(|d| *d > desde).min().unwrap_or(texto.len());
            let parte = &texto[desde..hasta];
            for g in grupo.iter().filter(|g| g.id != 0) {
                let representa = if grupo.len() == 1 {
                    Some(parte.to_string())
                } else {
                    // Varios glifos para varias letras: cada uno representa la letra que lo produce sola.
                    parte.chars().map(String::from).find(|c| matches!(&cargada.componer(c)[..], [s] if s.id == g.id))
                };
                if let Some(t) = representa {
                    uso.textos.entry(uso.glifos.remap(g.id)).or_insert(t);
                }
            }
        }
        self.ordenes.push_str(&salida);
    }

    /// Los objetos del aviso, numerados desde `primero`. El primero es el dibujo, como Form XObject.
    pub fn objetos(self, primero: u32) -> R<Vec<Cambio>> {
        let mut cambios = vec![Cambio { numero: primero, generacion: 0, cuerpo: Object::Null }];
        let mut agregar = |cuerpo: Object| {
            let numero = primero + cambios.len() as u32;
            cambios.push(Cambio { numero, generacion: 0, cuerpo });
            Object::Reference((numero, 0))
        };
        let mut fuentes = Dictionary::new();
        for uso in &self.fuentes {
            fuentes.set(uso.fuente.nombre(), incrustar(uso, &mut agregar)?);
        }
        let mut recursos = Dictionary::from_iter([("Font", Object::Dictionary(fuentes))]);
        let mut imagenes = Dictionary::new();
        for (n, imagen) in self.imagenes.iter().enumerate() {
            let mascara = agregar(flujo(cabecera(imagen, "DeviceGray"), imagen.alfa.clone()));
            let mut color = cabecera(imagen, "DeviceRGB");
            color.set("SMask", mascara);
            imagenes.set(format!("Im{n}"), agregar(flujo(color, imagen.rgb.clone())));
        }
        if !imagenes.is_empty() {
            recursos.set("XObject", imagenes);
        }
        let dibujo = Dictionary::from_iter([
            ("Type", nombre("XObject")),
            ("Subtype", nombre("Form")),
            ("BBox", [0.0, 0.0, self.pagina.0, self.pagina.1].map(Object::Real).to_vec().into()),
            ("Resources", recursos.into()),
            ("Filter", nombre("FlateDecode")),
        ]);
        cambios[0].cuerpo = flujo(dibujo, comprimir(self.ordenes.as_bytes()));
        Ok(cambios)
    }

    /// Un PDF de una página con solo el aviso, para la vista previa.
    pub fn pdf(self) -> R<Vec<u8>> {
        let (ancho, alto) = self.pagina;
        let mut objetos = self.objetos(4)?;
        let ultimo = objetos.len() as u32 + 4;
        let referencia = |n: u32| Object::Reference((n, 0));
        let aviso = Dictionary::from_iter([("Aviso", referencia(4))]);
        let pagina = Dictionary::from_iter([
            ("Type", nombre("Page")),
            ("Parent", referencia(2)),
            ("MediaBox", [0.0, 0.0, ancho, alto].map(Object::Real).to_vec().into()),
            ("Contents", referencia(ultimo)),
            ("Resources", Dictionary::from_iter([("XObject", Object::Dictionary(aviso))]).into()),
        ]);
        let paginas = [("Type", nombre("Pages")), ("Kids", vec![referencia(3)].into()), ("Count", 1.into())];
        for (numero, cuerpo) in [
            (1, Dictionary::from_iter([("Type", nombre("Catalog")), ("Pages", referencia(2))]).into()),
            (2, Dictionary::from_iter(paginas).into()),
            (3, pagina.into()),
            (ultimo, flujo(Dictionary::new(), "/Aviso Do")),
        ] {
            objetos.push(Cambio { numero, generacion: 0, cuerpo });
        }
        crate::pdf::nuevo(objetos, Dictionary::from_iter([("Root", Object::Reference((1, 0)))]))
    }
}

pub fn medir(texto: &str, fuente: Fuente, tamano: f64, espaciado: f64) -> f64 {
    let avance: i32 = fuente.cargada().componer(texto).iter().map(|g| g.avance).sum();
    (f64::from(avance) / 1000.0 + espaciado * texto.chars().count() as f64) * tamano
}

/// Tamaño de letra con el que todos los textos entran en el límite.
pub fn ajustar(textos: &[&str], l: Letra) -> f64 {
    if l.limite.is_infinite() {
        return l.tamano;
    }
    textos.iter().map(|t| l.limite / medir(t, l.fuente, 1.0, l.espaciado).max(0.01)).fold(l.tamano, f64::min)
}

fn nombre(n: &str) -> Object {
    Object::Name(n.as_bytes().to_vec())
}

fn cabecera(imagen: &Imagen, espacio: &str) -> Dictionary {
    Dictionary::from_iter([
        ("Type", nombre("XObject")),
        ("Subtype", nombre("Image")),
        ("Width", i64::from(imagen.ancho).into()),
        ("Height", i64::from(imagen.alto).into()),
        ("ColorSpace", nombre(espacio)),
        ("BitsPerComponent", 8.into()),
        ("Filter", nombre("FlateDecode")),
    ])
}

/// Incrusta solo los glifos usados. Los códigos del texto son los números de glifo del subconjunto.
fn incrustar(uso: &Uso, agregar: &mut impl FnMut(Object) -> Object) -> R<Object> {
    let f = uso.fuente.cargada();
    let recorte = subset(uso.fuente.archivo(), 0, &uso.glifos)?;
    // La norma pide seis mayúsculas que distingan a cada subconjunto.
    let huella = Sha256::digest(&recorte);
    let prefijo: String = huella[..6].iter().map(|b| char::from(b'A' + b % 26)).collect();
    let base = format!("{prefijo}+{}", uso.fuente.nombre());

    let mut archivo = Dictionary::from_iter([("Filter", nombre("FlateDecode"))]);
    archivo.set("Length1", i64::try_from(recorte.len())?);
    let archivo = agregar(flujo(archivo, comprimir(&recorte)));
    let descriptor = Dictionary::from_iter([
        ("Type", nombre("FontDescriptor")),
        ("FontName", nombre(&base)),
        ("Flags", 4.into()),
        ("FontBBox", f.caja.map(|n| Object::from(i64::from(n))).to_vec().into()),
        ("ItalicAngle", 0.into()),
        ("Ascent", i64::from(f.ascendente).into()),
        ("Descent", i64::from(f.descendente).into()),
        ("CapHeight", i64::from(f.mayusculas).into()),
        ("StemV", (10 + 220 * (i64::from(f.grosor) - 50) / 900).into()),
        ("FontFile2", archivo),
    ]);
    let descriptor = agregar(descriptor.into());
    let anchos: Vec<Object> = uso.glifos.remapped_gids().map(|g| i64::from(f.anchos[usize::from(g)]).into()).collect();
    let sistema = Dictionary::from_iter([
        ("Registry", Object::string_literal("Adobe")),
        ("Ordering", Object::string_literal("Identity")),
        ("Supplement", 0.into()),
    ]);
    let cid = Dictionary::from_iter([
        ("Type", nombre("Font")),
        ("Subtype", nombre("CIDFontType2")),
        ("BaseFont", nombre(&base)),
        ("CIDSystemInfo", sistema.into()),
        ("CIDToGIDMap", nombre("Identity")),
        ("FontDescriptor", descriptor),
        ("W", vec![0.into(), anchos.into()].into()),
    ]);
    let cid = agregar(cid.into());
    let mapa = Dictionary::from_iter([("Filter", nombre("FlateDecode"))]);
    let mapa = agregar(flujo(mapa, comprimir(a_unicode(&uso.textos).as_bytes())));
    let fuente = Dictionary::from_iter([
        ("Type", nombre("Font")),
        ("Subtype", nombre("Type0")),
        ("BaseFont", nombre(&format!("{base}-Identity-H"))),
        ("Encoding", nombre("Identity-H")),
        ("DescendantFonts", vec![cid].into()),
        ("ToUnicode", mapa),
    ]);
    Ok(agregar(fuente.into()))
}

/// El CMap con el que un lector copia y busca el texto.
fn a_unicode(textos: &BTreeMap<u16, String>) -> String {
    let mut m = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo <</Registry (Adobe) /Ordering (UCS) /Supplement 0>> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <ffff>\nendcodespacerange\n",
    );
    let textos: Vec<_> = textos.iter().collect();
    for tramo in textos.chunks(100) {
        _ = writeln!(m, "{} beginbfchar", tramo.len());
        for (codigo, texto) in tramo {
            let utf16: Vec<u8> = texto.encode_utf16().flat_map(u16::to_be_bytes).collect();
            _ = writeln!(m, "<{codigo:04x}> <{}>", hexadecimal(&utf16));
        }
        m.push_str("endbfchar\n");
    }
    m.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    m
}
