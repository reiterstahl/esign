//! Lee el aviso personal del perfil local. El archivo contiene colores y geometría.

use super::formas::{Trazo, poligono};
use serde_json::Value;

pub struct Paleta {
    pub papel: String,
    pub cuadricula: String,
    pub texto: String,
    pub tenue: String,
    pub via: String,
    pub halo: String,
}

pub struct AvisoPersonal {
    pub nombre: String,
    pub claro: Paleta,
    pub oscuro: Paleta,
    pub acento: String,
    pub tinta_marca: String,
    pub contorno: String,
    pub marca: Trazo,
}

fn color(v: &Value) -> Option<String> {
    let t = v.as_str()?;
    let valido = t.len() == 7 && t.starts_with('#') && t[1..].bytes().all(|b| b.is_ascii_hexdigit());
    valido.then(|| t.to_string())
}

fn paleta(v: &Value) -> Option<Paleta> {
    let c = |clave: &str| color(&v[clave]);
    (v.as_object()?.len() == 6).then_some(())?;
    Some(Paleta {
        papel: c("papel")?,
        cuadricula: c("cuadricula")?,
        texto: c("texto")?,
        tenue: c("tenue")?,
        via: c("via")?,
        halo: c("halo")?,
    })
}

fn marca(v: &Value) -> Option<Trazo> {
    let poligonos = v.as_array().filter(|p| (1..=16).contains(&p.len()))?;
    let mut trazo = Vec::new();
    for puntos in poligonos {
        let puntos = puntos.as_array().filter(|p| (3..=64).contains(&p.len()))?;
        let puntos: Option<Vec<_>> = puntos
            .iter()
            .map(|p| {
                let n = |i: usize| p[i].as_f64().filter(|n| (0.0..=450.0).contains(n));
                (p.as_array()?.len() == 2).then_some((n(0)?, n(1)?))
            })
            .collect();
        trazo.extend(poligono(puntos?));
    }
    Some(trazo)
}

impl AvisoPersonal {
    pub fn leer(contenido: &[u8]) -> Option<Self> {
        if contenido.len() > 32768 {
            return None;
        }
        let json: Value = serde_json::from_slice(contenido.strip_prefix(b"\xef\xbb\xbf").unwrap_or(contenido)).ok()?;
        let nombre = json["nombre"].as_str()?.trim();
        if json["version"] != 1 || !(1..=24).contains(&nombre.chars().count()) || nombre.contains(char::is_control) {
            return None;
        }
        Some(Self {
            nombre: nombre.to_string(),
            claro: paleta(&json["claro"])?,
            oscuro: paleta(&json["oscuro"])?,
            acento: color(&json["acento"])?,
            tinta_marca: color(&json["tinta_marca"])?,
            contorno: color(&json["contorno"])?,
            marca: marca(&json["marca"])?,
        })
    }
}
