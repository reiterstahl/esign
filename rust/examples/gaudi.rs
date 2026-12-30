//! Lo que pide `pruebas/gaudi.py`: lee una lista JSON y anota el resultado de cada pedido.

use esign_motor::aviso::{Estilo, Formato};
use esign_motor::gaudi::{Pedido, Respuesta, preparar, verificar};
use esign_motor::pagina::{Recuadro, Sitio};
use esign_motor::persona::Persona;
use esign_motor::pki::Cert;
use esign_motor::{R, RAIZ_NACIONAL};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Instant;

fn main() -> R<()> {
    let carpeta = std::env::args().nth(1).ok_or("Falta la carpeta.")?;
    let carpeta = Path::new(&carpeta);
    let pedidos: Vec<Value> = serde_json::from_slice(&std::fs::read(carpeta.join("pedidos.json"))?)?;
    let mut respuestas = Vec::new();
    for p in &pedidos {
        let inicio = Instant::now();
        let mut r = atender(p).unwrap_or_else(|e| json!({"error": e.to_string()}));
        r["ms"] = json!(inicio.elapsed().as_secs_f64() * 1000.0);
        respuestas.push(r);
    }
    Ok(std::fs::write(carpeta.join("respuestas.json"), serde_json::to_vec(&respuestas)?)?)
}

fn atender(p: &Value) -> R<Value> {
    let texto = |clave: &str| p[clave].as_str().ok_or(format!("falta {clave}"));
    let persona = Persona {
        nombre: texto("nombre")?.into(),
        identificacion: texto("identificacion")?.into(),
        tipo: texto("tipo")?.into(),
    };
    if let Some(respuesta) = p["respuesta"].as_str() {
        let mut raices = vec![Cert::leer(RAIZ_NACIONAL)?];
        if let Some(raiz) = p["raiz"].as_str() {
            raices.push(Cert::leer(&std::fs::read(raiz)?)?);
        }
        return Ok(
            match verificar(&std::fs::read(texto("preparado")?)?, &std::fs::read(respuesta)?, &persona, &raices)? {
                Respuesta::Pendiente(motivo) => json!({"pendiente": motivo}),
                Respuesta::Firmada(f) => json!({"hora": f.hora, "sello_del_documento": f.sello_del_documento}),
            },
        );
    }
    let sitio = |s: &Value| -> R<Sitio> {
        let n = |clave: &str| s[clave].as_f64().ok_or(format!("falta {clave}"));
        Ok(Sitio {
            pagina: s["pagina"].as_u64().ok_or("pagina")? as usize,
            recuadro: Recuadro { x: n("x")?, y: n("y")?, ancho: n("ancho")?, alto: n("alto")? },
            formato: s["formato"].as_str().and_then(Formato::de_nombre).ok_or("formato")?,
        })
    };
    let otros = p["otros"].as_array().into_iter().flatten();
    let sitios = std::iter::once(p).chain(otros).filter(|_| p["sin_aviso"] != true).map(sitio).collect::<R<Vec<_>>>()?;
    let copia = preparar(
        &std::fs::read(texto("original")?)?,
        &Pedido {
            sitios: &sitios,
            estilo: &Estilo::de_nombre(texto("estilo")?).ok_or("estilo")?,
            persona: &persona,
            sin_etiquetas: p["sin_etiquetas"] == true,
            instante: p["instante"].as_u64().ok_or("instante")?,
        },
    )?;
    std::fs::write(texto("preparado")?, copia)?;
    Ok(json!({"lista": true}))
}
