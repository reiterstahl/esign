//! Lo que eSign recuerda entre una vez y otra. Son los mismos archivos que usa la versión en Python.

use crate::idioma::Idioma;
use esign_motor::persona::Persona;
use serde_json::{Value, json};
use std::path::Path;

pub const TIPOS: [&str; 4] = ["Cédula", "DIMEX", "DIDI", "Identificación"];

#[derive(Clone, Debug, PartialEq)]
pub struct Preferencias {
    pub estilo: String,
    pub claro: bool,
    /// `None` hasta que la persona lo elige: se sigue el tema del sistema.
    pub oscuro: Option<bool>,
    pub gaudi: bool,
    pub idioma: Idioma,
}

impl Default for Preferencias {
    fn default() -> Self {
        Self { estilo: "roseta".into(), claro: false, oscuro: None, gaudi: false, idioma: Idioma::Sistema }
    }
}

pub fn leer(ruta: &Path) -> Value {
    std::fs::read(ruta).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or(Value::Null)
}

/// Un corte a mitad de camino deja el archivo anterior entero.
pub fn guardar(ruta: &Path, valor: &Value) -> std::io::Result<()> {
    esign_motor::sistema::guardar_privado(ruta, valor.to_string().as_bytes())
}

impl Preferencias {
    pub fn cargar(carpeta: &Path) -> Self {
        let v = leer(&carpeta.join("preferencias.json"));
        let normal = Self::default();
        Self {
            estilo: v["estilo"].as_str().map_or(normal.estilo, String::from),
            claro: v["fondo"] == "claro",
            oscuro: match v["tema"].as_str() {
                Some("oscuro") => Some(true),
                Some("claro") => Some(false),
                _ => None,
            },
            gaudi: v["modo"] == "gaudi",
            idioma: Idioma::leer(v["idioma"].as_str()),
        }
    }

    pub fn guardar(&self, carpeta: &Path) -> std::io::Result<()> {
        let tema = self.oscuro.map(|o| if o { "oscuro" } else { "claro" });
        let valor = json!({
            "estilo": self.estilo, "fondo": if self.claro { "claro" } else { "oscuro" }, "tema": tema,
            "modo": if self.gaudi { "gaudi" } else { "tarjeta" }, "idioma": self.idioma.codigo(),
        });
        guardar(&carpeta.join("preferencias.json"), &valor)
    }
}

pub fn cargar_persona(carpeta: &Path) -> Option<Persona> {
    let v = leer(&carpeta.join("identidad.json"));
    let campo = |clave: &str| v[clave].as_str().filter(|t| !t.trim().is_empty()).map(String::from);
    let tipo = campo("tipo").filter(|t| TIPOS.contains(&t.as_str()))?;
    Some(Persona { nombre: campo("nombre")?, identificacion: campo("identificacion")?, tipo })
}

pub fn guardar_persona(carpeta: &Path, p: &Persona) -> std::io::Result<()> {
    let valor = json!({"nombre": p.nombre, "identificacion": p.identificacion, "tipo": p.tipo});
    guardar(&carpeta.join("identidad.json"), &valor)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let carpeta = std::env::temp_dir().join(format!("esign-guardado-{}", std::process::id()));
        assert_eq!(Preferencias::cargar(&carpeta), Preferencias::default());
        assert_eq!(cargar_persona(&carpeta), None);
        let p = Preferencias {
            estilo: "sello".into(),
            claro: true,
            oscuro: Some(true),
            gaudi: true,
            idioma: Idioma::Ingles,
        };
        p.guardar(&carpeta).unwrap();
        assert_eq!(Preferencias::cargar(&carpeta), p);
        let persona = Persona { nombre: "Ana Pérez".into(), identificacion: "0-0000-0000".into(), tipo: "Cédula".into() };
        guardar_persona(&carpeta, &persona).unwrap();
        assert_eq!(cargar_persona(&carpeta), Some(persona));
        std::fs::write(carpeta.join("preferencias.json"), "{ roto").unwrap();
        assert_eq!(Preferencias::cargar(&carpeta), Preferencias::default());
        assert_eq!(std::fs::read_dir(&carpeta).unwrap().count(), 2, "quedaron archivos temporales");
        std::fs::remove_dir_all(carpeta).unwrap();
    }
}
