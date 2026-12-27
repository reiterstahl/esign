//! Dónde va el aviso en cada página y con qué zoom se ve. Son solo cuentas: no conoce la ventana.

use esign_motor::aviso::Formato;
use esign_motor::pagina::Recuadro;
use std::collections::HashMap;

const ESCALA: (f64, f64) = (0.6, 2.0);
const ZOOMS: [f64; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
/// Aire alrededor de la página cuando se ajusta a la ventana.
const AIRE: f64 = 46.0;

/// Esquina superior izquierda en puntos de la página, y cuánto crece el formato.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lugar {
    pub x: f64,
    pub y: f64,
    pub escala: f64,
    pub formato: Formato,
}

impl Lugar {
    fn nuevo(x: f64, y: f64, escala: f64, formato: Formato, pagina: (f64, f64)) -> Self {
        let r = Recuadro::ubicar(formato, x, y, escala, pagina);
        Self { x: r.x, y: r.y, escala: r.ancho / formato.medidas().0, formato }
    }

    /// Abajo a la izquierda, con el margen habitual.
    fn inicial(formato: Formato, pagina: (f64, f64)) -> Self {
        let margen = 28f64.min(pagina.0 / 10.0).min(pagina.1 / 10.0);
        let (ancho, alto) = formato.medidas();
        let escala = ((pagina.0 - 2.0 * margen) / ancho).min(1.0);
        Self::nuevo(margen, pagina.1 - alto * escala - margen, escala, formato, pagina)
    }

    pub fn medidas(self) -> (f64, f64) {
        let (ancho, alto) = self.formato.medidas();
        (ancho * self.escala, alto * self.escala)
    }
}

/// El lugar del aviso en cada página visitada. El formato es uno solo para todas.
#[derive(Clone, Debug, PartialEq)]
pub struct Lugares {
    pub formato: Formato,
    por_pagina: HashMap<usize, Lugar>,
}

impl Default for Lugares {
    fn default() -> Self {
        Self { formato: Formato::Estandar, por_pagina: HashMap::new() }
    }
}

impl Lugares {
    pub fn en(&mut self, indice: usize, pagina: (f64, f64)) -> Lugar {
        let formato = self.formato;
        let lugar = match self.por_pagina.get(&indice) {
            Some(l) if l.formato == formato => *l,
            // El formato pudo cambiar desde la última visita a esta página.
            Some(l) => Lugar::nuevo(l.x, l.y, l.escala, formato, pagina),
            None => Lugar::inicial(formato, pagina),
        };
        self.por_pagina.insert(indice, lugar);
        lugar
    }

    pub fn mover(&mut self, indice: usize, pagina: (f64, f64), x: f64, y: f64, escala: f64) {
        self.por_pagina.insert(indice, Lugar::nuevo(x, y, escala, self.formato, pagina));
    }

    /// Estira el aviso hasta un tamaño. El formato se elige por la proporción.
    pub fn estirar(&mut self, indice: usize, pagina: (f64, f64), x: f64, y: f64, ancho: f64, alto: f64) {
        let (ancho, alto) = (ancho.max(60.0), alto.max(24.0));
        self.formato = match ancho / alto {
            p if p > 4.3 => Formato::Franja,
            p if p < 1.66 => Formato::Cuadro,
            _ => Formato::Estandar,
        };
        let (a, b) = self.formato.medidas();
        self.mover(indice, pagina, x, y, ((ancho * alto) / (a * b)).sqrt());
    }

    /// Cambia el formato sin mover el borde de abajo.
    pub fn cambiar_formato(&mut self, indice: usize, pagina: (f64, f64), formato: Formato) {
        let lugar = self.en(indice, pagina);
        let abajo = lugar.y + lugar.medidas().1;
        self.formato = formato;
        self.mover(indice, pagina, lugar.x, abajo - formato.medidas().1 * lugar.escala, lugar.escala);
    }

    /// Agranda o achica desde el teclado.
    pub fn agrandar(&mut self, indice: usize, pagina: (f64, f64), cambio: f64) {
        let l = self.en(indice, pagina);
        self.mover(indice, pagina, l.x, l.y, (l.escala + cambio).clamp(ESCALA.0, ESCALA.1));
    }
}

/// El zoom que deja ver la página entera.
pub fn ajustar((ancho, alto): (f64, f64), mesa: (f64, f64)) -> f64 {
    ((mesa.1 - AIRE) / alto).min((mesa.0 - AIRE) / ancho).clamp(0.3, 2.0)
}

/// El próximo zoom fijo hacia arriba o hacia abajo, si queda alguno.
pub fn siguiente_zoom(zoom: f64, acercar: bool) -> Option<f64> {
    if acercar {
        ZOOMS.into_iter().find(|z| *z > zoom + 0.01)
    } else {
        ZOOMS.into_iter().rev().find(|z| *z < zoom - 0.01)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const CARTA: (f64, f64) = (612.0, 792.0);

    fn cerca(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn empieza_abajo_a_la_izquierda() {
        let l = Lugares::default().en(0, CARTA);
        assert!(cerca(l.x, 28.0) && cerca(l.y, 792.0 - 96.0 - 28.0) && cerca(l.escala, 1.0), "{l:?}");
        // En una página angosta se achica, pero no menos de lo que se puede leer.
        let l = Lugares::default().en(0, (200.0, 400.0));
        assert!(cerca(l.escala, 160.0 / 266.0) || cerca(l.escala, 0.6), "{l:?}");
        assert!(l.x + l.medidas().0 <= 200.0 + 1e-9);
    }

    #[test]
    fn no_sale_de_la_pagina() {
        let mut l = Lugares::default();
        for (x, y) in [(-50.0, -50.0), (5000.0, 5000.0), (300.0, -1.0)] {
            l.mover(0, CARTA, x, y, 9.0);
            let a = l.en(0, CARTA);
            let (ancho, alto) = a.medidas();
            assert!(a.x >= 0.0 && a.y >= 0.0 && a.x + ancho <= 612.0 + 1e-9 && a.y + alto <= 792.0 + 1e-9, "{a:?}");
            assert!(a.escala <= 2.0);
        }
    }

    #[test]
    fn estirar_elige_el_formato() {
        let mut l = Lugares::default();
        for (ancho, alto, formato) in
            [(266.0, 40.0, Formato::Franja), (120.0, 120.0, Formato::Cuadro), (266.0, 96.0, Formato::Estandar)]
        {
            l.estirar(0, CARTA, 40.0, 40.0, ancho, alto);
            assert_eq!(l.formato, formato);
            assert!(cerca(l.en(0, CARTA).escala, 1.0));
        }
    }

    #[test]
    fn cambiar_formato_conserva_el_borde_de_abajo_y_vale_para_todas_las_paginas() {
        let mut l = Lugares::default();
        l.mover(0, CARTA, 100.0, 300.0, 1.0);
        l.mover(1, CARTA, 50.0, 60.0, 1.5);
        l.cambiar_formato(0, CARTA, Formato::Franja);
        let a = l.en(0, CARTA);
        assert!(cerca(a.y + a.medidas().1, 396.0) && cerca(a.x, 100.0));
        let b = l.en(1, CARTA);
        assert!(b.formato == Formato::Franja && cerca(b.escala, 1.5) && cerca(b.y, 60.0));
    }

    #[test]
    fn zoom() {
        assert!(cerca(ajustar(CARTA, (846.0, 838.0)), 1.0));
        assert_eq!(ajustar(CARTA, (10.0, 10.0)), 0.3);
        assert_eq!(siguiente_zoom(0.93, true), Some(1.0));
        assert_eq!(siguiente_zoom(1.0, true), Some(1.25));
        assert_eq!(siguiente_zoom(1.0, false), Some(0.75));
        assert_eq!(siguiente_zoom(2.0, true), None);
    }
}
