//! «Mi firma»: la imagen de la firma manuscrita que cada persona carga para su aviso.
//!
//! No se confía en el archivo recibido: se decodifica con límites, se toman solo los píxeles, se limpia el fondo, se
//! recortan los márgenes y se guarda un PNG nuevo sin metadatos. Los datos del aviso los escribe siempre eSign.

use super::Formato;
use super::lienzo::{Imagen, comprimir};
use crate::{R, falla};
use image::{ExtendedColorType, ImageBuffer, ImageEncoder, ImageFormat, ImageReader, Rgba, RgbaImage, imageops};
use serde_json::{Value, json};
use std::io::Cursor;
use std::path::Path;

const ARCHIVO_IMAGEN: &str = "mi-firma.png";
const ARCHIVO_AJUSTES: &str = "mi-firma.json";
pub const BYTES_MAXIMOS: usize = 15 * 1024 * 1024;
const PIXELES_MAXIMOS: u64 = 40_000_000;
/// Lados mínimos de la imagen que se carga.
const MINIMO: (u32, u32) = (800, 200);
/// Lados mínimos del trazo, después de recortar los márgenes.
const MINIMO_TRAZO: (u32, u32) = (300, 80);
/// Más de 200 ppp con el aviso al doble de tamaño. Más píxeles no se notan y hacen todo lento.
const LADO_GUARDADO: u32 = 1600;
/// Las versiones 1.3.0 a 1.3.2 guardaban hasta 2400 px: esas firmas siguen sirviendo.
const LADO_ACEPTADO: u32 = 2400;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Distribucion {
    Arriba,
    Izquierda,
}

/// Dónde y de qué tamaño va la imagen dentro de su espacio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ajustes {
    pub distribucion: Distribucion,
    pub tamano: f64,
    pub horizontal: f64,
    pub vertical: f64,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self { distribucion: Distribucion::Arriba, tamano: 1.0, horizontal: 0.5, vertical: 0.5 }
    }
}

impl Ajustes {
    pub fn leer(v: &Value) -> Option<Self> {
        let numero = |clave: &str, minimo: f64, maximo: f64, normal: f64| match v.get(clave) {
            None => Some(normal),
            Some(n) => Some((n.as_f64()?.clamp(minimo, maximo) * 1000.0).round() / 1000.0),
        };
        v.is_object().then_some(())?;
        Some(Self {
            distribucion: match v.get("distribucion").map(Value::as_str) {
                None | Some(Some("arriba")) => Distribucion::Arriba,
                Some(Some("izquierda")) => Distribucion::Izquierda,
                _ => return None,
            },
            tamano: numero("tamano", 0.5, 1.0, 1.0)?,
            horizontal: numero("horizontal", 0.0, 1.0, 0.5)?,
            vertical: numero("vertical", 0.0, 1.0, 0.5)?,
        })
    }

    fn json(&self) -> Value {
        let distribucion = if self.distribucion == Distribucion::Arriba { "arriba" } else { "izquierda" };
        json!({"version": 1, "distribucion": distribucion, "tamano": self.tamano,
               "horizontal": self.horizontal, "vertical": self.vertical})
    }
}

/// En franja no entra la firma arriba, ni en cuadro a la izquierda: esos formatos tienen una sola distribución.
pub fn distribucion_real(formato: Formato, pedida: Distribucion) -> Distribucion {
    match formato {
        Formato::Estandar => pedida,
        Formato::Franja => Distribucion::Izquierda,
        Formato::Cuadro => Distribucion::Arriba,
    }
}

#[derive(Clone)]
pub struct FirmaPropia {
    png: Vec<u8>,
    pub imagen: Imagen,
    pub ajustes: Ajustes,
}

impl FirmaPropia {
    /// `png` es una imagen que ya pasó por `preparar_imagen`.
    pub fn nueva(png: Vec<u8>, ajustes: Ajustes) -> R<Self> {
        let imagen = abrir(&png, &[ImageFormat::Png], u64::from(LADO_ACEPTADO) * u64::from(LADO_ACEPTADO))?;
        let (ancho, alto) = imagen.dimensions();
        if ancho.max(alto) > LADO_ACEPTADO {
            return falla("La imagen guardada de «Mi firma» no es válida.");
        }
        let rgb: Vec<u8> = imagen.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
        let alfa: Vec<u8> = imagen.pixels().map(|p| p[3]).collect();
        Ok(Self { png, imagen: Imagen { ancho, alto, rgb: comprimir(&rgb), alfa: comprimir(&alfa) }, ajustes })
    }

    /// Los mismos datos sin el trazo: la vista previa pone la imagen encima, para moverla sin dibujar todo otra vez.
    pub fn sin_trazo(&self) -> Self {
        let imagen = Imagen { ancho: 1, alto: 1, rgb: comprimir(&[255; 3]), alfa: comprimir(&[0]) };
        Self { png: Vec::new(), imagen, ajustes: self.ajustes }
    }

    /// Ancho, alto y píxeles RGBA de la imagen.
    pub fn pixeles(&self) -> R<(u32, u32, Vec<u8>)> {
        let imagen = abrir(&self.png, &[ImageFormat::Png], PIXELES_MAXIMOS)?;
        Ok((imagen.width(), imagen.height(), imagen.into_raw()))
    }

    /// Recuadro (x, y, ancho, alto) de la imagen. Los datos ocupan el resto y nunca quedan tapados.
    pub fn ubicar(&self, formato: Formato) -> (f64, f64, f64, f64) {
        let (x, y, ancho, alto, libre_x, libre_y) = self.espacio(formato);
        (x + libre_x * self.ajustes.horizontal, y + libre_y * self.ajustes.vertical, ancho, alto)
    }

    /// Mueve la firma desde `inicio`, sin salir de su espacio.
    pub fn mover(&mut self, formato: Formato, inicio: Ajustes, dx: f64, dy: f64) {
        let (.., libre_x, libre_y) = self.espacio(formato);
        let correr = |antes: f64, d: f64, libre: f64| if libre > 0.5 { (antes + d / libre).clamp(0.0, 1.0) } else { antes };
        self.ajustes.horizontal = correr(inicio.horizontal, dx, libre_x);
        self.ajustes.vertical = correr(inicio.vertical, dy, libre_y);
    }

    /// Esquina de su espacio, tamaño de la imagen y lugar que le sobra a cada lado.
    fn espacio(&self, formato: Formato) -> (f64, f64, f64, f64, f64, f64) {
        let (zx, zy, zancho, zalto) = match (formato, distribucion_real(formato, self.ajustes.distribucion)) {
            (Formato::Estandar, Distribucion::Arriba) => (6.0, 3.0, 254.0, 50.0),
            (Formato::Estandar, Distribucion::Izquierda) => (4.0, 6.0, 118.0, 84.0),
            (Formato::Franja, _) => (4.0, 3.0, 92.0, 34.0),
            (Formato::Cuadro, _) => (8.0, 4.0, 104.0, 52.0),
        };
        let (pixeles_ancho, pixeles_alto) = (f64::from(self.imagen.ancho), f64::from(self.imagen.alto));
        let escala = (zancho / pixeles_ancho).min(zalto / pixeles_alto) * self.ajustes.tamano;
        let (ancho, alto) = (pixeles_ancho * escala, pixeles_alto * escala);
        (zx, zy, ancho, alto, zancho - ancho, zalto - alto)
    }

    pub fn cargar(carpeta: &Path) -> Option<Self> {
        let ajustes: Value = serde_json::from_slice(&std::fs::read(carpeta.join(ARCHIVO_AJUSTES)).ok()?).ok()?;
        let png = std::fs::read(carpeta.join(ARCHIVO_IMAGEN)).ok()?;
        (ajustes["version"] == 1 && png.len() <= BYTES_MAXIMOS).then_some(())?;
        Self::nueva(png, Ajustes::leer(&ajustes)?).ok()
    }

    pub fn guardar(&self, carpeta: &Path) -> R<()> {
        std::fs::create_dir_all(carpeta)?;
        let ajustes = serde_json::to_vec(&self.ajustes.json())?;
        for (nombre, datos) in [(ARCHIVO_IMAGEN, &self.png), (ARCHIVO_AJUSTES, &ajustes)] {
            // Un corte a mitad de camino deja el archivo anterior entero.
            let temporal = carpeta.join(format!(".{nombre}.{}", std::process::id()));
            std::fs::write(&temporal, datos)?;
            std::fs::rename(&temporal, carpeta.join(nombre))?;
        }
        Ok(())
    }

    pub fn eliminar(carpeta: &Path) -> R<()> {
        for nombre in [ARCHIVO_AJUSTES, ARCHIVO_IMAGEN] {
            match std::fs::remove_file(carpeta.join(nombre)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    }
}

fn abrir(contenido: &[u8], formatos: &[ImageFormat], pixeles: u64) -> R<RgbaImage> {
    const ILEGIBLE: &str = "No se pudo leer la imagen. Elegí un PNG o un JPG.";
    let lector = || ImageReader::new(Cursor::new(contenido)).with_guessed_format().map_err(|_| ILEGIBLE);
    if !lector()?.format().is_some_and(|f| formatos.contains(&f)) {
        return falla(ILEGIBLE);
    }
    // Se mira el encabezado antes de decodificar: una imagen enorme no llega a ocupar memoria.
    let (ancho, alto) = lector()?.into_dimensions().map_err(|_| ILEGIBLE)?;
    if u64::from(ancho) * u64::from(alto) > pixeles {
        return falla("La imagen es demasiado grande. Usá una de menos de 40 megapíxeles.");
    }
    Ok(lector()?.decode().map_err(|_| ILEGIBLE)?.into_rgba8())
}

/// PNG limpio a partir del archivo que eligió la persona.
pub fn preparar_imagen(contenido: &[u8]) -> R<Vec<u8>> {
    if contenido.len() > BYTES_MAXIMOS {
        return falla("La imagen pesa más de 15 MB.");
    }
    let mut imagen = abrir(contenido, &[ImageFormat::Png, ImageFormat::Jpeg], PIXELES_MAXIMOS)?;
    let (ancho, alto) = imagen.dimensions();
    if ancho < MINIMO.0 || alto < MINIMO.1 {
        return falla(format!(
            "La imagen mide {ancho} × {alto} px. Para que se vea nítida, usá una de al menos {} × {} px.",
            MINIMO.0, MINIMO.1
        ));
    }
    if imagen.pixels().all(|p| p[3] >= 250) {
        // Escaneo o foto: lo que se acerca al blanco es papel.
        const PAPEL: u32 = 225;
        const TINTA: u32 = 120;
        for p in imagen.pixels_mut() {
            let [r, g, b, _] = p.0.map(u32::from);
            let gris = (r * 19595 + g * 38470 + b * 7471 + 0x8000) >> 16;
            p[3] = match gris {
                PAPEL.. => 0,
                ..=TINTA => 255,
                _ => ((PAPEL - gris) * 255 / (PAPEL - TINTA)) as u8,
            };
        }
    }

    // Los píxeles casi transparentes no cuentan como trazo al recortar.
    let (mut x1, mut y1, mut x2, mut y2) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, _) in imagen.enumerate_pixels().filter(|(_, _, p)| p[3] > 24) {
        (x1, y1, x2, y2) = (x1.min(x), y1.min(y), x2.max(x + 1), y2.max(y + 1));
    }
    if x2 == 0 {
        return falla("No se encontró la firma en la imagen. Usá un fondo blanco o transparente.");
    }
    let margen = ((x2 - x1).max(y2 - y1) / 50).max(4);
    (x1, y1) = (x1.saturating_sub(margen), y1.saturating_sub(margen));
    (x2, y2) = ((x2 + margen).min(ancho), (y2 + margen).min(alto));
    let trazo = reducir(&imagen, (x1, y1, x2 - x1, y2 - y1));
    if x2 - x1 < MINIMO_TRAZO.0 || y2 - y1 < MINIMO_TRAZO.1 {
        return falla("La firma ocupa muy poco de la imagen. Usá una imagen donde la firma se vea más grande.");
    }
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png).write_image(
        trazo.as_raw(),
        trazo.width(),
        trazo.height(),
        ExtendedColorType::Rgba8,
    )?;
    Ok(png)
}

/// Recorta y lleva el trazo al tamaño guardado. Los colores se promedian según su opacidad: si no, el papel
/// transparente aclararía los bordes.
fn reducir(imagen: &RgbaImage, (x0, y0, ancho, alto): (u32, u32, u32, u32)) -> RgbaImage {
    let sobra = f64::from(ancho.max(alto)) / f64::from(LADO_GUARDADO);
    // Primero por bloques enteros, que es rápido; el filtro fino solo trabaja con el triple del tamaño final.
    let bloque = ((sobra / 3.0) as u32).max(1);
    let mut chica: ImageBuffer<Rgba<u16>, Vec<u16>> =
        ImageBuffer::from_fn(ancho.div_ceil(bloque), alto.div_ceil(bloque), |bx, by| {
            let (mut suma, mut cuantos) = ([0u64; 4], 0);
            for y in by * bloque..((by + 1) * bloque).min(alto) {
                for x in bx * bloque..((bx + 1) * bloque).min(ancho) {
                    let [r, g, b, a] = imagen.get_pixel(x0 + x, y0 + y).0.map(u64::from);
                    for (s, v) in suma.iter_mut().zip([r * a, g * a, b * a, a * 255]) {
                        *s += v;
                    }
                    cuantos += 1;
                }
            }
            Rgba(suma.map(|s| (s / cuantos) as u16)) // 255 × 255 entra en 16 bits.
        });
    if sobra > 1.0 {
        let lado = |n: u32| ((f64::from(n) / sobra).round() as u32).max(1);
        chica = imageops::resize(&chica, lado(ancho), lado(alto), imageops::FilterType::Lanczos3);
    }
    RgbaImage::from_fn(chica.width(), chica.height(), |x, y| {
        let [r, g, b, a] = chica.get_pixel(x, y).0.map(|v| ((u32::from(v) + 127) / 255).min(255));
        // Los colores ya vienen multiplicados por la opacidad. Con la opacidad al cuadrado, los bordes quedan tan finos
        // como en la versión en Python y las firmas guardadas no cambian de aspecto.
        Rgba([r, g, b, (a * a + 127) / 255].map(|v| v as u8))
    })
}
