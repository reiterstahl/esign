//! Geometría de los avisos. Cada forma sale de un dato de la firma y se repite con los mismos datos.
//!
//! Las coordenadas crecen hacia la derecha y hacia abajo. Las cuentas siguen el mismo orden que `aviso_formas.py`:
//! `pruebas/avisos.py` compara los dos dibujos orden por orden.

use std::f64::consts::PI;
use unicode_normalization::UnicodeNormalization;

/// Distancia de control para aproximar un cuarto de círculo.
const ARCO: f64 = 0.5522847498;

pub type Punto = (f64, f64);
pub type Trazo = Vec<Orden>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Orden {
    Mover(Punto),
    Linea(Punto),
    Curva(Punto, Punto, Punto),
    Cerrar,
}
use Orden::{Cerrar, Curva, Linea, Mover};

impl Orden {
    fn con(self, f: impl Fn(Punto) -> Punto) -> Self {
        match self {
            Mover(p) => Mover(f(p)),
            Linea(p) => Linea(f(p)),
            Curva(a, b, c) => Curva(f(a), f(b), f(c)),
            Cerrar => Cerrar,
        }
    }

    pub fn puntos(&self) -> Vec<Punto> {
        match *self {
            Mover(p) | Linea(p) => vec![p],
            Curva(a, b, c) => vec![a, b, c],
            Cerrar => vec![],
        }
    }
}

pub fn rectangulo(x: f64, y: f64, ancho: f64, alto: f64) -> Trazo {
    vec![Mover((x, y)), Linea((x + ancho, y)), Linea((x + ancho, y + alto)), Linea((x, y + alto)), Cerrar]
}

pub fn rectangulo_redondeado(x: f64, y: f64, ancho: f64, alto: f64, radio: f64) -> Trazo {
    let k = radio * (1.0 - ARCO);
    let (derecha, abajo) = (x + ancho, y + alto);
    vec![
        Mover((x + radio, y)),
        Linea((derecha - radio, y)),
        Curva((derecha - k, y), (derecha, y + k), (derecha, y + radio)),
        Linea((derecha, abajo - radio)),
        Curva((derecha, abajo - k), (derecha - k, abajo), (derecha - radio, abajo)),
        Linea((x + radio, abajo)),
        Curva((x + k, abajo), (x, abajo - k), (x, abajo - radio)),
        Linea((x, y + radio)),
        Curva((x, y + k), (x + k, y), (x + radio, y)),
        Cerrar,
    ]
}

pub fn circulo(x: f64, y: f64, radio: f64) -> Trazo {
    let k = radio * ARCO;
    vec![
        Mover((x - radio, y)),
        Curva((x - radio, y - k), (x - k, y - radio), (x, y - radio)),
        Curva((x + k, y - radio), (x + radio, y - k), (x + radio, y)),
        Curva((x + radio, y + k), (x + k, y + radio), (x, y + radio)),
        Curva((x - k, y + radio), (x - radio, y + k), (x - radio, y)),
        Cerrar,
    ]
}

pub fn polilinea(puntos: impl IntoIterator<Item = Punto>) -> Trazo {
    puntos.into_iter().enumerate().map(|(i, p)| if i == 0 { Mover(p) } else { Linea(p) }).collect()
}

pub fn poligono(puntos: impl IntoIterator<Item = Punto>) -> Trazo {
    let mut trazo = polilinea(puntos);
    trazo.push(Cerrar);
    trazo
}

pub fn transformar(trazo: &[Orden], dx: f64, dy: f64, escala: f64) -> Trazo {
    trazo.iter().map(|o| o.con(|(x, y)| (x * escala + dx, y * escala + dy))).collect()
}

/// Escala los trazos a la caja, centrados. `acostado` los gira un cuarto de vuelta.
pub fn encajar(trazos: &mut [Trazo], (x, y, ancho, alto): (f64, f64, f64, f64), acostado: bool) {
    if acostado {
        for t in trazos.iter_mut() {
            t.iter_mut().for_each(|o| *o = o.con(|(a, b)| (-b, a)));
        }
    }
    let (mut min, mut max) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for (px, py) in trazos.iter().flatten().flat_map(Orden::puntos) {
        min = (min.0.min(px), min.1.min(py));
        max = (max.0.max(px), max.1.max(py));
    }
    if min.0 > max.0 {
        return; // Sin puntos no hay nada que ubicar.
    }
    let escala = (ancho / (max.0 - min.0)).min(alto / (max.1 - min.1));
    let dx = x + ancho / 2.0 - (max.0 + min.0) / 2.0 * escala;
    let dy = y + alto / 2.0 - (max.1 + min.1) / 2.0 * escala;
    for t in trazos {
        *t = transformar(t, dx, dy, escala);
    }
}

fn polar(radio: f64, angulo: f64) -> Punto {
    (radio * angulo.cos(), radio * angulo.sin())
}

/// Guilloché centrado en el origen. La semilla identifica a la persona firmante.
pub fn roseta(semilla: &[u8; 32], interior: bool) -> Trazo {
    let b = if interior { &semilla[8..] } else { &semilla[..] };
    let n = 7 + b[0] % 8;
    let m = f64::from(n + 3 + b[1] % 9);
    let n = f64::from(n);
    let k = f64::from(2 + b[2] % 4);
    let (onda, rizo, fase) = (f64::from(5 + b[3] % 6), 2.5 + f64::from(b[4] % 4), f64::from(b[5]) / 40.0);
    let (base, lineas) = if interior { (17.0, 9) } else { (31.0, 11) };
    const PASOS: u32 = 260;
    let mut trazo = Vec::with_capacity(lineas as usize * 262);
    for j in 0..lineas {
        let desfase = 2.0 * PI * f64::from(j) / f64::from(lineas);
        trazo.extend(poligono((0..PASOS).map(|i| {
            let t = 2.0 * PI * f64::from(i) / f64::from(PASOS);
            let r = base + onda * (n * t + desfase).sin() + rizo * (m * t - desfase * k + fase).cos();
            polar(r, t)
        })));
    }
    trazo
}

fn cuarto(centro: Punto, desde: Punto, hasta: Punto) -> Trazo {
    let control = |p: Punto, otro: Punto| (p.0 + ARCO * (otro.0 - centro.0), p.1 + ARCO * (otro.1 - centro.1));
    vec![Mover(centro), Linea(desde), Curva(control(desde, hasta), control(hasta, desde), hasta), Cerrar]
}

/// Piezas del mosaico como pares (color, trazo). El color es un índice de la paleta.
pub fn mosaico(huella: &[u8; 32], filas: usize) -> Vec<(usize, Trazo)> {
    const COLUMNAS: usize = 4;
    const LADO: f64 = 24.0;
    let (mut fondos, mut piezas) = (Vec::new(), Vec::new());
    for i in 0..COLUMNAS * filas {
        let (x, y) = ((i % COLUMNAS) as f64 * LADO, (i / COLUMNAS) as f64 * LADO);
        let (forma, tinta) = (huella[i], usize::from(huella[i + 16]));
        let fondo = tinta % 5;
        let color = (fondo + 1 + (tinta >> 4) % 4) % 5;
        fondos.push((fondo, rectangulo(x, y, LADO, LADO)));

        let mut esquinas = [(x, y), (x + LADO, y), (x + LADO, y + LADO), (x, y + LADO)];
        esquinas.rotate_left(usize::from(forma >> 3) % 4);
        let [p, q, opuesta, z] = esquinas;
        let trazo = match forma % 6 {
            0 | 1 => cuarto(p, q, z),
            2 => {
                let medio = ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
                let cima = (medio.0 + (z.0 - p.0) / 2.0, medio.1 + (z.1 - p.1) / 2.0);
                [cuarto(medio, p, cima), cuarto(medio, cima, q)].concat()
            }
            3 => poligono([p, q, opuesta]),
            4 => circulo(x + LADO / 2.0, y + LADO / 2.0, LADO / 3.0),
            _ => [cuarto(p, q, z), cuarto(opuesta, z, q)].concat(),
        };
        piezas.push((color, trazo));
    }
    fondos.extend(piezas);
    fondos
}

/// Las marcas encendidas, las apagadas y la aguja, centradas en el origen.
pub fn marcas_dial(minutos: Option<u32>) -> [Trazo; 3] {
    let (mut encendidas, mut apagadas) = (Vec::new(), Vec::new());
    for i in 0..96 {
        let angulo = 2.0 * PI * f64::from(i) / 96.0 - PI / 2.0;
        let interior = if i % 4 == 0 { 35.0 } else { 39.0 };
        let marca = polilinea([polar(44.0, angulo), polar(interior, angulo)]);
        if minutos.is_some_and(|m| i * 15 <= m) { &mut encendidas } else { &mut apagadas }.extend(marca);
    }
    let aguja = minutos.map_or_else(Vec::new, |m| {
        let angulo = 2.0 * PI * f64::from(m) / 1440.0 - PI / 2.0;
        polilinea([polar(43.0, angulo), polar(34.0, angulo)])
    });
    [encendidas, apagadas, aguja]
}

pub fn marcas_regla(minutos: Option<u32>, x: f64, ancho: f64) -> [Trazo; 2] {
    let (mut encendidas, mut apagadas) = (Vec::new(), Vec::new());
    for i in 0..96 {
        let posicion = x + f64::from(i) * ancho / 95.0;
        let marca = polilinea([(posicion, 0.0), (posicion, if i % 4 == 0 { 9.0 } else { 5.0 })]);
        if minutos.is_some_and(|m| i * 15 <= m) { &mut encendidas } else { &mut apagadas }.extend(marca);
    }
    [encendidas, apagadas]
}

/// Cinta de líneas que sigue las letras del nombre. La primera línea es la principal.
pub fn trazo_nombre(nombre: &str, ancho: f64, alto: f64, lineas: u32) -> Vec<Trazo> {
    let mut valores: Vec<f64> = nombre
        .nfd()
        .flat_map(char::to_lowercase)
        .filter(char::is_ascii_lowercase)
        .map(|c| f64::from(c as u32 - 97) / 25.0)
        .collect();
    if valores.is_empty() {
        valores.push(12.0 / 25.0);
    }
    if valores.len() == 1 {
        valores.push(valores[0]);
    }
    let vueltas =
        (valores.len() as f64 / 1.7).round_ties_even().min((ancho / alto * 2.6).round_ties_even()).clamp(4.0, 11.0);
    const PASOS: u32 = 420;
    let margen = ancho * 0.07;
    let amplitud = (ancho * 0.085).min(alto * 0.36);
    let altura = |t: f64| {
        let posicion = t * (valores.len() - 1) as f64;
        let i = (posicion as usize).min(valores.len() - 2);
        let f = posicion - i as f64;
        valores[i] + (valores[i + 1] - valores[i]) * f * f * (3.0 - 2.0 * f)
    };
    (0..lineas)
        .map(|j| {
            let u = f64::from(j) / f64::from(lineas - 1);
            polilinea((0..=PASOS).map(|i| {
                let t = f64::from(i) / f64::from(PASOS);
                let fuerza = (0.18 + 0.82 * altura(t)) * (PI * (t * 0.93 + 0.05).min(1.0)).sin().powf(0.55);
                let fase = 2.0 * PI * vueltas * t + altura(t) * 1.6 + u * 0.55;
                (
                    margen
                        + (ancho - 2.0 * margen) * t
                        + fase.cos() * amplitud * fuerza * (1.0 - u * 0.25)
                        + u * 5.0 * (t - 0.4),
                    alto * 0.52 - (fase - 0.5).sin() * alto * 0.43 * fuerza * (1.0 - u * 0.5) - (t - 0.5) * alto * 0.12,
                )
            }))
        })
        .collect()
}

/// Folíolo con punta, que nace en (x, y).
fn hoja((x, y): Punto, angulo: f64, largo: f64, ancho: f64) -> Trazo {
    let (s, c) = angulo.sin_cos();
    let punto = |a: f64, b: f64| (x + a * c - b * s, y + a * s + b * c);
    vec![
        Mover((x, y)),
        Curva(punto(largo * 0.15, -ancho), punto(largo * 0.7, -ancho * 0.75), punto(largo, 0.0)),
        Curva(punto(largo * 0.7, ancho * 0.55), punto(largo * 0.15, ancho * 0.6), (x, y)),
        Cerrar,
    ]
}

/// Fronda que nace en el origen, crece hacia arriba y se enrolla: el tallo, los nervios y las hojas.
pub fn helecho(semilla: &[u8; 32], largo: f64) -> [Trazo; 3] {
    let s = semilla.map(f64::from);
    let sentido = if semilla[0] % 2 == 1 { 1.0 } else { -1.0 };
    let pares = u32::from(7 + semilla[1] % 7);
    let inclinacion = -PI / 2.0 - sentido * (0.15 + s[2] / 255.0 * 0.25);
    let enrollado = 5.6 + s[3] / 255.0 * 2.6;
    let apertura = 0.85 + s[4] / 255.0 * 0.45;
    let vigor = 0.27 + s[5] / 255.0 * 0.17;
    let caida = 0.2 + s[6] / 255.0 * 0.6;
    const PASOS: usize = 240;
    let (mut x, mut y) = (0.0, 0.0);
    let (mut tallo, mut rumbo) = (vec![(0.0, 0.0)], vec![inclinacion]);
    for i in 0..PASOS {
        let t = i as f64 / PASOS as f64;
        let angulo = inclinacion + sentido * (0.75 * t + enrollado * (t - 0.56).max(0.0).powi(2) * 5.6);
        let avance = largo / PASOS as f64;
        (x, y) = (x + angulo.cos() * avance, y + angulo.sin() * avance);
        tallo.push((x, y));
        rumbo.push(angulo);
    }

    let (mut nervios, mut hojas) = (Vec::new(), Vec::new());
    for k in 0..pares * 2 {
        let t = 0.12 + 0.6 * (f64::from(k) / f64::from(pares * 2 - 1)).powf(0.9);
        let i = ((t * PASOS as f64) as usize).min(PASOS);
        let lado = if k % 2 == 1 { 1.0 } else { -1.0 };
        let mut tamano = largo * vigor * (PI * (0.24 + 0.76 * (t - 0.12) / 0.61)).sin().max(0.0).powf(0.8);
        if lado == sentido {
            tamano *= 1.0 - 0.55 * (t - 0.3).max(0.0) / 0.42; // El lado interior deja libre la espiral.
        }
        if tamano < largo * 0.012 {
            continue;
        }
        let direccion = rumbo[i] + lado * apertura * (1.0 - 0.25 * t);
        let (mut px, mut py) = tallo[i];
        let mut curva = vec![(px, py)];
        let cantidad = (tamano / (largo * 0.026)).round_ties_even().max(3.0);
        for n in 0..cantidad as u32 {
            let u = f64::from(n + 1) / cantidad;
            let paso = tamano / cantidad;
            let giro = direccion - lado * (0.5 - caida) * u;
            (px, py) = (px + giro.cos() * paso, py + giro.sin() * paso);
            curva.push((px, py));
            let medida = (tamano * 0.22).min(largo * 0.052) * (1.0 - u).powf(0.6) + largo * 0.008;
            for cara in [-1.0, 1.0] {
                hojas.extend(hoja((px, py), giro + cara, medida, medida * 0.24));
            }
        }
        let giro = direccion - lado * (0.5 - caida);
        hojas.extend(hoja((px, py), giro, largo * 0.02, largo * 0.005));
        nervios.extend(polilinea(curva));
    }
    [polilinea(tallo), nervios, hojas]
}

/// Rueda pintada, centrada en el origen y de radio 46, como pares (color, trazo).
pub fn carreta(semilla: &[u8; 32]) -> Vec<(usize, Trazo)> {
    const TINTA: usize = 0;
    const BLANCO: usize = 5;
    let puntas = [8, 10, 12, 16][usize::from(semilla[0] % 4)];
    let mut tonos = [1, 2, 3, 4];
    for i in (1..4).rev() {
        tonos.swap(i, usize::from(semilla[i]) % (i + 1));
    }
    let [a, b, c, d] = tonos;

    let petalo = |angulo: f64, desde: f64, hasta: f64, medio: f64| -> Trazo {
        let cuerpo = desde + (hasta - desde) * 0.62;
        let cuello = desde + (hasta - desde) * 0.2;
        vec![
            Mover(polar(desde, angulo)),
            Curva(polar(cuello, angulo - medio), polar(cuerpo, angulo - medio * 1.15), polar(hasta, angulo)),
            Curva(polar(cuerpo, angulo + medio * 1.15), polar(cuello, angulo + medio), polar(desde, angulo)),
            Cerrar,
        ]
    };
    let direccion =
        |k: u32, giro: f64, cantidad: u32| 2.0 * PI * (f64::from(k) + giro) / f64::from(cantidad) - PI / 2.0;
    let corona = |cantidad: u32, desde: f64, hasta: f64, medio: f64, giro: f64| -> Trazo {
        (0..cantidad).flat_map(|k| petalo(direccion(k, giro, cantidad), desde, hasta, medio)).collect()
    };
    let puntos = |cantidad: u32, radio: f64, tamano: f64, giro: f64| -> Trazo {
        (0..cantidad)
            .flat_map(|k| {
                let (x, y) = polar(radio, direccion(k, giro, cantidad));
                circulo(x, y, tamano)
            })
            .collect()
    };
    let triangulos = |cantidad: u32, desde: f64, hasta: f64| -> Trazo {
        (0..cantidad)
            .flat_map(|k| {
                let (t, m) = (direccion(k, 0.0, cantidad), PI / f64::from(cantidad));
                poligono([polar(desde, t - m), polar(hasta, t), polar(desde, t + m)])
            })
            .collect()
    };

    let paso = PI / f64::from(puntas);
    let mut piezas = vec![(TINTA, circulo(0.0, 0.0, 46.0)), (a, circulo(0.0, 0.0, 45.0))];
    // Borde
    match semilla[4] % 3 {
        0 => piezas.push((BLANCO, triangulos(puntas * 3, 45.0, 39.5))),
        1 => piezas.extend([(BLANCO, puntos(puntas * 3, 42.0, 1.5, 0.0)), (TINTA, puntos(puntas * 3, 42.0, 0.6, 0.0))]),
        _ => piezas.extend([(BLANCO, triangulos(puntas * 2, 45.0, 38.8)), (d, puntos(puntas * 2, 42.9, 1.2, 0.0))]),
    }
    piezas.extend([
        (TINTA, circulo(0.0, 0.0, 38.6)),
        (b, circulo(0.0, 0.0, 37.8)),
        // Pétalos grandes y los que asoman entre ellos
        (TINTA, corona(puntas, 15.0, 37.6, paso * 0.98, 0.5)),
        (c, corona(puntas, 15.0, 36.6, paso * 0.86, 0.5)),
        (BLANCO, corona(puntas, 15.0, 37.4, paso * 0.80, 0.0)),
        (d, corona(puntas, 15.0, 35.4, paso * 0.60, 0.0)),
    ]);
    if semilla[5] % 2 == 1 {
        piezas.push((TINTA, corona(puntas, 19.0, 31.0, paso * 0.22, 0.0)));
        piezas.push((BLANCO, puntos(puntas, 32.2, 1.0, 0.5)));
    } else {
        piezas.push((BLANCO, corona(puntas, 20.0, 29.0, paso * 0.26, 0.0)));
        piezas.push((TINTA, puntos(puntas, 30.5, 1.1, 0.5)));
    }
    // Centro
    piezas.extend([(TINTA, circulo(0.0, 0.0, 19.0)), (a, circulo(0.0, 0.0, 18.2))]);
    piezas.push((
        BLANCO,
        if semilla[6] % 2 == 1 { triangulos(puntas, 18.2, 13.4) } else { puntos(puntas, 15.7, 1.3, 0.5) },
    ));
    piezas.extend([
        (TINTA, circulo(0.0, 0.0, 12.6)),
        (BLANCO, circulo(0.0, 0.0, 11.9)),
        (c, corona(8, 2.0, 11.4, PI / 8.0 * 0.95, 0.0)),
        (b, corona(8, 2.0, 8.2, PI / 8.0 * 0.7, 0.5)),
        (TINTA, circulo(0.0, 0.0, 3.4)),
        (d, circulo(0.0, 0.0, 2.6)),
    ]);
    piezas
}

/// Una barra por cada dígito hexadecimal de la huella. La altura de la barra es el valor del dígito.
pub fn pulso(huella: &[u8; 32], ancho: f64, alto: f64) -> Vec<Trazo> {
    let paso = ancho / 64.0;
    let grosor = paso * (1.0 - 0.42);
    huella
        .iter()
        .flat_map(|b| [b >> 4, b & 15])
        .enumerate()
        .map(|(i, valor)| {
            let altura = alto * (0.07 + 0.93 * f64::from(valor) / 15.0);
            let radio = (grosor / 2.0).min(altura / 2.0);
            rectangulo_redondeado(i as f64 * paso, (alto - altura) / 2.0, grosor, altura, radio)
        })
        .collect()
}

/// Curva que pasa por todos los puntos (Catmull-Rom convertida a Bézier).
fn curva_suave(puntos: &[Punto]) -> Trazo {
    let mut trazo = vec![Mover(puntos[0])];
    for i in 0..puntos.len() - 1 {
        let (p0, p1, p2) = (puntos[i.saturating_sub(1)], puntos[i], puntos[i + 1]);
        let p3 = puntos[(i + 2).min(puntos.len() - 1)];
        trazo.push(Curva(
            (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0),
            (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0),
            p2,
        ));
    }
    trazo
}

/// Línea de firma con una ondulación mínima: un punto por cada byte de la huella.
pub fn hilo(huella: &[u8; 32], ancho: f64) -> Trazo {
    let paso = ancho / 31.0;
    let puntos: Vec<_> =
        huella.iter().enumerate().map(|(i, b)| (i as f64 * paso, (f64::from(*b) / 255.0 - 0.5) * 2.0 * 0.9)).collect();
    curva_suave(&puntos)
}

/// Anillo doble con marcas radiales cuyo largo sale de la semilla de la persona.
pub fn sello(semilla: &[u8; 32], radio: f64) -> [Trazo; 2] {
    const MARCAS: usize = 72;
    let interior = radio * 0.84;
    let banda = radio - interior;
    let mut rayas = Vec::new();
    for i in 0..MARCAS {
        let valor = (semilla[i / 4 % 32] >> (2 * (i % 4))) & 3;
        let largo = banda * (0.3 + 0.16 * f64::from(valor));
        let angulo = 2.0 * PI * i as f64 / MARCAS as f64 - PI / 2.0;
        let inicio = interior + (banda - largo) / 2.0;
        let (s, c) = angulo.sin_cos();
        rayas.extend(polilinea([(c * inicio, s * inicio), (c * (inicio + largo), s * (inicio + largo))]));
    }
    [[circulo(0.0, 0.0, radio), circulo(0.0, 0.0, interior)].concat(), rayas]
}
