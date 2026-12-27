//! Lector de ZIP para documentos de Office. Rechaza todo lo que dos programas podrían leer distinto: entradas repetidas,
//! encabezados que no coinciden, métodos raros o archivos cifrados.

use crate::{R, falla};
use flate2::Crc;
use flate2::read::DeflateDecoder;
use std::io::Read;

/// Tope de lo que puede ocupar una parte descomprimida.
const PARTE_MAXIMA: u64 = 1 << 30;
const ENTRADAS_MAXIMAS: usize = 20_000;

pub struct Entrada<'a> {
    pub nombre: String,
    datos: &'a [u8],
    comprimido: bool,
    crc: u32,
    largo: u64,
}

impl Entrada<'_> {
    pub fn leer(&self) -> R<Vec<u8>> {
        let mut v = Vec::new();
        if self.comprimido {
            // Un byte de más, para notar si trae más de lo que declara.
            DeflateDecoder::new(self.datos).take(self.largo + 1).read_to_end(&mut v)?;
        } else {
            v.extend_from_slice(self.datos);
        }
        let mut crc = Crc::new();
        crc.update(&v);
        if v.len() as u64 != self.largo || crc.sum() != self.crc {
            return falla("El documento de Office está dañado.");
        }
        Ok(v)
    }
}

fn numero(datos: &[u8], desde: usize, bytes: usize) -> R<usize> {
    let trozo = desde.checked_add(bytes).and_then(|fin| datos.get(desde..fin)).ok_or("El ZIP está cortado.")?;
    Ok(trozo.iter().rev().fold(0, |a, b| a << 8 | usize::from(*b)))
}

pub fn entradas(datos: &[u8]) -> R<Vec<Entrada<'_>>> {
    // El final del ZIP: 22 bytes más un comentario de hasta 64 KB, que tiene que terminar justo con el archivo.
    let fin = (datos.len().saturating_sub(22 + 0xffff)..=datos.len().saturating_sub(22))
        .rev()
        .find(|p| {
            datos[*p..].starts_with(b"PK\x05\x06")
                && numero(datos, p + 20, 2).is_ok_and(|comentario| p + 22 + comentario == datos.len())
        })
        .ok_or("No es un documento de Office.")?;
    let (cantidad, largo, inicio) =
        (numero(datos, fin + 10, 2)?, numero(datos, fin + 12, 4)?, numero(datos, fin + 16, 4)?);
    if numero(datos, fin + 4, 4)? != 0
        || numero(datos, fin + 8, 2)? != cantidad
        || cantidad > ENTRADAS_MAXIMAS
        || inicio.checked_add(largo) != Some(fin)
    {
        return falla("El documento de Office usa un formato de ZIP que no se admite.");
    }
    let mut lista: Vec<Entrada> = Vec::with_capacity(cantidad);
    let mut p = inicio;
    for _ in 0..cantidad {
        let campo = |desde: usize, bytes: usize| numero(datos, p + desde, bytes);
        if campo(0, 4)? != 0x0201_4b50 {
            return falla("El índice del documento de Office está dañado.");
        }
        let (banderas, metodo) = (campo(8, 2)?, campo(10, 2)?);
        let (crc, comprimidos, largo) = (campo(16, 4)?, campo(20, 4)?, campo(24, 4)?);
        let (n, extra, comentario, local) = (campo(28, 2)?, campo(30, 2)?, campo(32, 2)?, campo(42, 4)?);
        let nombre = datos.get(p + 46..p + 46 + n).ok_or("El ZIP está cortado.")?;
        if banderas & 0x2041 != 0 || ![0, 8].contains(&metodo) || largo as u64 > PARTE_MAXIMA {
            return falla("El documento de Office está cifrado o comprimido de una forma que no se admite.");
        }
        // El encabezado de cada parte repite lo del índice. Si difieren, otro programa podría leer otra cosa.
        let (n2, extra2) = (numero(datos, local.saturating_add(26), 2)?, numero(datos, local + 28, 2)?);
        let desde = local + 30 + n2 + extra2;
        if numero(datos, local, 4)? != 0x0403_4b50
            || datos.get(local + 30..local + 30 + n2) != Some(nombre)
            || numero(datos, local + 8, 2)? != metodo
            || desde.saturating_add(comprimidos) > inicio
            || (metodo == 0 && comprimidos != largo)
        {
            return falla("El documento de Office tiene un índice que no coincide con su contenido.");
        }
        lista.push(Entrada {
            nombre: std::str::from_utf8(nombre)
                .map_err(|_| "Una parte del documento tiene un nombre inválido.")?
                .into(),
            datos: &datos[desde..desde + comprimidos],
            comprimido: metodo == 8,
            crc: u32::try_from(crc)?,
            largo: largo as u64,
        });
        p += 46 + n + extra + comentario;
    }
    if p != fin {
        return falla("El índice del documento de Office está dañado.");
    }
    Ok(lista)
}
