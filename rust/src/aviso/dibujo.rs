//! Los diseños del aviso, cada uno en sus tres formatos.

use super::formas::{Trazo, circulo, encajar, polilinea, rectangulo_redondeado, transformar};
use super::fractales::{Complejo, Vista, punto_julia, vista_mandelbrot};
use super::lienzo::Fuente::*;
use super::lienzo::{Fuente, Letra, Lienzo, ajustar, letra, medir};
use super::propia::distribucion_real;
use super::{AvisoPersonal, Datos, Diseno, Distribucion, Estilo, FirmaPropia, Formato, Momento, Textos, cielo, formas};
use Formato::{Cuadro, Estandar, Franja};
use sha2::{Digest, Sha256};
use std::f64::consts::PI;

pub fn dibujar<'a>(l: &mut Lienzo<'a>, diseno: &'a Diseno, datos: &'a Datos) {
    let t = Textos::nuevos(datos);
    let a = Aviso { t: &t, datos, formato: diseno.formato, razon: &datos.razon };
    match &diseno.estilo {
        Estilo::Roseta => a.roseta(l),
        Estilo::Mosaico => a.mosaico(l),
        Estilo::Dial => a.dial(l),
        Estilo::Trazo => a.trazo(l),
        Estilo::Mandelbrot => a.mandelbrot(l),
        Estilo::Julia => a.julia(l),
        Estilo::Helecho => a.helecho(l),
        Estilo::Carreta => a.carreta(l),
        Estilo::Cielo => a.cielo(l),
        Estilo::Pulso => a.pulso(l),
        Estilo::Linea => a.linea(l),
        Estilo::Sello => a.sello(l),
        Estilo::Personal { aviso, claro } => a.personal(l, aviso, *claro),
        Estilo::MiFirma(firma) => a.mi_firma(l, firma),
    }
    if datos.muestra {
        let marca = rectangulo_redondeado(l.ancho - 55.0, 1.0, 54.0, 10.0, 2.0);
        l.rellenar_y_delinear(&marca, "#FFFFFF", "#9C2718", 0.6);
        l.texto("VISTA PREVIA", l.ancho - 28.0, 1.0, 10.0, letra(SansNegrita, 6.4, "#9C2718").centrada());
    }
}

struct Aviso<'a> {
    t: &'a Textos,
    datos: &'a Datos,
    formato: Formato,
    razon: &'a str,
}

impl Aviso<'_> {
    /// La misma para todas las firmas de una persona.
    fn semilla(&self) -> [u8; 32] {
        // «ß» es la única letra latina de un nombre que cambia de largo al ignorar mayúsculas.
        let nombre = self.t.nombre.to_lowercase().replace('ß', "ss");
        Sha256::digest(format!("{}|{}|{nombre}", self.datos.tipo, self.datos.identificacion)).into()
    }

    /// Nombre de pila y apellidos en dos líneas del mismo tamaño.
    fn nombre_en_dos(&self, l: &mut Lienzo, x: f64, y: f64, e: Letra, interlineado: f64, primera: Fuente) {
        let arriba = Letra { fuente: primera, ..e };
        let tamano = ajustar(&[&self.t.pila], arriba).min(ajustar(&[&self.t.apellidos], e));
        let alto = tamano * interlineado;
        l.texto(&self.t.pila, x, y, alto, Letra { tamano, ..arriba }.limite(f64::INFINITY));
        l.texto(&self.t.apellidos, x, y + alto, alto, Letra { tamano, ..e }.limite(f64::INFINITY));
    }

    fn leyenda_e_identificacion(&self) -> String {
        format!("{}. {}", self.t.leyenda, self.t.identificacion)
    }

    /// Franja: el nombre y dos líneas de detalle.
    fn texto_franja(&self, l: &mut Lienzo, x: f64, nombre: Letra, detalle: Letra) {
        l.texto(&self.t.nombre, x, 4.0, 14.0, nombre);
        l.lineas(&[&self.leyenda_e_identificacion(), &self.t.momento], x, 19.0, 8.0, detalle);
    }

    /// Cuadro: tres líneas de detalle.
    fn detalle_cuadro(&self, l: &mut Lienzo, x: f64, y: f64, alto: f64, detalle: Letra) {
        l.lineas(&[self.t.leyenda, &self.t.identificacion, &self.t.momento_corto], x, y, alto, detalle);
    }

    /// Estándar: identificación, momento y razón.
    fn detalle_estandar(&self, l: &mut Lienzo, x: f64, y: f64, detalle: Letra) {
        l.lineas(&[&self.t.identificacion, &self.t.momento, self.razon], x, y, 9.2, detalle);
    }

    fn roseta(&self, l: &mut Lienzo) {
        const TEXTO: &str = "#0E2B2A";
        const TENUE: &str = "#2F4D4B";
        let semilla = self.semilla();
        let (exterior, interior) = (formas::roseta(&semilla, false), formas::roseta(&semilla, true));
        l.rectangulo(0.0, 0.0, l.ancho, l.alto, "#F2F7F5");
        let dibujar = |l: &mut Lienzo, x: f64, y: f64, escala: f64| {
            l.delinear(&transformar(&exterior, x, y, escala), "#0F6B66", 0.4);
            l.delinear(&transformar(&interior, x, y, escala), "#C0305F", 0.4);
        };
        match self.formato {
            Estandar => {
                l.delinear(&transformar(&interior, 262.0, 92.0, 1.1), "#C5DBD8", 0.33);
                dibujar(l, 46.0, 48.0, 1.2);
                l.texto(self.t.leyenda, 118.0, 11.0, 8.0, letra(SansMedia, 7.0, "#0B5A56"));
                let nombre = letra(SansNegrita, 18.0, TEXTO).limite(140.0).espaciado(-0.02);
                self.nombre_en_dos(l, 118.0, 22.0, nombre, 1.02, Sans);
                self.detalle_estandar(l, 118.0, 61.0, letra(Sans, 7.0, TENUE).limite(140.0));
            }
            Franja => {
                dibujar(l, 32.0, 20.0, 1.06);
                let nombre = letra(SansNegrita, 13.0, TEXTO).limite(166.0).espaciado(-0.01);
                self.texto_franja(l, 92.0, nombre, letra(Sans, 6.2, TENUE).limite(166.0));
            }
            Cuadro => {
                dibujar(l, 60.0, 22.0, 1.06);
                l.rectangulo(0.0, 67.0, 120.0, 53.0, "#F2F7F5");
                let nombre = letra(SansNegrita, 12.0, TEXTO).limite(108.0).espaciado(-0.01).centrada();
                l.texto(&self.t.nombre, 60.0, 70.0, 13.0, nombre);
                self.detalle_cuadro(l, 60.0, 86.0, 8.0, letra(Sans, 6.6, TENUE).limite(108.0).centrada());
            }
        }
    }

    fn mosaico(&self, l: &mut Lienzo) {
        const PALETA: [&str; 5] = ["#15171C", "#E9ECEF", "#2148D8", "#F2502B", "#F7B92E"];
        const TINTA: &str = "#15171C";
        const TENUE: &str = "#444953";
        l.rectangulo(0.0, 0.0, l.ancho, l.alto, "#FFFFFF");
        let (filas, escala) = match self.formato {
            Estandar => (4, 1.0),
            Franja => (2, 20.0 / 24.0),
            Cuadro => (2, 30.0 / 24.0),
        };
        for (color, trazo) in formas::mosaico(&self.datos.huella, filas) {
            // El borde del mismo color cubre las uniones entre piezas.
            l.rellenar_y_delinear(&transformar(&trazo, 0.0, 0.0, escala), PALETA[color], PALETA[color], 0.25);
        }
        match self.formato {
            Estandar => {
                let nombre = letra(ArchivoAncha, 17.0, TINTA).limite(152.0).espaciado(-0.02);
                self.nombre_en_dos(l, 107.0, 8.0, nombre, 1.02, ArchivoAncha);
                let documento = format!("{}. Documento {}", self.t.leyenda_corta, self.t.corta);
                let mut detalle = vec![self.t.momento.as_str(), self.razon, &documento];
                detalle.retain(|d| !d.is_empty());
                let arriba = 88.0 - 9.2 * (detalle.len() + 1) as f64;
                l.texto(&self.t.identificacion, 107.0, arriba, 9.2, letra(ArchivoMedia, 7.0, TINTA));
                l.lineas(&detalle, 107.0, arriba + 9.2, 9.2, letra(Archivo, 7.0, TENUE).limite(152.0));
            }
            Franja => {
                let nombre = letra(ArchivoAncha, 13.0, TINTA).limite(168.0).espaciado(-0.01);
                self.texto_franja(l, 90.0, nombre, letra(Archivo, 6.2, TENUE).limite(168.0));
            }
            Cuadro => {
                let nombre = letra(ArchivoAncha, 13.0, TINTA).limite(106.0).espaciado(-0.02);
                self.nombre_en_dos(l, 7.0, 64.5, nombre, 1.0, ArchivoAncha);
                self.detalle_cuadro(l, 7.0, 93.0, 7.4, letra(Archivo, 6.2, TENUE).limite(106.0));
            }
        }
    }

    fn dial(&self, l: &mut Lienzo) {
        const TINTA: &str = "#15171C";
        const TENUE: &str = "#444953";
        const APAGADA: &str = "#5B606B";
        const CLARO: &str = "#C9CCD3";
        const BLANCO: &str = "#FFFFFF";
        let t = self.t;
        let tono = match t.minutos.unwrap_or(0) {
            0..360 => "#8E9BFF",
            360..600 => "#FFB547",
            600..960 => "#FF7A45",
            960..1140 => "#FF5C7A",
            _ => "#8E9BFF",
        };
        let hora = letra(ArchivoCondensada, if t.movil { 19.0 } else { 25.0 }, BLANCO);
        if self.formato == Franja {
            l.rectangulo(0.0, 0.0, l.ancho, l.alto, TINTA);
            let [encendidas, apagadas] = formas::marcas_regla(t.minutos, 10.0, 246.0);
            l.delinear(&apagadas, APAGADA, 0.9);
            l.delinear(&encendidas, tono, 1.5);
            l.texto(&t.hora_corta, 10.0, 13.0, 22.0, hora);
            l.texto(&t.nombre, 70.0, 13.0, 13.0, letra(ArchivoAngosta, 12.5, BLANCO).limite(188.0));
            let detalle = if t.movil {
                format!("{}. {}", t.identificacion, t.momento_corto)
            } else {
                format!("{}, {}", self.leyenda_e_identificacion(), t.fecha)
            };
            l.texto(&detalle, 70.0, 27.0, 7.0, letra(Archivo, 6.4, CLARO).limite(188.0));
            return;
        }

        let centro = if self.formato == Estandar { 48.0 } else { 60.0 };
        let escala = centro / 48.0;
        l.rellenar(&circulo(centro, centro, 47.0 * escala), TINTA);
        let [encendidas, apagadas, aguja] =
            formas::marcas_dial(t.minutos).map(|m| transformar(&m, centro, centro, escala));
        l.delinear(&apagadas, APAGADA, 0.9 * escala);
        l.delinear(&encendidas, tono, 1.5 * escala);
        l.delinear_redondo(&aguja, BLANCO, 2.6 * escala);
        if self.formato == Estandar {
            l.texto(&t.hora_corta, 48.0, 33.0, 22.0, hora.centrada());
            l.texto(t.bajo_hora, 48.0, 55.0, 8.0, letra(Archivo, 6.4, CLARO).centrada());
            l.texto(t.leyenda, 108.0, 13.0, 8.0, letra(Archivo, 7.0, TENUE));
            let nombre = letra(ArchivoAngosta, 18.0, TINTA).limite(150.0).espaciado(-0.01);
            self.nombre_en_dos(l, 108.0, 24.0, nombre, 1.04, ArchivoAngosta);
            let momento = if t.movil { &t.momento } else { &t.fecha };
            let detalle = letra(Archivo, 7.0, TENUE).limite(150.0);
            l.lineas(&[&t.identificacion, momento, self.razon], 108.0, 63.0, 9.2, detalle);
        } else {
            let marca = if t.movil { "Firma con" } else { "Firmado" };
            l.texto(marca, 60.0, 22.0, 7.0, letra(Archivo, 5.8, CLARO).centrada());
            l.texto(&t.hora_corta, 60.0, 28.0, 22.0, hora.centrada());
            let nombre = letra(ArchivoAngosta, 10.5, BLANCO).limite(66.0).centrada();
            self.nombre_en_dos(l, 60.0, 52.0, nombre, 1.05, ArchivoAngosta);
            let fecha = match self.datos.momento {
                Momento::Solicitud(_) => format!("Solicitud {}", t.fecha),
                _ => t.fecha.clone(),
            };
            let detalle = letra(Archivo, 5.8, CLARO).limite(62.0).centrada();
            l.lineas(&[&self.datos.identificacion, &fecha], 60.0, 75.0, 7.0, detalle);
        }
    }

    fn trazo(&self, l: &mut Lienzo) {
        const TINTA: &str = "#171A4A";
        const TENUE: &str = "#3E4166";
        const PLUMA: &str = "#2B32CF";
        let t = self.t;
        let (ancho, alto, lineas, fina, gruesa) = match self.formato {
            Estandar => (266.0, 60.0, 12, 0.42, 1.3),
            Franja => (96.0, 40.0, 8, 0.36, 1.0),
            Cuadro => (120.0, 62.0, 10, 0.4, 1.2),
        };
        let cinta = formas::trazo_nombre(&t.nombre, ancho, alto, lineas);
        l.delinear_redondo(&cinta[1..].concat(), PLUMA, fina);
        l.delinear_redondo(&cinta[0], PLUMA, gruesa);
        match self.formato {
            Estandar => {
                let nombre = letra(SansNegrita, 19.0, TINTA).limite(256.0).espaciado(-0.025);
                l.texto(&t.nombre, 4.0, 58.0, 20.0, nombre);
                let detalle = format!("{}{}{}", t.identificacion, if t.movil { ". " } else { ", " }, t.momento);
                let mut razon = self.razon.chars();
                let leyenda = match razon.next() {
                    Some(c) => format!("{}: {}{}", t.leyenda, c.to_lowercase(), razon.as_str()),
                    None => t.leyenda.to_string(),
                };
                l.lineas(&[&detalle, &leyenda], 4.0, 78.0, 8.0, letra(Sans, 6.8, TENUE).limite(256.0));
            }
            Franja => {
                let nombre = letra(SansNegrita, 13.0, TINTA).limite(158.0).espaciado(-0.02);
                self.texto_franja(l, 102.0, nombre, letra(Sans, 6.0, TENUE).limite(158.0));
            }
            Cuadro => {
                let nombre = letra(SansNegrita, 16.0, TINTA).limite(112.0).espaciado(-0.025);
                self.nombre_en_dos(l, 4.0, 63.0, nombre, 1.0, SansNegrita);
                self.detalle_cuadro(l, 4.0, 95.5, 7.6, letra(Sans, 6.4, TENUE).limite(112.0));
            }
        }
    }

    fn mandelbrot(&self, l: &mut Lienzo) {
        // Bandas de lejos a cerca, orla, conjunto y texto secundario.
        type Paleta = ([&'static str; 8], &'static str, &'static str, &'static str);
        #[rustfmt::skip]
        const PALETAS: [Paleta; 4] = [
            (["#0A1128", "#10204A", "#17356F", "#215197", "#3576BE", "#62A2DC", "#A4D0F0", "#E3F2FB"], "#FFB53A", "#050916", "#B4C6DE"),
            (["#180B24", "#2B1140", "#471A5E", "#6C2476", "#9A3082", "#CB4C82", "#F08383", "#FFD0B0"], "#FFF1C9", "#0C0413", "#D8BFDB"),
            (["#06201E", "#0A3431", "#0F4E48", "#176E62", "#2B947C", "#5DBB95", "#A3DDB4", "#E6F7DA"], "#FF8A5C", "#031110", "#AFD0C6"),
            (["#1F0D08", "#3A150B", "#5F1F0D", "#8C300F", "#BE4C13", "#E8761F", "#FBAE48", "#FFE3A1"], "#FFFBE6", "#100503", "#E3C3B0"),
        ];
        const BLANCO: &str = "#FFFFFF";
        let huella = &self.datos.huella;
        let (bandas, orla, interior, tenue) = PALETAS[usize::from(huella[3]) % PALETAS.len()];
        let (ancho, alto, rumbo): (f64, f64, f64) = match self.formato {
            Estandar => (134.0, 96.0, 0.0),
            Franja => (92.0, 40.0, 0.0),
            Cuadro => (120.0, 70.0, PI / 2.0),
        };
        let (centro, vista, giro) = vista_mandelbrot(huella, rumbo);
        let capas = Vista {
            escala: vista / ancho.min(alto) * 1.15,
            giro,
            ancho,
            alto,
            bandas: 8,
            paso: if self.formato == Estandar { 0.5 } else { 0.42 },
            filo: 0.16,
            orla: 0.6,
        }
        .mandelbrot(centro);
        l.rectangulo(0.0, 0.0, l.ancho, l.alto, bandas[0]);
        for (capa, color) in capas.bandas.iter().zip(&bandas[1..]) {
            l.rellenar(capa, color);
        }
        l.rellenar(&capas.orilla, orla);
        l.rellenar(&capas.conjunto, interior);
        match self.formato {
            Estandar => {
                l.rectangulo(134.0, 0.0, 132.0, 96.0, bandas[0]);
                l.texto(self.t.leyenda, 144.0, 12.0, 8.0, letra(SansMedia, 7.0, orla));
                let nombre = letra(Titular, 17.0, BLANCO).limite(112.0).espaciado(-0.02);
                self.nombre_en_dos(l, 144.0, 24.0, nombre, 1.02, Titular);
                self.detalle_estandar(l, 144.0, 62.0, letra(Sans, 7.0, tenue).limite(114.0));
            }
            Franja => {
                l.rectangulo(92.0, 0.0, 174.0, 40.0, bandas[0]);
                let nombre = letra(Titular, 12.5, BLANCO).limite(158.0).espaciado(-0.01);
                self.texto_franja(l, 100.0, nombre, letra(Sans, 6.2, tenue).limite(158.0));
            }
            Cuadro => {
                l.rectangulo(0.0, 69.0, 120.0, 51.0, interior);
                let nombre = letra(Titular, 11.5, BLANCO).limite(108.0).espaciado(-0.01).centrada();
                l.texto(&self.t.nombre, 60.0, 73.0, 13.0, nombre);
                self.detalle_cuadro(l, 60.0, 89.0, 8.0, letra(Sans, 6.6, tenue).limite(108.0).centrada());
            }
        }
    }

    fn julia(&self, l: &mut Lienzo) {
        // Orla, conjunto y texto secundario.
        const PALETAS: [[&str; 3]; 4] = [
            ["#F26B4E", "#3A1048", "#5B4563"],
            ["#E9A11B", "#0D3557", "#3F5669"],
            ["#2E8C9A", "#6B1420", "#6B4A48"],
            ["#D9582B", "#123F2C", "#41594D"],
        ];
        let semilla = self.semilla();
        let [orla, tinta, tenue] = PALETAS[usize::from(semilla[4]) % PALETAS.len()];
        let c = punto_julia(&semilla);
        // El punto fijo marca el extremo, que se acuesta sobre la horizontal.
        let punta = (Complejo(1.0, 0.0) + (Complejo(1.0, 0.0) - c * 4.0).raiz()) * 0.5;
        let (ancho, alto) = match self.formato {
            Estandar => (136.0, 92.0),
            Franja => (90.0, 37.0),
            Cuadro => (112.0, 64.0),
        };
        let dibujo = if self.formato == Estandar { 150.0 } else { 104.0 };
        let radio = (1.0 + (1.0 + 4.0 * c.modulo()).sqrt()) / 2.0;
        let capas = Vista {
            escala: 2.04 * radio / dibujo,
            giro: punta.fase() + 0.12,
            ancho: dibujo,
            alto: dibujo,
            bandas: 2,
            paso: 0.5,
            filo: 0.14,
            orla: 0.5,
        }
        .julia(c);
        let (x, y) = if self.formato == Cuadro { (4.0, 3.0) } else { (2.0, (l.alto - alto) / 2.0) };
        let mut trazos = [capas.orilla, capas.conjunto];
        encajar(&mut trazos, (x, y, ancho, alto), false);
        l.rellenar(&trazos[0], orla);
        l.rellenar(&trazos[1], tinta);
        match self.formato {
            Estandar => {
                l.texto(self.t.leyenda, 146.0, 12.0, 8.0, letra(SansMedia, 7.0, tenue));
                let nombre = letra(SansNegrita, 18.0, tinta).limite(114.0).espaciado(-0.02);
                self.nombre_en_dos(l, 146.0, 23.0, nombre, 1.02, Sans);
                self.detalle_estandar(l, 146.0, 62.0, letra(Sans, 7.0, tenue).limite(116.0));
            }
            Franja => {
                let nombre = letra(SansNegrita, 13.0, tinta).limite(162.0).espaciado(-0.01);
                self.texto_franja(l, 98.0, nombre, letra(Sans, 6.2, tenue).limite(162.0));
            }
            Cuadro => {
                let nombre = letra(SansNegrita, 12.0, tinta).limite(110.0).espaciado(-0.01).centrada();
                l.texto(&self.t.nombre, 60.0, 70.0, 13.0, nombre);
                self.detalle_cuadro(l, 60.0, 86.0, 8.0, letra(Sans, 6.6, tenue).limite(110.0).centrada());
            }
        }
    }

    fn helecho(&self, l: &mut Lienzo) {
        // Hoja, nervio, texto y texto secundario.
        const PALETAS: [[&str; 4]; 4] = [
            ["#2F8552", "#174A2D", "#12301F", "#45604F"],
            ["#6E7F1F", "#3D4710", "#2B310F", "#575B3E"],
            ["#1C7F83", "#0D4548", "#0B3234", "#43605F"],
            ["#B0561F", "#5E2A0C", "#3B1D0D", "#6B5143"],
        ];
        let semilla = self.semilla();
        let [hoja, nervio, texto, tenue] = PALETAS[usize::from(semilla[7]) % PALETAS.len()];
        let (caja, acostado, grosor) = match self.formato {
            Estandar => ((4.0, 2.0, 92.0, 92.0), false, 1.3),
            Franja => ((3.0, 1.0, 92.0, 38.0), true, 0.8),
            Cuadro => ((4.0, 1.0, 112.0, 62.0), true, 1.0),
        };
        let mut trazos = formas::helecho(&semilla, 110.0);
        encajar(&mut trazos, caja, acostado);
        let [tallo, nervios, hojas] = trazos;
        l.rellenar(&hojas, hoja);
        l.delinear(&nervios, nervio, grosor * 0.28);
        l.delinear_redondo(&tallo, nervio, grosor);
        match self.formato {
            Estandar => {
                l.texto(self.t.leyenda, 108.0, 12.0, 8.0, letra(SansMedia, 7.0, hoja));
                let nombre = letra(SansNegrita, 18.0, texto).limite(150.0).espaciado(-0.02);
                self.nombre_en_dos(l, 108.0, 23.0, nombre, 1.02, Sans);
                self.detalle_estandar(l, 108.0, 62.0, letra(Sans, 7.0, tenue).limite(150.0));
            }
            Franja => {
                let nombre = letra(SansNegrita, 13.0, texto).limite(158.0).espaciado(-0.01);
                self.texto_franja(l, 102.0, nombre, letra(Sans, 6.2, tenue).limite(158.0));
            }
            Cuadro => {
                let nombre = letra(SansNegrita, 14.5, texto).limite(108.0).espaciado(-0.02);
                self.nombre_en_dos(l, 6.0, 64.0, nombre, 1.0, Sans);
                self.detalle_cuadro(l, 6.0, 94.5, 7.8, letra(Sans, 6.4, tenue).limite(108.0));
            }
        }
    }

    fn carreta(&self, l: &mut Lienzo) {
        const PALETA: [&str; 6] = ["#1A1830", "#E85D1F", "#C21F3A", "#1F5FA8", "#F5B321", "#FFF8EC"];
        const TINTA: &str = PALETA[0];
        const TENUE: &str = "#4C4658";
        l.rectangulo(0.0, 0.0, l.ancho, l.alto, "#FFFFFF");
        let (x, y, escala) = match self.formato {
            Estandar => (214.0, 48.0, 1.32),
            Franja => (228.0, 20.0, 0.98),
            Cuadro => (60.0, 16.0, 1.1),
        };
        for (color, trazo) in formas::carreta(&self.semilla()) {
            l.rellenar(&transformar(&trazo, x, y, escala), PALETA[color]);
        }
        match self.formato {
            Estandar => {
                l.texto(self.t.leyenda, 10.0, 12.0, 8.0, letra(ArchivoMedia, 7.0, PALETA[2]));
                let nombre = letra(ArchivoAncha, 17.0, TINTA).limite(132.0).espaciado(-0.02);
                self.nombre_en_dos(l, 10.0, 24.0, nombre, 1.02, ArchivoAncha);
                self.detalle_estandar(l, 10.0, 61.0, letra(Archivo, 7.0, TENUE).limite(134.0));
            }
            Franja => {
                let nombre = letra(ArchivoAncha, 13.0, TINTA).limite(164.0).espaciado(-0.01);
                self.texto_franja(l, 8.0, nombre, letra(Archivo, 6.2, TENUE).limite(164.0));
            }
            Cuadro => {
                let nombre = letra(ArchivoAncha, 11.0, TINTA).limite(110.0).espaciado(-0.02).centrada();
                l.texto(&self.t.nombre, 60.0, 71.0, 13.0, nombre);
                self.detalle_cuadro(l, 60.0, 87.0, 8.0, letra(Archivo, 6.4, TENUE).limite(108.0).centrada());
            }
        }
    }

    fn cielo(&self, l: &mut Lienzo) {
        const NOCHE: &str = "#080D24";
        const LINEA: &str = "#5B72BE";
        const TENUE: &str = "#B9C3E2";
        const ORO: &str = "#FFDB8A";
        const BLANCO: &str = "#FFFFFF";
        l.rectangulo(0.0, 0.0, l.ancho, l.alto, NOCHE);
        let (x, y, radio): (f64, f64, f64) = match self.formato {
            Estandar => (48.0, 48.0, 44.0),
            Franja => (46.0, 20.0, 62.0),
            Cuadro => (60.0, 34.0, 70.0),
        };
        l.rellenar_y_delinear(&circulo(x, y, radio), "#101A42", LINEA, 0.5);
        let instante = match self.datos.momento {
            Momento::Firma(s) | Momento::Solicitud(s) => s,
            Momento::PorDefinir => cielo::EPOCA,
        };
        let (estrellas, segmentos) = cielo::cielo(instante);
        let punto = |(a, b): (f64, f64)| (x + radio * a, y + radio * b);
        let lineas: Trazo = segmentos.into_iter().flat_map(|s| polilinea(s.map(punto))).collect();
        l.delinear(&lineas, LINEA, 0.3);
        let tamano = (radio / 44.0).powf(0.35);
        for (brillantes, color) in [(false, BLANCO), (true, ORO)] {
            let elegidas = estrellas.iter().filter(|(_, _, m)| (*m < 1.6) == brillantes);
            l.circulos(elegidas.map(|(a, b, m)| (punto((*a, *b)), (1.3 - 0.25 * m).max(0.2) * tamano)), color);
        }
        match self.formato {
            Estandar => {
                l.texto(self.t.leyenda, 106.0, 12.0, 8.0, letra(SansMedia, 7.0, ORO));
                let nombre = letra(SansNegrita, 18.0, BLANCO).limite(150.0).espaciado(-0.02);
                self.nombre_en_dos(l, 106.0, 23.0, nombre, 1.02, Sans);
                self.detalle_estandar(l, 106.0, 62.0, letra(Sans, 7.0, TENUE).limite(150.0));
            }
            Franja => {
                l.rectangulo(92.0, 0.0, 174.0, 40.0, NOCHE);
                let nombre = letra(SansNegrita, 13.0, BLANCO).limite(158.0).espaciado(-0.01);
                self.texto_franja(l, 100.0, nombre, letra(Sans, 6.2, TENUE).limite(158.0));
            }
            Cuadro => {
                l.rectangulo(0.0, 68.0, 120.0, 52.0, NOCHE);
                let nombre = letra(SansNegrita, 12.0, BLANCO).limite(108.0).espaciado(-0.01).centrada();
                l.texto(&self.t.nombre, 60.0, 71.0, 13.0, nombre);
                self.detalle_cuadro(l, 60.0, 87.0, 8.0, letra(Sans, 6.6, TENUE).limite(108.0).centrada());
            }
        }
    }

    fn pulso(&self, l: &mut Lienzo) {
        const TINTA: &str = "#15171C";
        const TENUE: &str = "#4A4F59";
        const SENAL: &str = "#E0341C";
        let t = self.t;
        let (x, y, ancho, alto) = match self.formato {
            Estandar => (6.0, 6.0, 254.0, 40.0),
            Franja => (4.0, 5.0, 104.0, 30.0),
            Cuadro => (6.0, 6.0, 108.0, 46.0),
        };
        let barras: Vec<Trazo> =
            formas::pulso(&self.datos.huella, ancho, alto).iter().map(|b| transformar(b, x, y, 1.0)).collect();
        // Las barras de color son los dígitos que el aviso escribe.
        l.rellenar(&barras[4..60].concat(), TINTA);
        l.rellenar(&[&barras[..4], &barras[60..]].concat().concat(), SENAL);
        match self.formato {
            Estandar => {
                let nombre = letra(SansNegrita, 17.0, TINTA).limite(196.0).espaciado(-0.02);
                l.texto(&t.nombre, 6.0, 50.0, 18.0, nombre);
                let ancho = medir(&t.corta, MonoNegrita, 8.0, 0.0);
                l.texto(&t.corta, 260.0 - ancho, 50.0, 18.0, letra(MonoNegrita, 8.0, SENAL));
                let detalle = letra(Sans, 7.0, TENUE).limite(254.0);
                l.lineas(&[&self.leyenda_e_identificacion(), &self.momento_y_razon()], 6.0, 71.0, 9.2, detalle);
            }
            Franja => {
                let nombre = letra(SansNegrita, 12.5, TINTA).limite(144.0).espaciado(-0.01);
                l.texto(&t.nombre, 116.0, 3.0, 14.0, nombre);
                let detalle = letra(Sans, 6.0, TENUE).limite(144.0);
                l.lineas(&[&self.leyenda_e_identificacion(), &t.momento], 116.0, 17.0, 7.6, detalle);
                l.texto(&t.corta, 116.0, 32.0, 6.0, letra(MonoNegrita, 5.4, SENAL));
            }
            Cuadro => {
                let nombre = letra(SansNegrita, 14.0, TINTA).limite(108.0).espaciado(-0.02);
                self.nombre_en_dos(l, 6.0, 56.0, nombre, 1.0, SansNegrita);
                self.detalle_cuadro(l, 6.0, 85.5, 7.6, letra(Sans, 6.4, TENUE).limite(108.0));
                l.texto(&t.corta, 6.0, 109.0, 8.0, letra(MonoNegrita, 6.4, SENAL));
            }
        }
    }

    fn momento_y_razon(&self) -> String {
        if self.razon.is_empty() { self.t.momento.clone() } else { format!("{}. {}", self.t.momento, self.razon) }
    }

    fn linea(&self, l: &mut Lienzo) {
        const TINTA: &str = "#1F242E";
        const TENUE: &str = "#4F5662";
        let t = self.t;
        let regla = |l: &mut Lienzo, x: f64, y: f64, ancho: f64| {
            let hilo = transformar(&formas::hilo(&self.datos.huella, ancho), x, y, 1.0);
            l.delinear_redondo(&hilo, TINTA, 0.55);
            l.rellenar(&circulo(x + ancho, y, 1.4), TINTA);
        };
        match self.formato {
            Estandar => {
                let nombre = letra(SansMedia, 19.0, TINTA).limite(254.0).espaciado(-0.02);
                l.texto(&t.nombre, 6.0, 12.0, 22.0, nombre);
                regla(l, 6.0, 41.0, 252.0);
                let detalle = letra(Sans, 7.0, TENUE).limite(210.0);
                l.lineas(&[&self.leyenda_e_identificacion(), &t.momento, self.razon], 6.0, 48.0, 9.2, detalle);
                l.texto(&t.corta, 260.0 - medir(&t.corta, Mono, 6.4, 0.0), 48.0, 9.2, letra(Mono, 6.4, TENUE));
            }
            Franja => {
                let nombre = letra(SansMedia, 13.0, TINTA).limite(258.0).espaciado(-0.01);
                l.texto(&t.nombre, 4.0, 2.0, 15.0, nombre);
                regla(l, 4.0, 21.0, 256.0);
                let detalle = format!("{}. {}", self.leyenda_e_identificacion(), t.momento_corto);
                l.texto(&detalle, 4.0, 26.0, 8.0, letra(Sans, 6.2, TENUE).limite(220.0));
                l.texto(&t.corta, 262.0 - medir(&t.corta, Mono, 5.6, 0.0), 26.0, 8.0, letra(Mono, 5.6, TENUE));
            }
            Cuadro => {
                let nombre = letra(SansMedia, 16.0, TINTA).limite(108.0).espaciado(-0.02);
                self.nombre_en_dos(l, 6.0, 22.0, nombre, 1.02, SansMedia);
                regla(l, 6.0, 60.0, 106.0);
                self.detalle_cuadro(l, 6.0, 67.0, 8.4, letra(Sans, 6.6, TENUE).limite(108.0));
                l.texto(&t.corta, 6.0, 96.0, 8.4, letra(Mono, 6.0, TENUE));
            }
        }
    }

    fn sello(&self, l: &mut Lienzo) {
        const TINTA: &str = "#26344A";
        const TENUE: &str = "#4F5A6B";
        let t = self.t;
        let semilla = self.semilla();
        let iniciales: String = [&t.pila, &t.apellidos].iter().filter_map(|p| p.chars().next()).collect();
        let iniciales = iniciales.to_uppercase();
        let dibujar = |l: &mut Lienzo, x: f64, y: f64, radio: f64, tamano: f64| {
            let [anillos, rayas] = formas::sello(&semilla, radio);
            l.delinear(&transformar(&anillos, x, y, 1.0), TINTA, 0.5);
            l.delinear(&transformar(&rayas, x, y, 1.0), TINTA, 0.45);
            let estilo = letra(Titular, tamano, TINTA).espaciado(0.02).centrada();
            l.texto(&iniciales, x, y - tamano * 0.62, tamano * 1.24, estilo);
        };
        match self.formato {
            Estandar => {
                dibujar(l, 48.0, 48.0, 40.0, 21.0);
                l.texto(t.leyenda, 102.0, 12.0, 8.0, letra(SansMedia, 7.0, TENUE));
                let nombre = letra(SansMedia, 17.0, TINTA).limite(156.0).espaciado(-0.02);
                self.nombre_en_dos(l, 102.0, 23.0, nombre, 1.02, SansMedia);
                self.detalle_estandar(l, 102.0, 61.0, letra(Sans, 7.0, TENUE).limite(156.0));
            }
            Franja => {
                dibujar(l, 20.0, 20.0, 17.0, 9.0);
                let nombre = letra(SansMedia, 13.0, TINTA).limite(214.0).espaciado(-0.01);
                self.texto_franja(l, 46.0, nombre, letra(Sans, 6.2, TENUE).limite(214.0));
            }
            Cuadro => {
                dibujar(l, 60.0, 34.0, 29.0, 15.0);
                let nombre = letra(SansMedia, 11.5, TINTA).limite(110.0).espaciado(-0.01).centrada();
                l.texto(&t.nombre, 60.0, 70.0, 13.0, nombre);
                self.detalle_cuadro(l, 60.0, 85.0, 8.0, letra(Sans, 6.4, TENUE).limite(110.0).centrada());
            }
        }
    }

    fn mi_firma<'a>(&self, l: &mut Lienzo<'a>, firma: &'a FirmaPropia) {
        const TINTA: &str = "#1F242E";
        const TENUE: &str = "#4F5662";
        let (x, y, ancho, alto) = firma.ubicar(self.formato);
        l.imagen(&firma.imagen, x, y, ancho, alto);
        let t = self.t;
        match (self.formato, distribucion_real(self.formato, firma.ajustes.distribucion)) {
            (Estandar, Distribucion::Arriba) => {
                let nombre = letra(SansMedia, 15.0, TINTA).limite(254.0).espaciado(-0.02);
                l.texto(&t.nombre, 6.0, 55.0, 18.0, nombre);
                let detalle = letra(Sans, 7.0, TENUE).limite(254.0);
                l.lineas(&[&self.leyenda_e_identificacion(), &self.momento_y_razon()], 6.0, 74.0, 9.2, detalle);
            }
            (Estandar, Distribucion::Izquierda) => {
                l.texto(t.leyenda, 128.0, 12.0, 8.0, letra(SansMedia, 7.0, TENUE));
                let nombre = letra(SansMedia, 16.0, TINTA).limite(132.0).espaciado(-0.02);
                self.nombre_en_dos(l, 128.0, 23.0, nombre, 1.02, SansMedia);
                self.detalle_estandar(l, 128.0, 60.0, letra(Sans, 7.0, TENUE).limite(132.0));
            }
            (Franja, _) => {
                let nombre = letra(SansMedia, 12.5, TINTA).limite(156.0).espaciado(-0.01);
                self.texto_franja(l, 104.0, nombre, letra(Sans, 6.2, TENUE).limite(156.0));
            }
            (Cuadro, _) => {
                let nombre = letra(SansMedia, 14.0, TINTA).limite(108.0).espaciado(-0.02);
                self.nombre_en_dos(l, 6.0, 62.0, nombre, 1.02, SansMedia);
                self.detalle_cuadro(l, 6.0, 92.0, 8.0, letra(Sans, 6.4, TENUE).limite(108.0));
            }
        }
    }

    fn personal(&self, l: &mut Lienzo, perfil: &AvisoPersonal, claro: bool) {
        let paleta = if claro { &perfil.claro } else { &perfil.oscuro };
        let (texto, tenue, via, senal) = (&paleta.texto, &paleta.tenue, &paleta.via, &perfil.acento);
        let (t, cadena) = (self.t, &self.datos.cadena);
        l.rectangulo(0.0, 0.0, l.ancho, l.alto, &paleta.papel);
        let paso = if self.formato == Franja { 10 } else { 12 };
        let mut rejilla = Vec::new();
        for x in (0..l.ancho as u32).step_by(paso).map(f64::from) {
            rejilla.extend(polilinea([(x + 0.25, 0.0), (x + 0.25, l.alto)]));
        }
        for y in (0..l.alto as u32).step_by(paso).map(f64::from) {
            rejilla.extend(polilinea([(0.0, y + 0.25), (l.ancho, y + 0.25)]));
        }
        l.delinear(&rejilla, &paleta.cuadricula, 0.5);

        let monograma = |l: &mut Lienzo, x: f64, y: f64, lado: f64| {
            l.rectangulo(x, y, lado, lado, senal);
            l.rellenar(&transformar(&perfil.marca, x, y, lado / 450.0), &perfil.tinta_marca);
        };
        let nodos = |l: &mut Lienzo, puntos: Vec<(f64, f64)>, titular: (f64, f64), radio, radio_titular, borde| {
            l.rellenar(&circulo(titular.0, titular.1, radio_titular * 1.8), &paleta.halo);
            let mut trazo: Trazo = puntos.into_iter().flat_map(|(x, y)| circulo(x, y, radio)).collect();
            trazo.extend(circulo(titular.0, titular.1, radio_titular));
            l.rellenar_y_delinear(&trazo, senal, &perfil.contorno, borde);
        };

        if self.formato == Franja {
            monograma(l, 8.0, 8.0, 24.0);
            l.delinear(&polilinea([(40.0, 8.0), (266.0, 8.0)]), via, 0.8);
            l.delinear(&polilinea([(40.0, 8.0), (250.0, 8.0)]), senal, 1.2);
            let cantidad = cadena.len() as f64;
            let puntos = (0..cadena.len()).map(|i| (40.0 + 210.0 * (i as f64 + 0.5) / (cantidad + 0.5), 8.0));
            nodos(l, puntos.collect(), (250.0, 8.0), 2.0, 3.4, 0.6);
            l.texto(&t.nombre, 40.0, 14.0, 13.0, letra(Titular, 11.5, texto).limite(206.0).espaciado(-0.01));
            let momento = if t.movil {
                format!("{}. {}", t.identificacion, t.momento_corto)
            } else {
                format!("{}, {}", t.identificacion, t.momento)
            };
            l.texto(&momento, 40.0, 28.0, 7.0, letra(Mono, 6.0, tenue).limite(218.0));
            return;
        }

        let estandar = self.formato == Estandar;
        let (x, y_titular, y_cadena) = if estandar { (16.0, 53.0, 9.0) } else { (14.0, 58.0, 12.0) };
        l.delinear(&polilinea([(x, 0.0), (x, l.alto)]), via, 0.8);
        l.delinear(&polilinea([(x, 0.0), (x, y_titular)]), senal, 1.4);
        let puntos = (0..cadena.len()).map(|i| (x, y_cadena + 4.0 + 11.0 * i as f64)).collect();
        nodos(l, puntos, (x, y_titular), 2.4, 4.4, 0.7);
        if estandar {
            let cadena: Vec<&str> = cadena.iter().map(String::as_str).collect();
            l.lineas(&cadena, 30.0, y_cadena, 11.0, letra(Mono, 6.4, tenue).limite(196.0));
            l.texto(&t.nombre, 30.0, 42.0, 22.0, letra(Titular, 19.0, texto).limite(226.0).espaciado(-0.02));
            l.texto(&t.identificacion, 30.0, 66.0, 7.6, letra(Mono, 6.6, texto));
            l.lineas(&[&t.momento, self.razon], 30.0, 75.1, 9.1, letra(Mono, 6.6, tenue).limite(178.0));
            monograma(l, 232.0, 10.0, 24.0);
            let ancho = medir(t.marca, MonoNegrita, 6.6, 0.0) + 10.0;
            l.rellenar(&rectangulo_redondeado(256.0 - ancho, 74.0, ancho, 12.0, 2.0), senal);
            l.texto(t.marca, 256.0 - ancho + 5.0, 74.0, 12.0, letra(MonoNegrita, 6.6, &perfil.contorno));
        } else {
            for (i, autoridad) in cadena.iter().enumerate() {
                let corta = autoridad.strip_suffix(" de Costa Rica").unwrap_or(autoridad);
                let mut letras = corta.strip_prefix("Política ").unwrap_or(corta).chars();
                let corta: String = letras.next().iter().flat_map(|c| c.to_uppercase()).chain(letras).collect();
                l.texto(&corta, 27.0, y_cadena + i as f64 * 11.0, 11.0, letra(Mono, 6.2, tenue).limite(58.0));
            }
            monograma(l, 89.0, 9.0, 22.0);
            let nombre = letra(Titular, 15.0, texto).limite(86.0).espaciado(-0.02);
            self.nombre_en_dos(l, 27.0, 50.0, nombre, 1.0, Titular);
            l.texto(&t.identificacion, 27.0, 87.0, 8.4, letra(Mono, 6.2, texto).limite(88.0));
            l.lineas(&[&t.momento_corto, t.leyenda_corta], 27.0, 95.4, 8.4, letra(Mono, 6.2, tenue).limite(88.0));
        }
    }
}
