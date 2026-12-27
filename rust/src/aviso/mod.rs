//! Avisos visibles de la firma: el mismo dibujo vectorial que hace `aviso_dibujo.py`.

mod cielo;
mod dibujo;
mod formas;
mod fractales;
mod lienzo;
mod personal;
mod propia;

pub use lienzo::Lienzo;
pub use personal::AvisoPersonal;
pub use propia::{Ajustes, BYTES_MAXIMOS, Distribucion, FirmaPropia, preparar_imagen};

use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Formato {
    Estandar,
    Franja,
    Cuadro,
}

impl Formato {
    pub fn de_nombre(nombre: &str) -> Option<Self> {
        Some(match nombre {
            "estandar" => Self::Estandar,
            "franja" => Self::Franja,
            "cuadro" => Self::Cuadro,
            _ => return None,
        })
    }

    pub fn medidas(self) -> (f64, f64) {
        match self {
            Self::Estandar => (266.0, 96.0),
            Self::Franja => (266.0, 40.0),
            Self::Cuadro => (120.0, 120.0),
        }
    }
}

#[derive(Clone)]
pub enum Estilo {
    Roseta,
    Mosaico,
    Dial,
    Trazo,
    Mandelbrot,
    Julia,
    Helecho,
    Carreta,
    Cielo,
    Pulso,
    Linea,
    Sello,
    Personal { aviso: Arc<AvisoPersonal>, claro: bool },
    MiFirma(Arc<FirmaPropia>),
}

impl Estilo {
    /// Los diseños que vienen con eSign. El personal y «Mi firma» necesitan sus propios datos.
    pub fn de_nombre(nombre: &str) -> Option<Self> {
        Some(match nombre {
            "roseta" => Self::Roseta,
            "mosaico" => Self::Mosaico,
            "dial" => Self::Dial,
            "trazo" => Self::Trazo,
            "mandelbrot" => Self::Mandelbrot,
            "julia" => Self::Julia,
            "helecho" => Self::Helecho,
            "carreta" => Self::Carreta,
            "cielo" => Self::Cielo,
            "pulso" => Self::Pulso,
            "linea" => Self::Linea,
            "sello" => Self::Sello,
            _ => return None,
        })
    }
}

#[derive(Clone)]
pub struct Diseno {
    pub estilo: Estilo,
    pub formato: Formato,
}

/// Qué hora lleva el aviso, en segundos desde 1970.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Momento {
    /// Con tarjeta: el instante de la firma.
    Firma(u64),
    /// Con GAUDI: cuándo se preparó la copia. La hora oficial la pone el sello.
    Solicitud(u64),
    /// Con GAUDI, en la vista previa.
    PorDefinir,
}

/// Lo que dice el aviso.
#[derive(Clone, Debug)]
pub struct Datos {
    pub nombre: String,
    pub identificacion: String,
    pub tipo: String,
    /// SHA-256 del PDF antes de firmarlo.
    pub huella: [u8; 32],
    pub momento: Momento,
    /// Vacía si no se muestra.
    pub razon: String,
    pub cadena: Vec<String>,
    /// Marca el aviso como «VISTA PREVIA».
    pub muestra: bool,
}

/// Costa Rica no usa horario de verano.
const HUSO: u64 = 6 * 3600;
const ZONA: &str = "UTC-06:00";
const MESES: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];

/// Frases del aviso según la forma de firmar.
struct Textos {
    nombre: String,
    pila: String,
    apellidos: String,
    identificacion: String,
    movil: bool,
    leyenda: &'static str,
    leyenda_corta: &'static str,
    marca: &'static str,
    momento: String,
    momento_corto: String,
    fecha: String,
    hora_corta: String,
    bajo_hora: &'static str,
    minutos: Option<u32>,
    /// La huella abreviada del documento.
    corta: String,
}

impl Textos {
    fn nuevos(datos: &Datos) -> Self {
        let partes: Vec<&str> = datos.nombre.split_whitespace().collect();
        let corte = if partes.len() > 2 { partes.len() - 2 } else { partes.len().min(1) };
        let huella = crate::pdf::hexadecimal(&datos.huella);
        let (fecha, hora, minutos) = match datos.momento {
            Momento::Firma(s) | Momento::Solicitud(s) => {
                let d = der::DateTime::from_unix_duration(std::time::Duration::from_secs(s.saturating_sub(HUSO)))
                    .unwrap_or(der::DateTime::INFINITY);
                (
                    format!("{} {} {}", d.day(), MESES[usize::from(d.month()) - 1], d.year()),
                    format!("{:02}:{:02}:{:02}", d.hour(), d.minutes(), d.seconds()),
                    Some(u32::from(d.hour()) * 60 + u32::from(d.minutes())),
                )
            }
            Momento::PorDefinir => ("GAUDI".into(), "GAUDI".into(), None),
        };
        let movil = !matches!(datos.momento, Momento::Firma(_));
        let (momento, momento_corto, bajo_hora) = match datos.momento {
            Momento::Firma(_) => (format!("{fecha}, {hora} ({ZONA})"), format!("{fecha}, {hora}"), ZONA),
            Momento::Solicitud(_) => (
                format!("Solicitud {fecha}, {hora} ({ZONA})"),
                format!("Solicitud {fecha}, {}", &hora[..5]),
                "hora de solicitud",
            ),
            Momento::PorDefinir => {
                ("Hora oficial en la firma".into(), "Hora oficial en la firma".into(), "firma móvil")
            }
        };
        Self {
            nombre: partes.join(" "),
            pila: partes[..corte].join(" "),
            apellidos: partes[corte..].join(" "),
            identificacion: format!("{} {}", datos.tipo, datos.identificacion),
            movil,
            leyenda: if movil { "Firma digital mediante GAUDI" } else { "Firmado digitalmente" },
            leyenda_corta: if movil { "Firma con GAUDI" } else { "Firmado digitalmente" },
            marca: if movil { "GAUDI" } else { "firmado" },
            momento,
            momento_corto,
            hora_corta: hora[..5].to_string(),
            fecha,
            bajo_hora,
            minutos,
            corta: format!("{}…{}", &huella[..4], &huella[60..]),
        }
    }
}

/// Dibuja el aviso. `rotacion` es la de la página donde se va a insertar.
pub fn dibujar<'a>(diseno: &'a Diseno, datos: &'a Datos, rotacion: u16) -> Lienzo<'a> {
    let mut lienzo = Lienzo::nuevo(diseno.formato.medidas(), rotacion);
    dibujo::dibujar(&mut lienzo, diseno, datos);
    lienzo
}
