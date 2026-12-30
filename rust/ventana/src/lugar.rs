//! Dónde va el aviso en cada página y con qué zoom se ve. Son solo cuentas: no conoce la ventana.

use esign_motor::aviso::Formato;
use esign_motor::pagina::{Recuadro, Sitio};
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

/// Un aviso puesto en una página.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puesto {
    pub pagina: usize,
    pub lugar: Lugar,
}

impl Puesto {
    pub fn sitio(self) -> Sitio {
        let (l, (ancho, alto)) = (self.lugar, self.lugar.medidas());
        Sitio { pagina: self.pagina, recuadro: Recuadro { x: l.x, y: l.y, ancho, alto }, formato: l.formato }
    }
}

/// Dónde van los avisos. Si hay uno solo, está en la página que se mira y el formato vale para todas. Al repetirlo, cada uno
/// queda fijo en su página, con su tamaño y su formato.
#[derive(Clone, Debug)]
pub struct Lugares {
    formato: Formato,
    por_pagina: HashMap<usize, Lugar>,
    /// Vacío mientras haya uno solo.
    fijos: Vec<Puesto>,
    elegido: usize,
}

impl Default for Lugares {
    fn default() -> Self {
        Self { formato: Formato::Estandar, por_pagina: HashMap::new(), fijos: Vec::new(), elegido: 0 }
    }
}

impl Lugares {
    /// El aviso elegido, si está en esta página.
    pub fn en(&mut self, indice: usize, pagina: (f64, f64)) -> Option<Lugar> {
        if let Some(p) = self.fijos.get(self.elegido) {
            return (p.pagina == indice).then_some(p.lugar);
        }
        let formato = self.formato;
        let lugar = match self.por_pagina.get(&indice) {
            Some(l) if l.formato == formato => *l,
            // El formato pudo cambiar desde la última visita a esta página.
            Some(l) => Lugar::nuevo(l.x, l.y, l.escala, formato, pagina),
            None => Lugar::inicial(formato, pagina),
        };
        self.por_pagina.insert(indice, lugar);
        Some(lugar)
    }

    fn poner(&mut self, indice: usize, lugar: Lugar) {
        match self.fijos.get_mut(self.elegido) {
            Some(p) if p.pagina == indice => p.lugar = lugar,
            Some(_) => {}
            None => {
                self.formato = lugar.formato;
                self.por_pagina.insert(indice, lugar);
            }
        }
    }

    pub fn formato(&self) -> Formato {
        self.fijos.get(self.elegido).map_or(self.formato, |p| p.lugar.formato)
    }

    /// Todos los avisos. `indice` es la página que se mira, donde está el aviso si hay uno solo.
    pub fn puestos(&mut self, indice: usize, pagina: (f64, f64)) -> Vec<Puesto> {
        if self.fijos.is_empty() {
            return self.en(indice, pagina).map(|lugar| Puesto { pagina: indice, lugar }).into_iter().collect();
        }
        self.fijos.clone()
    }

    pub fn elegido(&self) -> usize {
        self.elegido
    }

    /// La página del aviso elegido, si está repetido.
    pub fn pagina_elegida(&self) -> Option<usize> {
        self.fijos.get(self.elegido).map(|p| p.pagina)
    }

    pub fn elegir(&mut self, i: usize) {
        if i < self.fijos.len() {
            self.elegido = i;
        }
    }

    /// Al pasar a otra página se elige uno de los que están en ella, si hay.
    pub fn llegar(&mut self, indice: usize) {
        if self.pagina_elegida() != Some(indice)
            && let Some(i) = self.fijos.iter().position(|p| p.pagina == indice)
        {
            self.elegido = i;
        }
    }

    /// Agrega otro aviso igual al elegido, en el mismo lugar de la página `destino` o al lado si ahí ya hay uno.
    pub fn repetir(&mut self, indice: usize, pagina: (f64, f64), destino: usize, medidas: (f64, f64)) -> bool {
        let Some(l) = self.en(indice, pagina) else { return false };
        if self.fijos.is_empty() {
            self.fijos.push(Puesto { pagina: indice, lugar: l });
        }
        let base = Lugar::nuevo(l.x, l.y, l.escala, l.formato, medidas);
        let lugar = self.lugar_libre(base, destino, medidas);
        self.fijos.push(Puesto { pagina: destino, lugar });
        self.elegido = self.fijos.len() - 1;
        true
    }

    fn lugar_libre(&self, base: Lugar, destino: usize, medidas: (f64, f64)) -> Lugar {
        const ENTRE: f64 = 12.0;
        let (ancho, alto) = base.medidas();
        let ocupados: Vec<Lugar> = self.fijos.iter().filter(|p| p.pagina == destino).map(|p| p.lugar).collect();
        let libre = |x: f64, y: f64| {
            let entra = x >= 0.0 && y >= 0.0 && x + ancho <= medidas.0 + 0.01 && y + alto <= medidas.1 + 0.01;
            let tapa = |o: &Lugar| {
                let (a, b) = o.medidas();
                x < o.x + a && o.x < x + ancho && y < o.y + b && o.y < y + alto
            };
            entra && !ocupados.iter().any(tapa)
        };
        // En la misma altura, y del otro lado con el mismo margen. Si no, más arriba o más abajo.
        let columnas = [base.x, medidas.0 - base.x - ancho];
        let filas = (medidas.1 / (alto + ENTRE)) as usize;
        let alturas = [-1.0, 1.0].into_iter().flat_map(|s| (1..=filas).map(move |n| s * n as f64 * (alto + ENTRE)));
        let lugares = std::iter::once(0.0).chain(alturas).flat_map(|dy| columnas.map(|x| (x, base.y + dy)));
        let (x, y) = lugares.into_iter().find(|(x, y)| libre(*x, *y)).unwrap_or((base.x + ENTRE, base.y - ENTRE));
        Lugar::nuevo(x, y, base.escala, base.formato, medidas)
    }

    /// Saca el aviso elegido y devuelve la página del que queda elegido. El último no se puede sacar.
    pub fn quitar(&mut self) -> Option<usize> {
        if self.elegido >= self.fijos.len() {
            return None;
        }
        let pagina = self.fijos.remove(self.elegido).pagina;
        self.elegido = self.elegido.saturating_sub(1);
        self.llegar(pagina);
        let queda = self.pagina_elegida();
        self.juntar();
        queda
    }

    /// Si quedó uno solo, vuelve a seguir a la página que se mira.
    fn juntar(&mut self) {
        if let [uno] = self.fijos[..] {
            self.fijos.clear();
            self.elegido = 0;
            self.poner(uno.pagina, uno.lugar);
        }
    }

    /// El archivo pudo cambiar desde que se pusieron los avisos.
    pub fn acomodar(&mut self, medidas: &[(f64, f64)]) {
        self.fijos.retain(|p| p.pagina < medidas.len());
        for p in &mut self.fijos {
            p.lugar = Lugar::nuevo(p.lugar.x, p.lugar.y, p.lugar.escala, p.lugar.formato, medidas[p.pagina]);
        }
        self.elegido = self.elegido.min(self.fijos.len().saturating_sub(1));
        self.juntar();
    }

    pub fn mover(&mut self, indice: usize, pagina: (f64, f64), x: f64, y: f64, escala: f64) {
        self.poner(indice, Lugar::nuevo(x, y, escala, self.formato(), pagina));
    }

    /// Estira el aviso hasta un tamaño. El formato se elige por la proporción.
    pub fn estirar(&mut self, indice: usize, pagina: (f64, f64), x: f64, y: f64, ancho: f64, alto: f64) {
        let (ancho, alto) = (ancho.max(60.0), alto.max(24.0));
        let formato = match ancho / alto {
            p if p > 4.3 => Formato::Franja,
            p if p < 1.66 => Formato::Cuadro,
            _ => Formato::Estandar,
        };
        let (a, b) = formato.medidas();
        self.poner(indice, Lugar::nuevo(x, y, ((ancho * alto) / (a * b)).sqrt(), formato, pagina));
    }

    /// Cambia el formato sin mover el borde de abajo.
    pub fn cambiar_formato(&mut self, indice: usize, pagina: (f64, f64), formato: Formato) {
        let Some(l) = self.en(indice, pagina) else { return };
        let abajo = l.y + l.medidas().1;
        self.poner(indice, Lugar::nuevo(l.x, abajo - formato.medidas().1 * l.escala, l.escala, formato, pagina));
    }

    /// Agranda o achica desde el teclado.
    pub fn agrandar(&mut self, indice: usize, pagina: (f64, f64), cambio: f64) {
        let Some(l) = self.en(indice, pagina) else { return };
        self.mover(indice, pagina, l.x, l.y, (l.escala + cambio).clamp(ESCALA.0, ESCALA.1));
    }
}

/// «la página 1», «las páginas 1 y 3» o «12 páginas» si son muchas para nombrarlas.
pub fn nombrar_paginas(puestos: &[Puesto]) -> String {
    let mut paginas: Vec<usize> = puestos.iter().map(|p| p.pagina + 1).collect();
    paginas.sort_unstable();
    paginas.dedup();
    match &paginas[..] {
        [] => String::new(),
        [una] => format!("la página {una}"),
        [antes @ .., ultima] if antes.len() < 6 => {
            let antes: Vec<String> = antes.iter().map(usize::to_string).collect();
            format!("las páginas {} y {ultima}", antes.join(", "))
        }
        muchas => format!("{} páginas", muchas.len()),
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
        let l = Lugares::default().en(0, CARTA).unwrap();
        assert!(cerca(l.x, 28.0) && cerca(l.y, 792.0 - 96.0 - 28.0) && cerca(l.escala, 1.0), "{l:?}");
        // En una página angosta se achica, pero no menos de lo que se puede leer.
        let l = Lugares::default().en(0, (200.0, 400.0)).unwrap();
        assert!(cerca(l.escala, 160.0 / 266.0) || cerca(l.escala, 0.6), "{l:?}");
        assert!(l.x + l.medidas().0 <= 200.0 + 1e-9);
    }

    #[test]
    fn no_sale_de_la_pagina() {
        let mut l = Lugares::default();
        for (x, y) in [(-50.0, -50.0), (5000.0, 5000.0), (300.0, -1.0)] {
            l.mover(0, CARTA, x, y, 9.0);
            let a = l.en(0, CARTA).unwrap();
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
            assert_eq!(l.formato(), formato);
            assert!(cerca(l.en(0, CARTA).unwrap().escala, 1.0));
        }
    }

    #[test]
    fn cambiar_formato_conserva_el_borde_de_abajo_y_vale_para_todas_las_paginas() {
        let mut l = Lugares::default();
        l.mover(0, CARTA, 100.0, 300.0, 1.0);
        l.mover(1, CARTA, 50.0, 60.0, 1.5);
        l.cambiar_formato(0, CARTA, Formato::Franja);
        let a = l.en(0, CARTA).unwrap();
        assert!(cerca(a.y + a.medidas().1, 396.0) && cerca(a.x, 100.0));
        let b = l.en(1, CARTA).unwrap();
        assert!(b.formato == Formato::Franja && cerca(b.escala, 1.5) && cerca(b.y, 60.0));
    }

    fn tapados(l: &[Puesto]) -> bool {
        l.iter().enumerate().any(|(i, a)| {
            l[..i].iter().any(|b| {
                let ((a1, a2), (b1, b2)) = (a.lugar.medidas(), b.lugar.medidas());
                let (p, q) = (a.lugar, b.lugar);
                a.pagina == b.pagina && p.x < q.x + b1 && q.x < p.x + a1 && p.y < q.y + b2 && q.y < p.y + a2
            })
        })
    }

    #[test]
    fn repetir_en_otra_pagina_conserva_el_lugar_y_deja_fijos_los_dos() {
        let mut l = Lugares::default();
        l.mover(0, CARTA, 100.0, 300.0, 1.2);
        assert!(l.repetir(0, CARTA, 2, CARTA));
        let p = l.puestos(1, CARTA);
        assert_eq!(p.iter().map(|p| p.pagina).collect::<Vec<_>>(), [0, 2]);
        assert_eq!(p[0].lugar, p[1].lugar);
        // El nuevo queda elegido, y mirar otra página no lo mueve.
        assert_eq!((l.elegido(), l.pagina_elegida()), (1, Some(2)));
        assert_eq!(l.en(1, CARTA), None);
        l.mover(1, CARTA, 0.0, 0.0, 1.0);
        assert_eq!(l.puestos(1, CARTA), p);
        l.llegar(0);
        assert_eq!(l.elegido(), 0);
        l.llegar(1);
        assert_eq!(l.elegido(), 0, "en una página sin avisos sigue elegido el de antes");
    }

    #[test]
    fn repetir_en_la_misma_pagina_no_tapa_los_que_ya_estan() {
        let mut l = Lugares::default();
        let primero = l.en(0, CARTA).unwrap();
        l.repetir(0, CARTA, 0, CARTA);
        let segundo = l.en(0, CARTA).unwrap();
        assert!(cerca(segundo.y, primero.y) && cerca(612.0 - segundo.x - segundo.medidas().0, primero.x), "{segundo:?}");
        for _ in 0..10 {
            l.repetir(0, CARTA, 0, CARTA);
        }
        let todos = l.puestos(0, CARTA);
        assert!(todos.len() == 12 && !tapados(&todos), "{todos:?}");
    }

    #[test]
    fn repetir_en_una_pagina_mas_chica_no_se_sale() {
        let mut l = Lugares::default();
        l.mover(0, CARTA, 340.0, 690.0, 1.0);
        l.repetir(0, CARTA, 1, (300.0, 200.0));
        let a = l.en(1, (300.0, 200.0)).unwrap();
        assert!(a.x + a.medidas().0 <= 300.0 + 1e-9 && a.y + a.medidas().1 <= 200.0 + 1e-9, "{a:?}");
    }

    #[test]
    fn cada_aviso_repetido_tiene_su_formato_y_su_tamano() {
        let mut l = Lugares::default();
        l.repetir(0, CARTA, 1, CARTA);
        l.cambiar_formato(1, CARTA, Formato::Cuadro);
        l.agrandar(1, CARTA, 0.4);
        let p = l.puestos(0, CARTA);
        assert!(p[0].lugar.formato == Formato::Estandar && cerca(p[0].lugar.escala, 1.0));
        assert!(p[1].lugar.formato == Formato::Cuadro && cerca(p[1].lugar.escala, 1.4));
        l.elegir(0);
        assert_eq!(l.formato(), Formato::Estandar);
    }

    #[test]
    fn quitar_hasta_que_queda_uno() {
        let mut l = Lugares::default();
        assert_eq!(l.quitar(), None);
        l.repetir(0, CARTA, 1, CARTA);
        l.cambiar_formato(1, CARTA, Formato::Franja);
        l.repetir(1, CARTA, 1, CARTA);
        // Queda elegido otro de la misma página.
        assert_eq!(l.quitar(), Some(1));
        l.elegir(0);
        assert_eq!(l.quitar(), Some(1));
        // El que queda vuelve a seguir a la página que se mira, con su formato.
        assert_eq!((l.pagina_elegida(), l.formato(), l.elegido()), (None, Formato::Franja, 0));
        assert_eq!(l.puestos(5, CARTA)[0].pagina, 5);
        assert_eq!(l.quitar(), None);
    }

    #[test]
    fn el_archivo_cambio_de_paginas() {
        let mut l = Lugares::default();
        l.repetir(0, CARTA, 1, CARTA);
        l.repetir(1, CARTA, 2, CARTA);
        l.acomodar(&[CARTA, (300.0, 200.0)]);
        let p = l.puestos(0, CARTA);
        assert!(p.len() == 2 && p[1].lugar.y + p[1].lugar.medidas().1 <= 200.0 + 1e-9, "{p:?}");
        l.acomodar(&[CARTA]);
        assert_eq!((l.pagina_elegida(), l.puestos(0, CARTA).len()), (None, 1));
    }

    #[test]
    fn nombra_las_paginas() {
        let en = |paginas: &[usize]| {
            let lugar = Lugar::inicial(Formato::Estandar, CARTA);
            nombrar_paginas(&paginas.iter().map(|p| Puesto { pagina: *p, lugar }).collect::<Vec<_>>())
        };
        assert_eq!(en(&[0, 0]), "la página 1");
        assert_eq!(en(&[2, 0]), "las páginas 1 y 3");
        assert_eq!(en(&[4, 0, 2, 0]), "las páginas 1, 3 y 5");
        assert_eq!(en(&(0..12).collect::<Vec<_>>()), "12 páginas");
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
