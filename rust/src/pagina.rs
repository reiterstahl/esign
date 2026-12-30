//! Dónde va el aviso dentro de una página, tal como la ve la persona.

use crate::aviso::Formato;
use crate::pdf::{Pdf, real};
use crate::{R, falla};
use lopdf::{Object, ObjectId};

const ESCALA_MINIMA: f64 = 0.6;
const ESCALA_MAXIMA: f64 = 2.0;

pub struct Pagina {
    pub id: ObjectId,
    /// Lo visible, en coordenadas del PDF: x1, y1, x2, y2.
    caja: [f64; 4],
    pub rotacion: u16,
}

/// Coordenadas superiores izquierdas en puntos de la página tal como se ve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recuadro {
    pub x: f64,
    pub y: f64,
    pub ancho: f64,
    pub alto: f64,
}

/// Un lugar donde se ve el aviso.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sitio {
    pub pagina: usize,
    pub recuadro: Recuadro,
    pub formato: Formato,
}

impl Recuadro {
    /// Conserva la proporción del formato y mantiene el aviso dentro de la página.
    pub fn ubicar(formato: Formato, x: f64, y: f64, escala: f64, pagina: (f64, f64)) -> Self {
        let (ancho, alto) = formato.medidas();
        let escala = escala.clamp(ESCALA_MINIMA, ESCALA_MAXIMA).min(pagina.0 / ancho).min(pagina.1 / alto);
        let (ancho, alto) = (ancho * escala, alto * escala);
        Self { x: x.min(pagina.0 - ancho).max(0.0), y: y.min(pagina.1 - alto).max(0.0), ancho, alto }
    }
}

impl Pagina {
    pub fn leer(pdf: &Pdf, indice: usize) -> R<Self> {
        let id = pdf.doc.page_iter().nth(indice).ok_or("El PDF no tiene esa página.")?;
        let caja = |clave: &[u8]| -> Option<[f64; 4]> {
            let lista = heredado(pdf, id, clave)?.as_array().ok()?;
            let n = |i: usize| real(pdf.resolver(lista.get(i)?).ok()?);
            let [a, b, c, d] = [n(0)?, n(1)?, n(2)?, n(3)?];
            let caja = [a.min(c), b.min(d), a.max(c), b.max(d)];
            (caja[0] < caja[2] && caja[1] < caja[3]).then_some(caja)
        };
        // Sin tamaño declarado, los lectores usan carta.
        let hoja = caja(b"MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
        let recorte = caja(b"CropBox").unwrap_or(hoja);
        let visible =
            [hoja[0].max(recorte[0]), hoja[1].max(recorte[1]), hoja[2].min(recorte[2]), hoja[3].min(recorte[3])];
        let caja = if visible[0] < visible[2] && visible[1] < visible[3] { visible } else { hoja };
        let giro = heredado(pdf, id, b"Rotate").and_then(real).unwrap_or(0.0);
        let rotacion = ((giro / 90.0).trunc() as i64).rem_euclid(4) as u16 * 90;
        Ok(Self { id, caja, rotacion })
    }

    /// Ancho y alto con la rotación aplicada.
    pub fn medidas(&self) -> (f64, f64) {
        let [x1, y1, x2, y2] = self.caja;
        if self.rotacion.is_multiple_of(180) { (x2 - x1, y2 - y1) } else { (y2 - y1, x2 - x1) }
    }

    /// De lo que se ve a las coordenadas del PDF.
    fn punto(&self, x: f64, y: f64) -> (f64, f64) {
        let [x1, y1, x2, y2] = self.caja;
        match self.rotacion {
            90 => (x1 + y, y1 + x),
            180 => (x2 - x, y1 + y),
            270 => (x2 - y, y2 - x),
            _ => (x1 + x, y2 - y),
        }
    }

    /// Matriz que lleva un cuadrado de lado 1, con el origen abajo a la izquierda, al recuadro.
    pub fn matriz(&self, r: Recuadro) -> [f64; 6] {
        let origen = self.punto(r.x, r.y + r.alto);
        let derecha = self.punto(r.x + r.ancho, r.y + r.alto);
        let arriba = self.punto(r.x, r.y);
        [derecha.0 - origen.0, derecha.1 - origen.1, arriba.0 - origen.0, arriba.1 - origen.1, origen.0, origen.1]
    }

    /// El recuadro como /Rect: izquierda, abajo, derecha, arriba.
    pub fn rect(&self, r: Recuadro) -> [f64; 4] {
        let (a, b) = (self.punto(r.x, r.y), self.punto(r.x + r.ancho, r.y + r.alto));
        [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]
    }
}

/// Un atributo de la página o de la carpeta de páginas que lo define.
pub fn heredado<'a>(pdf: &'a Pdf, pagina: ObjectId, clave: &[u8]) -> Option<&'a Object> {
    let mut nodo = pdf.doc.get_dictionary(pagina).ok()?;
    for _ in 0..64 {
        if let Ok(valor) = nodo.get(clave) {
            return pdf.resolver(valor).ok();
        }
        nodo = pdf.resolver(nodo.get(b"Parent").ok()?).ok()?.as_dict().ok()?;
    }
    None
}

/// Falla si el PDF está certificado sin permiso para nada más, ni siquiera otra firma, o si quien le puso la contraseña no
/// deja firmarlo.
pub fn admite_firmas(pdf: &Pdf) -> R<()> {
    if !pdf.permite_firmar()? {
        return falla("Quien protegió el PDF no permite firmarlo. Se puede con la contraseña de permisos.");
    }
    let permiso = || -> Option<f64> {
        let perms = pdf.resolver(pdf.doc.catalog().ok()?.get(b"Perms").ok()?).ok()?.as_dict().ok()?;
        let firma = pdf.resolver(perms.get(b"DocMDP").ok()?).ok()?.as_dict().ok()?;
        for r in pdf.resolver(firma.get(b"Reference").ok()?).ok()?.as_array().ok()? {
            let r = pdf.resolver(r).ok()?.as_dict().ok()?;
            if r.get(b"TransformMethod").and_then(Object::as_name).is_ok_and(|n| n == b"DocMDP") {
                let datos = pdf.resolver(r.get(b"TransformParams").ok()?).ok()?.as_dict().ok()?;
                return real(pdf.resolver(datos.get(b"P").ok()?).ok()?);
            }
        }
        None
    };
    if permiso() == Some(1.0) {
        return falla("El PDF está certificado y quien lo certificó no permite cambios, ni siquiera otra firma.");
    }
    Ok(())
}
