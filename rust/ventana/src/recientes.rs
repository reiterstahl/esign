//! «Lo último que firmaste», en la pantalla de inicio. La lista queda solo en este equipo, y la persona puede apagarla.

use crate::app::{App, con_app, en_la_ventana, partes};
use crate::guardado;
use crate::idioma::{en_ingles, t};
use crate::interfaz::{Estado, Pantalla, Reciente};
use esign_motor::{ahora, sistema};
use serde_json::{Value, json};
use slint::{Model, VecModel};
use std::path::{Path, PathBuf};
use std::rc::Rc;

const MAXIMO: usize = 30;
const ARCHIVO: &str = "recientes.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metodo {
    Tarjeta,
    Gaudi,
}

#[derive(Clone, Debug, PartialEq)]
struct Firmado {
    ruta: PathBuf,
    cuando: u64,
    metodo: Metodo,
}

#[derive(Debug, PartialEq)]
pub struct Recientes {
    guardar: bool,
    lista: Vec<Firmado>,
}

impl Recientes {
    pub fn cargar(carpeta: &Path) -> Self {
        let v = guardado::leer(&carpeta.join(ARCHIVO));
        let uno = |d: &Value| {
            Some(Firmado {
                ruta: d["ruta"].as_str().filter(|r| !r.is_empty())?.into(),
                cuando: d["cuando"].as_u64()?,
                metodo: if d["metodo"] == "gaudi" { Metodo::Gaudi } else { Metodo::Tarjeta },
            })
        };
        let lista = v["documentos"].as_array().into_iter().flatten().filter_map(uno).take(MAXIMO).collect();
        Self { guardar: v["guardar"] != false, lista }
    }

    fn escribir(&self, carpeta: &Path) -> std::io::Result<()> {
        let uno = |f: &Firmado| {
            let metodo = if f.metodo == Metodo::Gaudi { "gaudi" } else { "tarjeta" };
            json!({ "ruta": f.ruta.to_string_lossy(), "cuando": f.cuando, "metodo": metodo })
        };
        let documentos: Vec<Value> = self.lista.iter().map(uno).collect();
        guardado::guardar(&carpeta.join(ARCHIVO), &json!({ "guardar": self.guardar, "documentos": documentos }))
    }

    fn agregar(&mut self, ruta: PathBuf, cuando: u64, metodo: Metodo) {
        if self.guardar {
            self.lista.retain(|f| f.ruta != ruta);
            self.lista.insert(0, Firmado { ruta, cuando, metodo });
            self.lista.truncate(MAXIMO);
        }
    }

    fn filas(&self, hoy: u64) -> Vec<Reciente> {
        let uno = |f: &Firmado| {
            let (nombre, carpeta) = partes(&f.ruta);
            Reciente {
                nombre: nombre.into(),
                carpeta: carpeta.into(),
                cuando: hace_poco(f.cuando, hoy, en_ingles()).into(),
                metodo: t(if f.metodo == Metodo::Gaudi { "GAUDI" } else { "Tarjeta" }).into(),
            }
        };
        self.lista.iter().map(uno).collect()
    }
}

/// Fecha y hora en Costa Rica, que no usa horario de verano.
pub struct Fecha {
    pub anio: u64,
    pub mes: u64,
    pub dia: u64,
    pub hora: u64,
    pub minuto: u64,
    pub segundo: u64,
    /// Días desde 1970.
    dias: u64,
}

pub fn fecha_local(segundos: u64) -> Fecha {
    let local = segundos.saturating_sub(6 * 3600);
    let (dias, resto) = (local / 86_400, local % 86_400);
    // Días a fecha civil, con el año empezando en marzo.
    let z = dias + 719_468;
    let (era, dia_era) = (z / 146_097, z % 146_097);
    let anio_era = (dia_era - dia_era / 1460 + dia_era / 36_524 - dia_era / 146_096) / 365;
    let dia_anio = dia_era - (365 * anio_era + anio_era / 4 - anio_era / 100);
    let mes = (5 * dia_anio + 2) / 153;
    let dia = dia_anio - (153 * mes + 2) / 5 + 1;
    let mes = if mes < 10 { mes + 3 } else { mes - 9 };
    let anio = era * 400 + anio_era + u64::from(mes <= 2);
    Fecha { anio, mes, dia, hora: resto / 3600, minuto: resto / 60 % 60, segundo: resto % 60, dias }
}

fn hace_poco(cuando: u64, hoy: u64, ingles: bool) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    const DIAS: [&str; 7] = ["Jue", "Vie", "Sáb", "Dom", "Lun", "Mar", "Mié"];
    const MESES: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
    let (f, h) = (fecha_local(cuando), fecha_local(hoy));
    let (hora, mes) =
        (format!("{}:{:02}", f.hora, f.minuto), (if ingles { MONTHS } else { MESES })[f.mes as usize - 1]);
    let semana = || (if ingles { DAYS } else { DIAS })[(f.dias % 7) as usize];
    match h.dias.checked_sub(f.dias) {
        Some(0) if ingles => format!("Today, {hora}"),
        Some(1) if ingles => format!("Yesterday, {hora}"),
        Some(2..=6) if ingles => format!("{} {mes} {}, {hora}", semana(), f.dia),
        _ if ingles && f.anio == h.anio => format!("{mes} {}, {hora}", f.dia),
        _ if ingles => format!("{mes} {}, {}", f.dia, f.anio),
        Some(0) => format!("Hoy, {hora}"),
        Some(1) => format!("Ayer, {hora}"),
        Some(2..=6) => format!("{} {} {mes}, {hora}", semana(), f.dia),
        _ if f.anio == h.anio => format!("{} {mes}, {hora}", f.dia),
        _ => format!("{} {mes} {}", f.dia, f.anio),
    }
}

impl App {
    /// Un documento quedó firmado. Que no se pueda anotar no cambia nada de la firma.
    pub fn anotar_firmado(&mut self, ruta: &Path, metodo: Metodo) {
        self.recientes.agregar(ruta.into(), ahora(), metodo);
        _ = self.recientes.escribir(&self.carpeta);
    }

    pub fn mostrar_recientes(&self) {
        if self.pantalla != Pantalla::Inicio {
            return;
        }
        let filas = self.recientes.filas(ahora());
        self.ver(|_, e| {
            e.set_guardar_recientes(self.recientes.guardar);
            // Solo si cambió algo: reemplazar la lista le quitaría el foco del teclado.
            if !e.get_recientes().iter().eq(filas.iter().cloned()) {
                e.set_recientes(Rc::new(VecModel::from(filas)).into());
            }
        });
    }

    fn cambiar_recientes(&mut self, cambio: impl FnOnce(&mut Recientes)) {
        cambio(&mut self.recientes);
        self.error = match self.recientes.escribir(&self.carpeta) {
            Ok(()) => String::new(),
            Err(_) => "No se pudo guardar el cambio en la lista.".into(),
        };
        self.mostrar();
    }

    /// Mira si el archivo sigue ahí sin frenar la ventana: puede estar en una carpeta de red.
    fn con_reciente(&mut self, i: i32, usar: fn(&Path) -> Result<(), String>) {
        let Some(f) = usize::try_from(i).ok().and_then(|i| self.recientes.lista.get(i)) else { return };
        let ruta = f.ruta.clone();
        std::thread::spawn(move || {
            let esta = ruta.is_file();
            en_la_ventana(move |a| {
                if a.pantalla != Pantalla::Inicio {
                    return;
                }
                let resultado = if esta { usar(&ruta) } else { Err("Ese documento ya no está en su carpeta.".into()) };
                a.error = resultado.err().unwrap_or_default();
                a.mostrar();
            });
        });
    }
}

pub fn conectar(e: &Estado) {
    e.on_abrir_reciente(|i| con_app(move |a| a.con_reciente(i, |r| sistema::abrir(r.as_os_str()))));
    e.on_mostrar_reciente(|i| {
        con_app(move |a| {
            a.con_reciente(i, |r| sistema::mostrar_en_carpeta(r).map_err(|_| "No se pudo abrir la carpeta.".into()))
        })
    });
    e.on_borrar_recientes(|| con_app(|a| a.cambiar_recientes(|r| r.lista.clear())));
    // Apagarla también borra lo que había.
    e.on_alternar_recientes(|| {
        con_app(|a| {
            a.cambiar_recientes(|r| {
                r.guardar = !r.guardar;
                r.lista.clear();
            })
        })
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;

    // Domingo 27 de diciembre de 2026, 9:00 en Costa Rica.
    const HOY: u64 = 1_798_383_600;

    #[test]
    fn fechas_cercanas() {
        const DIA: u64 = 86_400;
        for (atras, esperado, ingles) in [
            (0, "Hoy, 9:00", "Today, 9:00"),
            (9 * 3600, "Hoy, 0:00", "Today, 0:00"),
            (9 * 3600 + 60, "Ayer, 23:59", "Yesterday, 23:59"),
            (4 * DIA, "Mié 23 dic, 9:00", "Wed Dec 23, 9:00"),
            (6 * DIA, "Lun 21 dic, 9:00", "Mon Dec 21, 9:00"),
            (7 * DIA, "20 dic, 9:00", "Dec 20, 9:00"),
            (400 * DIA, "22 nov 2025", "Nov 22, 2025"),
        ] {
            assert_eq!(hace_poco(HOY - atras, HOY, false), esperado);
            assert_eq!(hace_poco(HOY - atras, HOY, true), ingles);
        }
        assert_eq!(hace_poco(HOY + DIA, HOY, false), "28 dic, 9:00", "un reloj que se corrigió");
    }

    #[test]
    fn ida_y_vuelta() {
        let carpeta = std::env::temp_dir().join(format!("esign-recientes-{}", std::process::id()));
        let mut r = Recientes::cargar(&carpeta);
        assert!(r.guardar && r.lista.is_empty());
        for i in 0..40 {
            r.agregar(format!("/tmp/{i}.pdf").into(), HOY + i, Metodo::Tarjeta);
        }
        r.agregar("/tmp/año 20.xlsx".into(), HOY, Metodo::Gaudi);
        r.agregar("/tmp/39.pdf".into(), HOY, Metodo::Gaudi);
        assert_eq!((r.lista.len(), r.lista[0].ruta.as_path()), (MAXIMO, Path::new("/tmp/39.pdf")));
        assert_eq!(r.lista.iter().filter(|f| f.ruta == Path::new("/tmp/39.pdf")).count(), 1);
        r.escribir(&carpeta).unwrap();
        assert_eq!(Recientes::cargar(&carpeta), r);
        r.guardar = false;
        r.lista.clear();
        r.agregar("/tmp/otro.pdf".into(), HOY, Metodo::Tarjeta);
        assert!(r.lista.is_empty(), "apagada no anota nada");
        r.escribir(&carpeta).unwrap();
        assert_eq!(Recientes::cargar(&carpeta), r);
        std::fs::write(carpeta.join(ARCHIVO), r#"{"documentos":[{"ruta":""},{"ruta":"/a.pdf"},7]}"#).unwrap();
        assert!(Recientes::cargar(&carpeta).lista.is_empty());
        std::fs::remove_dir_all(carpeta).unwrap();
    }
}
