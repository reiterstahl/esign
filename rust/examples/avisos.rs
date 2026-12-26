//! Dibuja los avisos que pide `pruebas/avisos.py`: lee una lista JSON y deja un PDF por cada pedido.

use esign_motor::aviso::{
    Ajustes, AvisoPersonal, Datos, Diseno, Estilo, FirmaPropia, Formato, Momento, dibujar, preparar_imagen,
};
use esign_motor::{R, falla};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

fn main() -> R<()> {
    let args: Vec<String> = std::env::args().collect();
    let carpeta = Path::new(&args[1]);
    let pedidos: Vec<Value> = serde_json::from_slice(&std::fs::read(carpeta.join("pedidos.json"))?)?;
    for foto in ["firma-png", "firma-jpg"] {
        std::fs::write(
            carpeta.join(format!("{foto}-rust.png")),
            preparar_imagen(&std::fs::read(carpeta.join(foto))?)?,
        )?;
    }
    let inicio = Instant::now();
    for (i, p) in pedidos.iter().enumerate() {
        let texto = |clave: &str| p[clave].as_str().unwrap_or_default().to_string();
        let segundos = p["segundos"].as_u64();
        let mut huella = [0; 32];
        for (h, n) in huella.iter_mut().zip(p["huella"].as_array().ok_or("huella")?) {
            *h = u8::try_from(n.as_u64().ok_or("huella")?)?;
        }
        let datos = Datos {
            nombre: texto("nombre"),
            identificacion: texto("identificacion"),
            tipo: texto("tipo"),
            huella,
            momento: match (p["movil"].as_bool(), segundos) {
                (Some(false), Some(s)) => Momento::Firma(s),
                (_, Some(s)) => Momento::Solicitud(s),
                _ => Momento::PorDefinir,
            },
            razon: texto("razon"),
            cadena: ["Raíz nacional de Costa Rica", "Política persona física", "CA SINPE"].map(String::from).to_vec(),
            muestra: p["muestra"] == true,
        };
        let estilo = match p["estilo"].as_str().ok_or("estilo")? {
            "roseta" => Estilo::Roseta,
            "mosaico" => Estilo::Mosaico,
            "dial" => Estilo::Dial,
            "trazo" => Estilo::Trazo,
            "mandelbrot" => Estilo::Mandelbrot,
            "julia" => Estilo::Julia,
            "helecho" => Estilo::Helecho,
            "carreta" => Estilo::Carreta,
            "cielo" => Estilo::Cielo,
            "pulso" => Estilo::Pulso,
            "linea" => Estilo::Linea,
            "sello" => Estilo::Sello,
            "personalizado" => Estilo::Personal {
                aviso: Arc::new(AvisoPersonal::leer(p["perfil"].to_string().as_bytes()).ok_or("perfil inválido")?),
                claro: p["claro"] == true,
            },
            "mifirma" => Estilo::MiFirma(Arc::new(FirmaPropia::nueva(
                std::fs::read(carpeta.join("firma-python.png"))?,
                p.get("ajustes").map_or(Some(Ajustes::default()), Ajustes::leer).ok_or("ajustes inválidos")?,
            )?)),
            otro => return falla(format!("no existe {otro}")),
        };
        let formato = match p["formato"].as_str() {
            Some("franja") => Formato::Franja,
            Some("cuadro") => Formato::Cuadro,
            _ => Formato::Estandar,
        };
        let rotacion = u16::try_from(p["rotacion"].as_u64().unwrap_or(0))?;
        std::fs::write(
            carpeta.join(format!("{i}.pdf")),
            dibujar(&Diseno { estilo, formato }, &datos, rotacion).pdf()?,
        )?;
    }
    println!("{} avisos en {:.1} ms", pedidos.len(), inicio.elapsed().as_secs_f64() * 1000.0);
    Ok(())
}
