//! Conjuntos de Mandelbrot y de Julia como curvas de nivel vectoriales.

use super::formas::{Punto, Trazo, poligono};
use std::f64::consts::PI;
use std::ops::{Add, Mul, Sub};

const ESCAPE: f64 = 4096.0;
const LIMITE: u32 = 110;
const MINIMO: f64 = 0.1;
/// Marca de las celdas que rodean al dibujo.
const NADA: f64 = -1e9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Complejo(pub f64, pub f64);

impl Complejo {
    pub fn unitario(angulo: f64) -> Self {
        Self(angulo.cos(), angulo.sin())
    }
    pub fn modulo(self) -> f64 {
        self.0.hypot(self.1)
    }
    pub fn fase(self) -> f64 {
        self.1.atan2(self.0)
    }
    /// La raíz con parte real positiva.
    pub fn raiz(self) -> Self {
        let r = ((self.modulo() + self.0.abs()) / 2.0).sqrt();
        if r == 0.0 {
            Self(0.0, 0.0)
        } else if self.0 >= 0.0 {
            Self(r, self.1 / (2.0 * r))
        } else {
            Self(self.1.abs() / (2.0 * r), r.copysign(self.1))
        }
    }
}
impl Add for Complejo {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self(self.0 + o.0, self.1 + o.1)
    }
}
impl Sub for Complejo {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self(self.0 - o.0, self.1 - o.1)
    }
}
impl Mul for Complejo {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        Self(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
}
impl Mul<f64> for Complejo {
    type Output = Self;
    fn mul(self, n: f64) -> Self {
        Self(self.0 * n, self.1 * n)
    }
}

/// Punto del borde de la cardioide principal para un giro interno entre 0 y 1, y la dirección hacia afuera.
fn borde_cardioide(giro: f64) -> (Complejo, Complejo) {
    let w = Complejo::unitario(2.0 * PI * giro);
    let borde = w * 0.5 - w * w * 0.25;
    let t = w - w * w;
    let tangente = Complejo(-t.1 / 2.0, t.0 / 2.0);
    let largo = tangente.modulo();
    (borde, Complejo(tangente.1 / largo, -tangente.0 / largo))
}

/// Conteo continuo de iteraciones y distancia al conjunto. Dentro del conjunto la distancia es cero.
///
/// `parametro` indica si se recorre el plano de c (Mandelbrot) o el de z (Julia).
fn escape(z: Complejo, c: Complejo, parametro: bool) -> (f64, f64) {
    let (mut zr, mut zi) = (z.0, z.1);
    let (mut dr, mut di, suma) = if parametro { (0.0, 0.0, 1.0) } else { (1.0, 0.0, 0.0) };
    for n in 0..LIMITE {
        let (rr, ii) = (zr * zr, zi * zi);
        if rr + ii > ESCAPE {
            let modulo = (rr + ii).sqrt();
            let distancia = modulo * modulo.ln() / f64::hypot(dr, di).max(1e-12);
            return (f64::from(n) + 1.0 - ((rr + ii).ln() / ESCAPE.ln()).log2(), distancia);
        }
        (dr, di) = (2.0 * (zr * dr - zi * di) + suma, 2.0 * (zr * di + zi * dr));
        (zr, zi) = (rr - ii + c.0, 2.0 * zr * zi + c.1);
    }
    (f64::from(LIMITE), 0.0)
}

/// Cardioide principal y bulbo de periodo dos, que no necesitan iterarse.
fn interior(c: Complejo) -> bool {
    let (x, y2) = (c.0, c.1 * c.1);
    let q = (x - 0.25).powi(2) + y2;
    q * (q + x - 0.25) <= 0.25 * y2 || (x + 1.0).powi(2) + y2 <= 0.0625
}

struct Campo {
    columnas: usize,
    filas: usize,
    valores: Vec<f64>,
}

impl Campo {
    fn en(&self, i: usize, j: usize) -> f64 {
        self.valores[j * self.columnas + i]
    }

    /// Contornos cerrados de la región con valor mayor o igual al nivel (cuadrados marchantes).
    fn curvas(&self, nivel: f64, paso: f64) -> Trazo {
        const LIBRE: u32 = u32::MAX;
        // Cada lado de la cuadrícula tiene un número: el de su celda por dos, más uno si es vertical.
        let lado = |i: usize, j: usize, vertical: bool| ((j * self.columnas + i) * 2 + usize::from(vertical)) as u32;
        let mut siguiente = vec![LIBRE; self.valores.len() * 2];
        let mut orden = Vec::new();
        for j in 0..self.filas - 1 {
            for i in 0..self.columnas - 1 {
                let caso = u8::from(self.en(i, j) >= nivel)
                    | u8::from(self.en(i + 1, j) >= nivel) << 1
                    | u8::from(self.en(i + 1, j + 1) >= nivel) << 2
                    | u8::from(self.en(i, j + 1) >= nivel) << 3;
                let (n, e, s, o) = (lado(i, j, false), lado(i + 1, j, true), lado(i, j + 1, false), lado(i, j, true));
                let pasos: &[(u32, u32)] = match caso {
                    1 => &[(n, o)],
                    2 => &[(e, n)],
                    3 => &[(e, o)],
                    4 => &[(s, e)],
                    5 => &[(n, o), (s, e)],
                    6 => &[(s, n)],
                    7 => &[(s, o)],
                    8 => &[(o, s)],
                    9 => &[(n, s)],
                    10 => &[(e, n), (o, s)],
                    11 => &[(e, s)],
                    12 => &[(o, e)],
                    13 => &[(n, e)],
                    14 => &[(o, n)],
                    _ => &[],
                };
                for &(desde, hasta) in pasos {
                    siguiente[desde as usize] = hasta;
                    orden.push(desde);
                }
            }
        }

        let cruce = |lado: u32| -> Punto {
            let celda = lado as usize / 2;
            let (i, j) = (celda % self.columnas, celda / self.columnas);
            let a = self.valores[celda];
            let vertical = lado % 2 == 1;
            let b = if vertical { self.en(i, j + 1) } else { self.en(i + 1, j) };
            let t = ((nivel - a) / (b - a)).clamp(0.02, 0.98);
            if vertical { (i as f64, j as f64 + t) } else { (i as f64 + t, j as f64) }
        };
        let mut trazo = Vec::new();
        for inicio in orden.into_iter().rev() {
            let mut lado = std::mem::replace(&mut siguiente[inicio as usize], LIBRE);
            if lado == LIBRE {
                continue; // Ya es parte de otra vuelta.
            }
            let mut puntos = vec![cruce(inicio)];
            while lado != inicio && lado != LIBRE {
                puntos.push(cruce(lado));
                lado = std::mem::replace(&mut siguiente[lado as usize], LIBRE);
            }
            let vecinos = puntos.iter().zip(puntos.iter().cycle().skip(1));
            let area = vecinos.map(|((x1, y1), (x2, y2))| x1 * y2 - x2 * y1).sum::<f64>().abs() / 2.0;
            if area * paso * paso >= MINIMO {
                trazo.extend(poligono(
                    simplificar(&puntos).into_iter().map(|(x, y)| ((x - 1.0) * paso, (y - 1.0) * paso)),
                ));
            }
        }
        trazo
    }
}

/// Quita los puntos que casi no se apartan de la línea entre sus vecinos.
fn simplificar(puntos: &[Punto]) -> Vec<Punto> {
    let mut salida: Vec<Punto> = Vec::with_capacity(puntos.len());
    for (i, &(x, y)) in puntos.iter().enumerate() {
        if let (Some(&(ax, ay)), true) = (salida.last(), puntos.len() > 8) {
            let (bx, by) = puntos[(i + 1) % puntos.len()];
            let largo = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
            let desvio = ((bx - ax) * (ay - y) - (ax - x) * (by - ay)).abs();
            if largo < 3.0 && desvio < 0.12 * largo.max(0.01) {
                continue;
            }
        }
        salida.push((x, y));
    }
    salida
}

/// Lo que se dibuja: bandas de nivel de lejos a cerca, la orla y el conjunto.
pub struct Capas {
    pub bandas: Vec<Trazo>,
    pub orilla: Trazo,
    pub conjunto: Trazo,
}

/// Cómo se recorre el dibujo, en puntos del aviso. `escala` es la parte del plano complejo que ocupa un punto.
pub struct Vista {
    pub escala: f64,
    pub giro: f64,
    pub ancho: f64,
    pub alto: f64,
    pub bandas: usize,
    pub paso: f64,
    pub filo: f64,
    pub orla: f64,
}

impl Vista {
    fn capas(&self, valor: impl Fn(Complejo) -> (f64, f64)) -> Capas {
        let vuelta = Complejo::unitario(self.giro) * self.escala;
        let (columnas, filas) = ((self.ancho / self.paso) as usize + 3, (self.alto / self.paso) as usize + 3);
        let vacio = || Campo { columnas, filas, valores: vec![NADA; columnas * filas] };
        let (mut conteo, mut cercania) = (vacio(), vacio());
        let mut fuera = Vec::new();
        for j in 1..filas - 1 {
            for i in 1..columnas - 1 {
                let (x, y) = ((i - 1) as f64 * self.paso, (j - 1) as f64 * self.paso);
                let (v, d) = valor(Complejo(x - self.ancho / 2.0, self.alto / 2.0 - y) * vuelta);
                // La cercanía se mide en puntos del aviso. Adentro es apenas positiva para interpolar un borde suave.
                let cerca = if d == 0.0 { 0.2 } else { -d / self.escala };
                conteo.valores[j * columnas + i] = v;
                cercania.valores[j * columnas + i] = cerca;
                if cerca < -self.orla {
                    fuera.push(v);
                }
            }
        }
        fuera.sort_by(f64::total_cmp);
        let mut niveles: Vec<f64> = (1..self.bandas)
            .filter_map(|k| fuera.get(fuera.len() * k / self.bandas))
            .map(|v| format!("{v:.3}").parse().expect("es un número"))
            .collect();
        niveles.dedup();
        Capas {
            bandas: niveles.into_iter().map(|n| conteo.curvas(n, self.paso)).collect(),
            orilla: cercania.curvas(-self.orla, self.paso),
            conjunto: cercania.curvas(-self.filo, self.paso),
        }
    }

    pub fn mandelbrot(&self, centro: Complejo) -> Capas {
        self.capas(|p| {
            let c = centro + p;
            if interior(c) { (f64::from(LIMITE), 0.0) } else { escape(Complejo(0.0, 0.0), c, true) }
        })
    }

    pub fn julia(&self, c: Complejo) -> Capas {
        self.capas(|z| escape(z, c, false))
    }
}

/// Centro, acercamiento y giro que le tocan a un documento. `rumbo` es hacia donde crece el bulbo.
pub fn vista_mandelbrot(huella: &[u8; 32], rumbo: f64) -> (Complejo, f64, f64) {
    fn mcd(a: u32, b: u32) -> u32 {
        if b == 0 { a } else { mcd(b, a % b) }
    }
    // Bulbos de la cardioide principal: cada fracción da una forma de brazos distinta.
    let bulbos: Vec<(u32, u32)> =
        (3..10).flat_map(|q| (1..q).filter(move |p| mcd(*p, q) == 1).map(move |p| (p, q))).collect();
    let (p, q) = bulbos[usize::from(huella[0]) % bulbos.len()];
    let (p, q) = (f64::from(p), f64::from(q));
    let (borde, normal) = borde_cardioide(p / q);
    let radio = (PI * p / q).sin() / (q * q);
    let centro = borde + normal * radio;
    let giro = normal.fase() - rumbo + (f64::from(huella[2]) / 255.0 - 0.5) * 0.7;
    (centro + normal * radio * 1.5, radio * (4.8 + f64::from(huella[1]) / 255.0 * 1.4), giro)
}

/// Parámetro apenas fuera de la cardioide, donde el conjunto forma cadenas de espirales.
pub fn punto_julia(semilla: &[u8; 32]) -> Complejo {
    let mut giro = 0.09 + 0.31 * f64::from(u16::from_be_bytes([semilla[0], semilla[1]])) / 65535.0;
    if semilla[2] % 2 == 1 {
        giro = 1.0 - giro;
    }
    let (borde, normal) = borde_cardioide(giro);
    borde + normal * (0.004 + 0.010 * f64::from(semilla[3]) / 255.0)
}
