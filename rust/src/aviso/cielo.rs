//! Cielo de San José de Costa Rica en un instante, con las estrellas más brillantes.
//!
//! `datos/cielo.json` guarda ascensión recta y declinación en grados (J2000).

use super::formas::Punto;
use std::f64::consts::PI;
use std::sync::LazyLock;

const LONGITUD: f64 = -84.083;
/// 1 de enero de 2000 al mediodía, en segundos desde 1970.
pub const EPOCA: u64 = 946_728_000;

struct Catalogo {
    estrellas: Vec<[f64; 3]>,
    lineas: Vec<Vec<[f64; 2]>>,
}

static CATALOGO: LazyLock<Catalogo> = LazyLock::new(|| {
    let json: serde_json::Value =
        serde_json::from_slice(include_bytes!("../../../datos/cielo.json")).expect("el catálogo viaja en el programa");
    fn numeros<const N: usize>(v: &serde_json::Value) -> [f64; N] {
        std::array::from_fn(|i| v[i].as_f64().expect("el catálogo solo tiene números"))
    }
    let lista = |v: &serde_json::Value| v.as_array().expect("el catálogo tiene listas").clone();
    Catalogo {
        estrellas: lista(&json["estrellas"]).iter().map(numeros).collect(),
        lineas: lista(&json["lineas"]).iter().map(|l| lista(l).iter().map(numeros).collect()).collect(),
    }
});

/// Disco de radio 1 con el norte arriba y el este a la izquierda, como se ve al mirar hacia arriba.
fn proyectar(ascension: f64, declinacion: f64, sideral: f64) -> Punto {
    let latitud = 9.933_f64.to_radians();
    let (horario, declinacion) = ((sideral - ascension).to_radians(), declinacion.to_radians());
    let altura =
        (latitud.sin() * declinacion.sin() + latitud.cos() * declinacion.cos() * horario.cos()).clamp(-1.0, 1.0).asin();
    let acimut = (-declinacion.cos() * horario.sin())
        .atan2(declinacion.sin() * latitud.cos() - declinacion.cos() * horario.cos() * latitud.sin());
    let radio = if altura > -PI / 3.0 { ((PI / 2.0 - altura) / 2.0).tan() } else { 9.0 };
    (-radio * acimut.sin(), -radio * acimut.cos())
}

/// Deja la parte del segmento que está sobre el horizonte.
fn recortar(desde: Punto, hasta: Punto) -> Option<[Punto; 2]> {
    let dentro = |(x, y): Punto| x * x + y * y <= 1.0;
    let (inicio, mut corte) = match (dentro(desde), dentro(hasta)) {
        (true, true) => return Some([desde, hasta]),
        (false, false) => return None,
        (true, false) => (desde, hasta),
        (false, true) => (hasta, desde),
    };
    let mut adentro = inicio;
    for _ in 0..12 {
        let medio = ((adentro.0 + corte.0) / 2.0, (adentro.1 + corte.1) / 2.0);
        if dentro(medio) { adentro = medio } else { corte = medio }
    }
    Some([inicio, adentro])
}

/// Posición y magnitud.
type Estrella = (f64, f64, f64);

/// Estrellas y segmentos de las constelaciones sobre el horizonte.
pub fn cielo(instante: u64) -> (Vec<Estrella>, Vec<[Punto; 2]>) {
    let dias = (instante as f64 - EPOCA as f64) / 86400.0;
    let sideral = (280.46061837 + 360.98564736629 * dias + LONGITUD).rem_euclid(360.0);
    let mut segmentos = Vec::new();
    for linea in &CATALOGO.lineas {
        let puntos: Vec<_> = linea.iter().map(|[a, d]| proyectar(*a, *d, sideral)).collect();
        segmentos.extend(puntos.windows(2).filter_map(|p| recortar(p[0], p[1])));
    }
    let estrellas = CATALOGO
        .estrellas
        .iter()
        .map(|[a, d, m]| {
            let (x, y) = proyectar(*a, *d, sideral);
            (x, y, *m)
        })
        .filter(|(x, y, _)| x * x + y * y < 0.97)
        .collect();
    (estrellas, segmentos)
}
