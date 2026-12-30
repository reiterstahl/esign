//! Para `pruebas/visor.py`. Lee de la entrada líneas `archivo escala t|p` y guarda los píxeles de cada página.
use esign::pdfium::Pdfium;
use std::io::BufRead;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let pdfium = Pdfium::cargar(args[1].as_ref()).unwrap();
    for linea in std::io::stdin().lock().lines() {
        let linea = linea.unwrap();
        let [archivo, escala, tipo] = linea.split(' ').collect::<Vec<_>>()[..] else { panic!("{linea}") };
        let documento = match pdfium.abrir(std::fs::read(archivo).unwrap(), None) {
            Ok(d) => d,
            Err(e) => {
                println!("error|{e}");
                continue;
            }
        };
        let (n, escala) = (documento.paginas(), escala.parse().unwrap());
        println!("abierto|{n}|{}", documento.etiquetado());
        for i in 0..n {
            let (ancho, alto) = documento.medidas(i).unwrap();
            let mapa = if tipo == "t" { documento.transparente(i, escala) } else { documento.pagina(i, escala) }.unwrap();
            let salida = format!("{}/pagina-{i}.crudo", args[2]);
            std::fs::write(&salida, &mapa.datos).unwrap();
            println!("{ancho}|{alto}|{}|{}|{salida}", mapa.ancho, mapa.alto);
        }
    }
}
