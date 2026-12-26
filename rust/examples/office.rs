//! Lo que pide `pruebas/office.py`: verifica documentos de Office y pasa XML a su forma canónica.

use esign_motor::office::{Tipo, revisar_documento, verificar};
use esign_motor::persona::Persona;
use esign_motor::pki::Cert;
use esign_motor::red::Red;
use esign_motor::xml::{Canonica, leer};
use esign_motor::{R, RAIZ_NACIONAL};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Instant;

fn main() -> R<()> {
    let carpeta = std::env::args().nth(1).ok_or("Falta la carpeta.")?;
    let carpeta = Path::new(&carpeta);
    let pedidos: Vec<Value> = serde_json::from_slice(&std::fs::read(carpeta.join("pedidos.json"))?)?;
    let red = Red::nueva(true);
    let respuestas: Vec<Value> = pedidos
        .iter()
        .map(|p| {
            let inicio = Instant::now();
            let mut r = atender(p, &red).unwrap_or_else(|e| json!({"error": e.to_string()}));
            r["ms"] = json!(inicio.elapsed().as_secs_f64() * 1000.0);
            r
        })
        .collect();
    Ok(std::fs::write(carpeta.join("respuestas.json"), serde_json::to_vec(&respuestas)?)?)
}

fn atender(p: &Value, red: &Red) -> R<Value> {
    let texto = |clave: &str| p[clave].as_str().ok_or(format!("falta {clave}"));
    if let Some(xml) = p["xml"].as_str() {
        let doc = leer(xml)?;
        let nodo = match p["id"].as_str() {
            Some(id) => doc.descendants().find(|n| n.attribute("Id") == Some(id)).ok_or("id")?,
            None => doc.root(),
        };
        let lista: Vec<&str> = p["prefijos"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let modo = if p["exclusiva"] == true { Canonica::Exclusiva(&lista) } else { Canonica::Inclusiva };
        return Ok(json!({"canonico": String::from_utf8(modo.aplicar(nodo, p["comentarios"] == true))?}));
    }
    let original = std::fs::read(texto("original")?)?;
    let tipo = Tipo::de_extension(texto("original")?.rsplit('.').next().unwrap_or_default()).ok_or("tipo")?;
    let Some(respuesta) = p["respuesta"].as_str() else {
        return revisar_documento(&original, tipo).map(|()| json!({"documento": true}));
    };
    let persona = Persona {
        nombre: texto("nombre")?.into(),
        identificacion: texto("identificacion")?.into(),
        tipo: texto("tipo")?.into(),
    };
    let raices = [Cert::leer(RAIZ_NACIONAL)?, Cert::leer(&std::fs::read(texto("raiz")?)?)?];
    Ok(json!({"firmado": verificar(&original, &std::fs::read(respuesta)?, tipo, &persona, red, &raices)?}))
}
