//! Quién firma, según su certificado.

use crate::pki::Cert;
use crate::{R, falla};
use const_oid::db::rfc4519;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, PartialEq)]
pub struct Persona {
    pub nombre: String,
    pub identificacion: String,
    /// «Cédula», «DIMEX», «DIDI» o «Identificación».
    pub tipo: String,
}

impl Persona {
    pub fn del_certificado(cert: &Cert) -> R<Self> {
        let comun = cert.atributo(rfc4519::CN).unwrap_or_default();
        let mut nombre = comun.trim();
        let corte = nombre.len().saturating_sub("(FIRMA)".len());
        if nombre.get(corte..).is_some_and(|f| f.eq_ignore_ascii_case("(FIRMA)")) {
            nombre = nombre[..corte].trim();
        }
        let serie = cert.atributo(rfc4519::SERIAL_NUMBER).unwrap_or_default();
        let serie = serie.trim();
        if nombre.is_empty() || serie.is_empty() {
            return falla("El certificado de firma debe incluir el nombre y la identificación.");
        }
        let (prefijo, valor) = serie.split_once('-').unwrap_or((serie, ""));
        let (tipo, mut valor) = match prefijo.to_uppercase().as_str() {
            "CPF" => ("Cédula", valor),
            "DIMEX" => ("DIMEX", valor),
            "DIDI" => ("DIDI", valor),
            _ => ("Identificación", serie),
        };
        if valor.is_empty() {
            return falla("El certificado de firma no contiene un número de identificación.");
        }
        // Las cédulas llevan un cero de más en el certificado: 01-0123-0456.
        if tipo == "Cédula" && con_forma(valor, "09-9999-9999") && !valor.starts_with("00") {
            valor = &valor[1..];
        }
        Ok(Self { nombre: nombre.into(), identificacion: valor.into(), tipo: tipo.into() })
    }

    /// Si el certificado es de esta persona. No importan las tildes, las mayúsculas ni los guiones.
    pub fn coincide(&self, cert: &Cert) -> R<bool> {
        let otra = Self::del_certificado(cert)?;
        let (mut mia, mut suya) = (llana(&self.identificacion), llana(&otra.identificacion));
        if self.tipo == "Cédula" {
            mia = mia.trim_start_matches('0').to_string();
            suya = suya.trim_start_matches('0').to_string();
        }
        Ok(self.tipo == otra.tipo && mia == suya && llana(&self.nombre) == llana(&otra.nombre))
    }
}

/// Nombres cortos de las autoridades. La firma solo se completa si la cadena llega a la raíz nacional.
pub fn cadena(cert: &Cert) -> Vec<String> {
    const RAIZ: &str = "Raíz nacional de Costa Rica";
    let emisor = cert.emisor().unwrap_or_default().trim().to_string();
    let mayusculas = emisor.to_uppercase();
    let nombres: &[&str] = if mayusculas.contains("PERSONA FISICA") {
        &[RAIZ, "Política persona física", "CA SINPE"]
    } else if mayusculas.contains("PERSONA JURIDICA") {
        &[RAIZ, "Política persona jurídica", "CA SINPE"]
    } else if emisor.is_empty() {
        &[RAIZ, "Autoridad certificadora"]
    } else {
        &[RAIZ, &emisor]
    };
    nombres.iter().map(|n| n.to_string()).collect()
}

/// Solo letras y números, sin tildes ni mayúsculas.
fn llana(texto: &str) -> String {
    texto.nfkd().flat_map(char::to_lowercase).filter(|c| c.is_alphanumeric()).collect::<String>().replace('ß', "ss")
}

/// Compara con un molde donde «9» es cualquier dígito y lo demás va tal cual.
fn con_forma(texto: &str, molde: &str) -> bool {
    texto.len() == molde.len()
        && texto.bytes().zip(molde.bytes()).all(|(t, m)| if m == b'9' { t.is_ascii_digit() } else { t == m })
}
