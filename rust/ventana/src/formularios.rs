//! El número de documento mientras se escribe, y los nombres de los archivos que eSign crea.

use std::path::{Path, PathBuf};

/// Pone los guiones de la cédula. Los certificados pueden traer la provincia con un cero adicional.
pub fn cedula(texto: &str) -> String {
    let digitos: String = texto.chars().filter(char::is_ascii_digit).collect();
    let d = digitos.as_bytes();
    let numero = if d.len() == 10 && d[0] == b'0' && d[1] != b'0' { &digitos[1..] } else { &digitos };
    let corte = |a: usize, b: usize| numero.get(a.min(numero.len())..b.min(numero.len())).unwrap_or_default();
    [corte(0, 1), corte(1, 5), corte(5, usize::MAX)]
        .into_iter()
        .filter(|parte| !parte.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Dónde queda el cursor después de poner los guiones: detrás de los mismos dígitos que tenía antes.
pub fn cursor(antes: &str, posicion: usize) -> usize {
    let digitos = |t: &str| t.bytes().filter(u8::is_ascii_digit).count();
    let despues = cedula(antes);
    let quitados = digitos(antes) - digitos(&despues);
    let faltan = digitos(antes.get(..posicion).unwrap_or(antes)).saturating_sub(quitados);
    if faltan == 0 {
        return 0;
    }
    despues.bytes().enumerate().filter(|(_, b)| b.is_ascii_digit()).nth(faltan - 1).map_or(despues.len(), |(i, _)| i + 1)
}

/// `contrato-firmado.pdf`, o con un número si ese ya existe.
pub fn nombre_libre(origen: &Path, sufijo: &str) -> PathBuf {
    let base = origen.file_stem().unwrap_or_default().to_string_lossy();
    let extension = origen.extension().unwrap_or_default().to_string_lossy();
    (1u32..)
        .map(|n| if n == 1 { String::new() } else { format!("-{n}") })
        .map(|n| origen.with_file_name(format!("{base}{sufijo}{n}.{extension}")))
        .find(|r| !r.exists())
        .expect("siempre hay un nombre libre")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn guiones_de_la_cedula() {
        for (texto, esperado) in [
            ("", ""),
            ("1", "1"),
            ("12", "1-2"),
            ("12345", "1-2345"),
            ("123456", "1-2345-6"),
            ("1-2345-6789", "1-2345-6789"),
            ("0123456789", "1-2345-6789"),
            ("0012345678", "0-0123-45678"),
            ("1 2345 6789", "1-2345-6789"),
            ("a1b2", "1-2"),
        ] {
            assert_eq!(cedula(texto), esperado, "{texto}");
        }
    }

    #[test]
    fn escribir_y_corregir_la_cedula() {
        // Lo mismo que hace el campo con cada tecla.
        let escribir = |inicio: &str, posicion: usize, teclas: &str| {
            let (mut texto, mut lugar) = (inicio.to_string(), posicion);
            for t in teclas.chars() {
                texto.insert(lugar, t);
                (texto, lugar) = (cedula(&texto), cursor(&texto, lugar + 1));
            }
            (texto, lugar)
        };
        assert_eq!(escribir("", 0, "101230456"), ("1-0123-0456".into(), 11));
        assert_eq!(escribir("", 0, "1-0123-0456"), ("1-0123-0456".into(), 11));
        assert_eq!(escribir("1-0123-456", 7, "0"), ("1-0123-0456".into(), 8));
        assert_eq!(escribir("-0123-0456", 0, "1"), ("1-0123-0456".into(), 1));
        assert_eq!(escribir("1-013-0456", 4, "2"), ("1-0123-0456".into(), 5));
        // Al pegar una con el cero adicional se quita ese cero.
        assert_eq!((cedula("0101230456"), cursor("0101230456", 10)), ("1-0123-0456".into(), 11));
        assert_eq!(cursor("", 0), 0);
    }

    #[test]
    fn no_repite_nombres() {
        let carpeta = std::env::temp_dir().join(format!("esign-nombres-{}", std::process::id()));
        std::fs::create_dir_all(&carpeta).unwrap();
        let origen = carpeta.join("un contrato.v2.pdf");
        for esperado in ["un contrato.v2-firmado.pdf", "un contrato.v2-firmado-2.pdf", "un contrato.v2-firmado-3.pdf"] {
            let libre = nombre_libre(&origen, "-firmado");
            assert_eq!(libre.file_name().unwrap(), esperado);
            std::fs::write(libre, "").unwrap();
        }
        std::fs::remove_dir_all(carpeta).unwrap();
    }
}
