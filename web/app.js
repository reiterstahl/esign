"use strict";

const $ = (id) => document.getElementById(id);
const ESTILOS = { roseta: "Roseta", mosaico: "Mosaico", dial: "Dial", trazo: "Trazo", mandelbrot: "Mandelbrot", julia: "Julia",
  helecho: "Helecho", carreta: "Carreta", cielo: "Cielo", pulso: "Pulso", linea: "Línea", sello: "Sello" };
// Las mismas medidas y límites que `aviso_dibujo.FORMATOS` y `aviso_pdf.Recuadro`.
const FORMATOS = { estandar: [266, 96], franja: [266, 40], cuadro: [120, 120] };
const ESCALA = [0.6, 2];
const ZOOMS = [0.5, 0.75, 1, 1.25, 1.5, 2];
const DETALLE = 1.5; // Más píxeles que la pantalla para que las líneas finas se vean como en papel.
let revisionGaudi;
let explicarRedLocal = false; // macOS: la primera vez se explica el pedido de red local antes de cargar el controlador.
let versionFirma = 0; // Cambia al guardar o quitar «Mi firma», para volver a pedir sus imágenes.
let loteGaudi = null, firmaEnCurso = null, falloLote = null, seleccionFallida = null, claveListaLote = "";
let accesoGaudi = false, alConectarGaudi = null, identidadGaudi = null;
const documentos = new Map();
const pendientes = () => [...documentos.values()].filter((doc) => !doc.resultado);
const esLote = () => documentos.size > 1;
const cantidadPdf = (n) => `${n} ${n === 1 ? "PDF" : "PDFs"}`;

const estado = {
  pantalla: "inicio", documento: null, pagina: 0, zoom: 1, ajustado: true, ubicaciones: new Map(),
  estilo: "roseta", formato: "estandar", fondo: "oscuro", modo: "tarjeta", tema: null,
  razon: "", mostrarRazon: true, persona: null, gaudi: null, ocupado: false, firmada: false,
};
const api = () => window.pywebview.api;
const entre = (valor, minimo, maximo) => Math.min(Math.max(valor, minimo), maximo);

// Ubicación del aviso

function ubicar(x, y, escala, formato = estado.formato) {
  const { ancho, alto } = estado.documento.paginas[estado.pagina];
  const [a, b] = FORMATOS[formato];
  escala = Math.min(entre(escala, ...ESCALA), ancho / a, alto / b);
  estado.formato = formato;
  estado.ubicaciones.set(estado.pagina, { x: entre(x, 0, ancho - a * escala), y: entre(y, 0, alto - b * escala), escala, formato });
}

function ubicacion() {
  const guardada = estado.ubicaciones.get(estado.pagina);
  if (guardada) {
    // El formato se comparte entre páginas, así que puede haber cambiado desde la última visita.
    if (guardada.formato !== estado.formato) ubicar(guardada.x, guardada.y, guardada.escala);
    return estado.ubicaciones.get(estado.pagina);
  }
  const { ancho, alto } = estado.documento.paginas[estado.pagina];
  const margen = Math.min(28, ancho / 10, alto / 10);
  const [a, b] = FORMATOS[estado.formato];
  const escala = Math.min(1, (ancho - 2 * margen) / a);
  ubicar(margen, alto - b * escala - margen, escala);
  return estado.ubicaciones.get(estado.pagina);
}

function estirar(x, y, ancho, alto) {
  ancho = Math.max(60, ancho);
  alto = Math.max(24, alto);
  const proporcion = ancho / alto;
  const formato = proporcion > 4.3 ? "franja" : proporcion < 1.66 ? "cuadro" : "estandar";
  const [a, b] = FORMATOS[formato];
  ubicar(x, y, Math.sqrt((ancho * alto) / (a * b)), formato);
}

function cambiarFormato(formato) {
  if (estado.documento) {
    const { x, y, escala } = ubicacion();
    const abajo = y + FORMATOS[estado.formato][1] * escala;
    ubicar(x, abajo - FORMATOS[formato][1] * escala, escala, formato);
  }
}

// Imágenes que dibuja Python

function opciones(cambios = {}) {
  return {
    estilo: estado.estilo, formato: estado.formato, fondo: estado.fondo, modo: estado.modo, razon: estado.razon,
    mostrarRazon: estado.mostrarRazon, persona: estado.gaudi ?? estado.persona,
    pagina: estado.pagina, ...(estado.documento ? ubicacion() : {}), ...cambios,
  };
}

/** Pide una imagen a la vez y descarta las que quedaron viejas. */
function cola(pedir, mostrar) {
  let ultima = null, pendiente = null, activa = false;
  return async function actualizar(clave, ...args) {
    if (clave === ultima && !pendiente) return;
    pendiente = { clave, args };
    if (activa) return;
    activa = true;
    while (pendiente) {
      const actual = pendiente;
      pendiente = null;
      const respuesta = await pedir(...actual.args);
      if (respuesta?.imagen) {
        ultima = actual.clave;
        if (!pendiente) mostrar(respuesta.imagen);
      }
    }
    activa = false;
  };
}

const pedirPagina = cola((indice, escala) => api().pagina(indice, escala), (imagen) => {
  $("imagen-pagina").src = imagen;
  $("aviso").hidden = estado.firmada || estado.pantalla === "lote-listo";
});
const pedirAviso = cola((o, escala) => api().aviso(o, escala), (imagen) => { $("imagen-aviso").src = imagen; });
const pedirInicio = cola((o, escala) => api().aviso(o, escala), (imagen) => { $("aviso-inicio").src = imagen; $("aviso-inicio").hidden = false; });
const pedirEstilo = {};

const puntos = () => window.devicePixelRatio || 1;
const clavePersona = () => JSON.stringify([estado.gaudi ?? estado.persona, estado.documento?.version, new Date().getMinutes()]);

function dibujarAvisos() {
  const comun = [estado.fondo, estado.modo, clavePersona(), versionFirma].join("|");
  if (estado.pantalla === "inicio") {
    const o = opciones({ formato: "estandar", mostrarRazon: false });
    pedirInicio([o.estilo, comun].join("|"), o, 1.2 * puntos() * DETALLE);
    return;
  }
  if (estado.firmada || estado.pantalla === "lote-listo") return;
  const escala = Math.round(ubicacion().escala * estado.zoom * puntos() * DETALLE * 20) / 20;
  pedirAviso([estado.estilo, estado.formato, estado.razon, estado.mostrarRazon, escala, comun].join("|"), opciones(), escala);
  if (estado.pantalla !== "editor") return;
  for (const id of Object.keys(ESTILOS)) {
    pedirEstilo[id](comun, opciones({ estilo: id, formato: "cuadro" }), 0.7 * puntos() * DETALLE);
  }
}

// Pantalla

function colocarAviso() {
  const { x, y, escala } = ubicacion();
  const [a, b] = FORMATOS[estado.formato];
  const { ancho, alto } = estado.documento.paginas[estado.pagina];
  Object.assign($("aviso").style, {
    left: `${x * estado.zoom}px`, top: `${y * estado.zoom}px`,
    width: `${a * escala * estado.zoom}px`, height: `${b * escala * estado.zoom}px`,
  });
  const marca = $("miniaturas").children[estado.pagina]?.querySelector("i");
  if (marca) {
    Object.assign(marca.style, {
      left: `${(x / ancho) * 100}%`, top: `${(y / alto) * 100}%`,
      width: `${((a * escala) / ancho) * 100}%`, height: `${((b * escala) / alto) * 100}%`,
    });
  }
}

function presionar(grupo, valor) {
  for (const boton of grupo.querySelectorAll("[data-valor]")) boton.setAttribute("aria-pressed", boton.dataset.valor === valor);
}

function dibujar() {
  const { pantalla, documento } = estado;
  document.body.dataset.pantalla = pantalla;
  document.body.dataset.modo = estado.modo;
  document.documentElement.dataset.tema = estado.tema;
  $("cambiar-tema").setAttribute("aria-label", estado.tema === "claro" ? "Cambiar a tema oscuro" : "Cambiar a tema claro");
  if (documento) {
    const pagina = documento.paginas[estado.pagina], total = documento.paginas.length;
    $("nombre-documento").textContent = documento.nombre;
    $("pagina-actual").textContent = `Página ${estado.pagina + 1} de ${total}`;
    $("pagina-anterior").disabled = estado.pagina === 0;
    $("pagina-siguiente").disabled = estado.pagina === total - 1;
    $("zoom").textContent = `${Math.round(estado.zoom * 100)} %`;
    $("zoom").setAttribute("aria-label", `Zoom ${Math.round(estado.zoom * 100)} %. Ajustar a la ventana`);
    $("pagina").style.width = `${pagina.ancho * estado.zoom}px`;
    $("pagina").style.height = `${pagina.alto * estado.zoom}px`;
    [...$("miniaturas").children].forEach((m, i) => {
      if (i === estado.pagina) m.setAttribute("aria-current", "page");
      else m.removeAttribute("aria-current");
    });
    const escala = estado.zoom * puntos();
    pedirPagina([documento.version, estado.pagina, escala.toFixed(3)].join("|"), estado.pagina, escala);
    colocarAviso();
  }
  $("abrir-otro").disabled = estado.ocupado || pantalla === "espera" || Boolean(loteGaudi);
  $("abrir-office").disabled = $("abrir-otro").disabled;
  for (const boton of $("pie-listo").querySelectorAll("button")) boton.disabled = estado.ocupado;
  presionar($("estilos"), estado.estilo);
  presionar($("formatos"), estado.formato);
  presionar($("modos"), estado.modo);
  $("cambiar-fondo").hidden = estado.estilo !== "personalizado";
  $("cambiar-fondo").textContent = estado.fondo === "oscuro" ? "Usar fondo claro" : "Usar fondo oscuro";
  $("mostrar-razon").disabled = !estado.razon;
  dibujarLote();
  dibujarAvisos();
}

function ajustarZoom() {
  const { ancho, alto } = estado.documento.paginas[estado.pagina];
  const mesa = $("mesa");
  estado.zoom = entre(Math.min((mesa.clientHeight - 46) / alto, (mesa.clientWidth - 46) / ancho), 0.3, 2);
  estado.ajustado = true;
}

function cambiarZoom(direccion) {
  const siguiente = direccion > 0 ? ZOOMS.find((z) => z > estado.zoom + 0.01) : ZOOMS.findLast((z) => z < estado.zoom - 0.01);
  if (!siguiente) return;
  estado.zoom = siguiente;
  estado.ajustado = false;
  dibujar();
}

// Ctrl + rueda (y el gesto de pellizcar en macOS) cambia el zoom y conserva el punto bajo el puntero.
let ruedaAcumulada = 0, ruedaPausa, paginaAcumulada = 0, paginaPausa, paginaEspera = 0;
function ruedaEnMesa(evento) {
  if (evento.ctrlKey) zoomConRueda(evento);
  else paginaConRueda(evento);
}

// Al llegar al borde de la página, la rueda sigue con la siguiente o vuelve a la anterior.
function paginaConRueda(evento) {
  if (!estado.documento || Math.abs(evento.deltaY) <= Math.abs(evento.deltaX)) return;
  const mesa = $("mesa"), bajando = evento.deltaY > 0;
  // Sigue las mismas reglas que los botones de página.
  const boton = $(bajando ? "pagina-siguiente" : "pagina-anterior");
  if (boton.disabled || !boton.offsetParent) return;
  const borde = bajando ? mesa.scrollTop + mesa.clientHeight >= mesa.scrollHeight - 1 : mesa.scrollTop <= 0;
  if (!borde) return;
  evento.preventDefault();
  // La inercia del panel táctil sigue enviando eventos: se espera a que pare antes de otro cambio.
  if (performance.now() < paginaEspera) {
    // Solo los pasos chicos (panel táctil) alargan la espera; la rueda del ratón vuelve a cambiar al rato.
    if (Math.abs(evento.deltaY) < 50) paginaEspera = performance.now() + 350;
    return;
  }
  clearTimeout(paginaPausa);
  paginaPausa = setTimeout(() => { paginaAcumulada = 0; }, 250);
  paginaAcumulada += evento.deltaY;
  if (Math.abs(paginaAcumulada) < 50) return;
  paginaAcumulada = 0;
  irPagina(estado.pagina + (bajando ? 1 : -1));
  if (!bajando) mesa.scrollTop = mesa.scrollHeight;
  paginaEspera = performance.now() + 350;
}

function zoomConRueda(evento) {
  if (!estado.documento) return;
  evento.preventDefault();
  clearTimeout(ruedaPausa);
  ruedaPausa = setTimeout(() => { ruedaAcumulada = 0; }, 250);
  ruedaAcumulada += evento.deltaY;
  if (Math.abs(ruedaAcumulada) < 40) return;
  const mesa = $("mesa"), caja = mesa.getBoundingClientRect();
  const x = evento.clientX - caja.left, y = evento.clientY - caja.top;
  const fraccionX = (mesa.scrollLeft + x) / mesa.scrollWidth, fraccionY = (mesa.scrollTop + y) / mesa.scrollHeight;
  const anterior = estado.zoom;
  cambiarZoom(ruedaAcumulada < 0 ? 1 : -1);
  ruedaAcumulada = 0;
  if (estado.zoom !== anterior) {
    mesa.scrollLeft = fraccionX * mesa.scrollWidth - x;
    mesa.scrollTop = fraccionY * mesa.scrollHeight - y;
  }
}

function irPagina(indice) {
  estado.pagina = entre(indice, 0, estado.documento.paginas.length - 1);
  if (estado.ajustado) ajustarZoom();
  $("imagen-pagina").removeAttribute("src");
  $("mesa").scrollTo(0, 0);
  dibujar();
  $("miniaturas").children[estado.pagina].scrollIntoView({ block: "nearest" });
}

function mostrarError(id, mensaje) {
  $(id).textContent = mensaje ?? "";
  $(id).hidden = !mensaje;
}

function ir(pantalla) {
  clearTimeout(revisionGaudi);
  estado.pantalla = pantalla;
  for (const id of ["error-inicio", "error-editor", "error-tarjeta", "error-gaudi", "error-pasos"]) mostrarError(id);
  $("nota-editor").hidden = $("nota-pasos").hidden = $("resultado").hidden = true;
  $("documento-en-firma").hidden = true;
  $("pie-espera").hidden = pantalla !== "espera";
  $("pie-gaudi-siguiente").hidden = pantalla !== "gaudi-siguiente";
  $("pie-listo").hidden = pantalla !== "listo" && pantalla !== "lote-listo";
  $("resultados-lote").hidden = pantalla !== "lote-listo";
  $("pasos").hidden = pantalla === "lote-listo";
  $("pin").value = "";
  $("pin").classList.remove("mal");
  if (pantalla !== "gaudi" && pantalla !== "espera" && pantalla !== "listo") estado.gaudi = null;
  dibujar();
}

// Miniaturas

const visibles = new IntersectionObserver((entradas) => {
  for (const { isIntersecting, target } of entradas) {
    if (!isIntersecting) continue;
    visibles.unobserve(target);
    const indice = Number(target.dataset.indice);
    const { version, paginas } = estado.documento;
    api().pagina(indice, (70 / paginas[indice].ancho) * puntos() * DETALLE).then((respuesta) => {
      if (respuesta.imagen && estado.documento?.version === version) target.querySelector("img").src = respuesta.imagen;
    });
  }
}, { rootMargin: "200px" });

function crearMiniaturas() {
  visibles.disconnect();
  $("miniaturas").replaceChildren(...estado.documento.paginas.map(({ ancho, alto }, i) => {
    const boton = document.createElement("button");
    boton.type = "button";
    boton.className = "miniatura";
    boton.dataset.indice = i;
    boton.setAttribute("aria-label", `Página ${i + 1}`);
    const hoja = document.createElement("span"), numero = document.createElement("span"), imagen = new Image();
    hoja.style.height = `${(70 * alto) / ancho}px`;
    imagen.alt = "";
    imagen.draggable = false;
    hoja.append(imagen, document.createElement("i"));
    numero.textContent = i + 1;
    boton.append(hoja, numero);
    boton.addEventListener("click", () => irPagina(i));
    return boton;
  }));
  for (const miniatura of $("miniaturas").children) visibles.observe(miniatura);
}

// Documento

let version = 0;

function datosAviso() {
  const { pagina, x, y, escala, formato, estilo, fondo, razon, mostrarRazon } = opciones();
  return { pagina, x, y, escala, formato, estilo, fondo, razon, mostrarRazon, huella: estado.documento.huella };
}

function dibujarLote() {
  const activo = documentos.get(estado.documento?.id);
  const enEditor = estado.pantalla === "editor";
  if (enEditor && activo?.aviso && JSON.stringify(activo.aviso) !== JSON.stringify(datosAviso())) {
    activo.aviso = null;
  }
  const falta = pendientes();
  const listos = falta.filter((doc) => doc.aviso).length;
  const lista = $("documentos-lote");
  $("barra-lote").hidden = !esLote();
  if (esLote()) {
    const nombres = new Map();
    for (const { nombre } of documentos.values()) nombres.set(nombre, (nombres.get(nombre) ?? 0) + 1);
    const filas = [...documentos.values()].map(({ id, nombre, carpeta, aviso, resultado }) => [
      id, nombres.get(nombre) > 1 ? `${nombre} (${carpeta})` : nombre, carpeta,
      resultado ? "Firmado" : aviso ? "Listo" : "Pendiente",
    ]);
    const clave = JSON.stringify(filas);
    if (clave !== claveListaLote) {
      lista.replaceChildren(...filas.map(([id, nombre, carpeta, situacion]) => {
        const opcion = new Option(`${nombre} · ${situacion}`, id);
        opcion.title = `${carpeta} · ${nombre}`;
        opcion.disabled = situacion === "Firmado";
        return opcion;
      }));
      claveListaLote = clave;
    }
    lista.value = seleccionFallida ?? activo?.id ?? "";
    lista.disabled = !enEditor || estado.ocupado || Boolean(loteGaudi);
    $("quitar-pdf").disabled = lista.disabled;
    $("estado-lote").textContent = falta.length ? `${listos} de ${falta.length} avisos listos` : "Todos firmados";
  }
  $("guardar-aviso").hidden = !esLote();
  $("guardar-aviso").disabled = estado.ocupado || Boolean(seleccionFallida || activo?.aviso || activo?.resultado);
  $("guardar-aviso").textContent = activo?.aviso ? "Posición guardada" : "Guardar posición";
  $("continuar").textContent = esLote() ? "Firmar todos" : estado.modo === "gaudi" ? "Continuar con GAUDI" : "Continuar con la tarjeta";
  $("continuar").disabled = estado.ocupado || (esLote() && (seleccionFallida || !falta.length || listos !== falta.length));
}

function recibirDocumento(respuesta) {
  if (respuesta.error) {
    if (estado.pantalla === "inicio" || estado.pantalla === "editor") mostrarError(`error-${estado.pantalla}`, respuesta.error);
    return;
  }
  if (!respuesta.documento) return;
  seleccionFallida = null;
  guardarBorradorActivo();
  if (respuesta.documentos && (estado.pantalla === "listo" || !pendientes().length)) documentos.clear();
  for (const doc of respuesta.documentos ?? []) {
    if (!documentos.has(doc.id)) documentos.set(doc.id, doc);
  }
  const registro = documentos.get(respuesta.documento.id);
  const documento = { ...respuesta.documento, version: ++version,
    compatibilidadAcrobat: registro?.compatibilidadAcrobat ?? Boolean(respuesta.documento.etiquetado) };
  Object.assign(estado, { documento, pagina: 0, ubicaciones: new Map(), firmada: false, ajustado: true }, registro?.borrador);
  if (registro) registro.etiquetado = documento.etiquetado;
  $("razon").value = estado.razon;
  $("mostrar-razon").checked = estado.mostrarRazon;
  $("imagen-pagina").removeAttribute("src");
  $("aviso").hidden = false;
  document.body.dataset.pantalla = "editor"; // La mesa necesita medidas antes de calcular el zoom.
  crearMiniaturas();
  ajustarZoom();
  ir("editor");
  if (respuesta.documentos && estado.modo === "gaudi" && !accesoGaudi) pedirAccesoGaudi();
}

function guardarBorradorActivo() {
  const activo = documentos.get(estado.documento?.id);
  if (!activo || activo.resultado) return;
  const { pagina, ubicaciones, formato, estilo, fondo, razon, mostrarRazon } = estado;
  activo.borrador = { pagina, ubicaciones, formato, estilo, fondo, razon, mostrarRazon };
  activo.compatibilidadAcrobat = estado.documento.compatibilidadAcrobat;
}

async function abrir() {
  if (estado.ocupado || estado.pantalla === "espera" || loteGaudi) return;
  clearTimeout(revisionGaudi);
  estado.ocupado = true;
  try {
    recibirDocumento(await api().elegir_pdf());
  } finally {
    estado.ocupado = false;
    dibujar();
    if (estado.pantalla === "espera") programarRevisionGaudi();
  }
}

async function activarPdf(id) {
  estado.ocupado = true;
  dibujar();
  try {
    const respuesta = await api().activar_pdf(id);
    if (respuesta.error) {
      seleccionFallida = id;
      documentos.get(id).aviso = null;
    }
    recibirDocumento(respuesta);
    return respuesta;
  } finally {
    estado.ocupado = false;
    dibujar();
  }
}

async function guardarAviso() {
  const actual = documentos.get(estado.documento.id);
  actual.aviso = datosAviso();
  guardarBorradorActivo();
  const siguiente = pendientes().find((doc) => !doc.aviso);
  if (siguiente) await activarPdf(siguiente.id);
  else dibujar();
}

async function quitarPdf() {
  if (seleccionFallida) {
    documentos.delete(seleccionFallida);
    seleccionFallida = null;
    mostrarError("error-editor");
    dibujar();
    return;
  }
  const id = estado.documento.id;
  const siguiente = pendientes().find((doc) => doc.id !== id);
  if (siguiente) {
    if ((await activarPdf(siguiente.id)).error) return;
    documentos.delete(id);
    dibujar();
  } else {
    documentos.delete(id);
    mostrarResultadoLote();
  }
}

// Tarjeta

// En macOS, el controlador de la tarjeta puede pedir acceso a la red local: se explica antes de cargarlo.
function antesDeLaTarjeta() {
  if (!explicarRedLocal) return Promise.resolve();
  explicarRedLocal = false;
  const dialogo = $("red-local");
  return new Promise((listo) => {
    dialogo.addEventListener("close", () => { api().marcar_red_local_explicada(); listo(); }, { once: true });
    dialogo.showModal();
  });
}

async function buscarTarjeta() {
  await antesDeLaTarjeta();
  $("estado-tarjeta").textContent = "Buscando la tarjeta…";
  $("buscar-tarjeta").textContent = "Buscar de nuevo";
  $("buscar-tarjeta").hidden = true;
  const respuesta = await api().buscar_tarjeta();
  if (respuesta.error) {
    $("estado-tarjeta").textContent = respuesta.error;
    $("buscar-tarjeta").hidden = false;
  } else {
    estado.persona = respuesta.identidad;
    $("estado-tarjeta").textContent = `Tarjeta conectada: ${respuesta.identidad.nombre}`;
    dibujar();
  }
  return respuesta;
}

function mostrarDestino(destino) {
  $("destino-archivo").textContent = $("destino-archivo").title = destino.archivo;
  $("destino-carpeta").textContent = $("destino-carpeta").title = destino.carpeta;
}

function mostrarDatosTarjeta(respuesta) {
  $("tarjeta-nombre").textContent = respuesta.identidad.nombre;
  $("tarjeta-identificacion").textContent = `${respuesta.identidad.tipo} ${respuesta.identidad.identificacion}`;
  $("tarjeta-emisor").textContent = `Certificado de ${respuesta.emisor}`;
}

function mostrarFalloTarjeta(respuesta) {
  const revisar = Boolean(respuesta.revisarTarjeta);
  $("revisar-tarjeta").hidden = !revisar;
  $("ir-soporte").hidden = !respuesta.actualizarSoftware;
  $("pin").disabled = $("confirmar-tarjeta").disabled = revisar;
  $("pin").classList.toggle("mal", Boolean(respuesta.pinIncorrecto));
  mostrarError("error-tarjeta", respuesta.error);
  $(revisar ? "revisar-tarjeta" : "pin").focus();
}

async function revisarTarjeta() {
  if (estado.ocupado) return;
  estado.ocupado = true;
  try {
    const respuesta = await conEspera($("revisar-tarjeta"), "Buscando la tarjeta…", buscarTarjeta);
    if (respuesta.error) return mostrarFalloTarjeta({ ...respuesta, revisarTarjeta: true });
    mostrarDatosTarjeta(respuesta);
    mostrarFalloTarjeta({});
  } catch {
    mostrarFalloTarjeta({ error: "No se pudo comprobar la tarjeta.", revisarTarjeta: true });
  } finally {
    estado.ocupado = false;
    dibujar();
  }
}

async function conEspera(boton, texto, tarea) {
  const original = boton.textContent;
  boton.disabled = true;
  boton.textContent = texto;
  try {
    return await tarea();
  } finally {
    boton.disabled = false;
    boton.textContent = original;
  }
}

async function continuar() {
  if (estado.ocupado || $("continuar").disabled) return;
  mostrarError("error-editor");
  $("nota-editor").hidden = true;
  guardarBorradorActivo();
  if (estado.modo === "gaudi") {
    if (!accesoGaudi) return pedirAccesoGaudi(continuar);
    const persona = identidadGaudi ?? estado.persona ?? { nombre: "", identificacion: "", tipo: "Cédula" };
    $("gaudi-nombre").value = persona.nombre;
    $("gaudi-numero").value = persona.identificacion;
    $("gaudi-tipo").value = persona.tipo;
    const etiquetado = esLote() ? pendientes().some((doc) => doc.etiquetado) : estado.documento.etiquetado;
    $("opcion-acrobat").hidden = !etiquetado;
    $("gaudi-acrobat").checked = esLote() ? etiquetado : estado.documento.compatibilidadAcrobat;
    $("confirmar-gaudi").textContent = esLote() ? `Firmar ${cantidadPdf(pendientes().length)} con GAUDI` : "Preparar para GAUDI";
    ajustarNumeroGaudi();
    estado.gaudi = leerGaudi();
    ir("gaudi");
    $("gaudi-nombre").focus();
    return;
  }
  estado.ocupado = true;
  let respuesta, destino;
  try {
    respuesta = await conEspera($("continuar"), "Leyendo la tarjeta…", buscarTarjeta);
    if (!respuesta.error && !esLote()) destino = await api().proponer_destino();
  } finally {
    estado.ocupado = false;
    dibujar();
  }
  if (respuesta.error) return mostrarError("error-editor", respuesta.error);
  if (destino?.error) return mostrarError("error-editor", destino.error);
  mostrarDatosTarjeta(respuesta);
  $("cambiar-destino").hidden = esLote();
  $("confirmar-tarjeta").textContent = esLote() ? `Firmar ${cantidadPdf(pendientes().length)}` : "Firmar PDF";
  mostrarDestino(destino ?? { archivo: `${pendientes().length} copias firmadas`, carpeta: "Junto a cada PDF original" });
  ir("tarjeta");
  mostrarFalloTarjeta({});
}

// Pasos

const ICONOS = {
  hecho: ["Listo", '<circle cx="14" cy="14" r="13"/><path d="M8.5 14.5L12.3 18.2L19.5 10.5"/>'],
  ahora: ["En curso", '<circle cx="14" cy="14" r="11.5"/><path d="M14 2.5A11.5 11.5 0 0 1 25.5 14"/>'],
  falta: ["Pendiente", '<circle cx="14" cy="14" r="12"/>'],
  fallo: ["Requiere revisión", '<circle cx="14" cy="14" r="11.5"/><path d="M14 8V15M14 19V20"/>'],
};

function mostrarPasos(titulo, pasos, actual) {
  $("pasos-titulo").textContent = titulo;
  $("pasos").replaceChildren(...pasos.map(([nombre, detalle], i) => {
    const situacion = i < actual ? "hecho" : i === actual ? "ahora" : "falta";
    const fila = document.createElement("li");
    fila.innerHTML = `<svg viewBox="0 0 28 28" class="${situacion}" role="img" aria-label="${ICONOS[situacion][0]}">${ICONOS[situacion][1]}</svg><div><strong></strong><span class="ayuda"></span></div>`;
    fila.querySelector("strong").textContent = nombre;
    fila.querySelector("span").textContent = detalle;
    return fila;
  }));
}

const PASOS_TARJETA = [
  ["Firma con la tarjeta", "No la retirés del lector."],
  ["Sello de tiempo", "Se pide al SINPE."],
  ["Datos de validación", "Permiten comprobar la firma con los años."],
];
const PASOS_GAUDI = [
  ["Copia preparada", "El aviso ya está en el documento."],
  ["Aprobación en GAUDI", "Buscá la solicitud en tu teléfono."],
  ["Comprobación", "Empieza cuando GAUDI guarda la copia firmada."],
];
const PASOS_GAUDI_ASISTIDA = [
  ["Copia preparada", "Se muestra en el Finder."],
  ["Firma en el Agente GAUDI", "Elegí Firmar en el agente (Control + Option + F), arrastrá la copia y aprobá en tu teléfono."],
  ["Comprobación", "Empieza cuando guardás la copia firmada en la misma carpeta."],
];
const pasosGaudi = () => (document.documentElement.dataset.sistema === "macos" ? PASOS_GAUDI_ASISTIDA : PASOS_GAUDI);

function terminar(resultado, persona) {
  documentos.get(estado.documento.id).resultado = resultado;
  estado.firmada = Boolean(resultado.visible);
  if (estado.firmada) estado.documento.version = ++version;
  ir("listo");
  mostrarPasos("Tu copia está firmada", [
    ["Firma digital", persona.nombre], [resultado.sello ?? "Sello de tiempo", resultado.hora_sello ?? "Guardado dentro del PDF."],
    ["Datos de validación", "Guardados dentro del PDF."],
  ], 3);
  $("abrir-copia").textContent = resultado.archivo;
  $("resultado-carpeta").textContent = resultado.carpeta;
  $("resultado").hidden = false;
  if (resultado.nota) {
    $("nota-pasos").textContent = resultado.nota;
    $("nota-pasos").hidden = false;
  }
  $("pasos-titulo").focus();
}

function mostrarDocumentoEnFirma(id, orden, total) {
  const fila = $("documento-en-firma");
  fila.textContent = `${orden} de ${total} · ${documentos.get(id).nombre}`;
  fila.hidden = false;
}

function mostrarResultadoLote(error, fallo) {
  loteGaudi = null;
  falloLote = fallo;
  const firmados = [...documentos.values()].filter((doc) => doc.resultado);
  ir("lote-listo");
  $("aviso").hidden = true;
  $("pasos-titulo").textContent = `${firmados.length} de ${documentos.size} PDFs firmados`;
  $("resultados-lote").replaceChildren(...firmados.map(({ id, resultado }) => {
    const fila = document.createElement("li"), abrir = document.createElement("button"), carpeta = document.createElement("span");
    abrir.type = "button";
    abrir.className = "enlace";
    abrir.textContent = resultado.archivo;
    abrir.addEventListener("click", async () => {
      const respuesta = await api().abrir_copia_lote(id);
      if (respuesta.error) mostrarError("error-pasos", respuesta.error);
    });
    carpeta.className = "ayuda";
    carpeta.textContent = resultado.carpeta;
    fila.append(abrir, carpeta);
    return fila;
  }));
  if (error) mostrarError("error-pasos", fallo ? `${documentos.get(fallo).nombre}: ${error}` : error);
  $("pasos-titulo").focus();
}

async function regresar() {
  if (estado.ocupado) return;
  const falta = pendientes();
  const siguiente = falta.find((doc) => doc.id === falloLote) ?? falta[0] ??
    documentos.get(estado.documento?.id) ?? documentos.values().next().value;
  if (!siguiente) return nuevo();
  const respuesta = await activarPdf(siguiente.id);
  if (respuesta.error) {
    ir("editor");
    return mostrarError("error-editor", respuesta.error);
  }
  if (!falta.length) {
    for (const doc of documentos.values()) delete doc.resultado;
  }
  falloLote = null;
  dibujar();
}

async function nuevo() {
  if (estado.ocupado) return;
  estado.ocupado = true;
  dibujar();
  let respuesta;
  try {
    respuesta = await api().nuevo();
  } catch {
    respuesta = { error: "No se pudo iniciar otra sesión de firma. Probá de nuevo." };
  } finally {
    estado.ocupado = false;
    dibujar();
  }
  if (respuesta.error) return mostrarError("error-pasos", respuesta.error);
  documentos.clear();
  falloLote = seleccionFallida = null;
  accesoGaudi = false;
  Object.assign(estado, { documento: null, pagina: 0, ubicaciones: new Map(), formato: "estandar",
    razon: "", mostrarRazon: true, firmada: false });
  visibles.disconnect();
  $("miniaturas").replaceChildren();
  $("resultados-lote").replaceChildren();
  $("imagen-pagina").removeAttribute("src");
  ir("inicio");
  $("abrir").focus();
}

async function firmarLoteConTarjeta(pin) {
  firmaEnCurso = pendientes().map(({ id, aviso }) => ({ id, aviso }));
  mostrarDocumentoEnFirma(firmaEnCurso[0].id, 1, firmaEnCurso.length);
  let respuesta;
  try {
    respuesta = await api().firmar_lote(firmaEnCurso, pin);
  } catch {
    respuesta = { error: "No se pudo completar el lote." };
  } finally {
    firmaEnCurso = null;
    estado.ocupado = false;
  }
  for (const resultado of respuesta.resultados ?? []) documentos.get(resultado.id).resultado = resultado;
  if (!respuesta.resultados?.length && (respuesta.revisarTarjeta || respuesta.pinIncorrecto || respuesta.actualizarSoftware)) {
    ir("tarjeta");
    return mostrarFalloTarjeta(respuesta);
  }
  mostrarResultadoLote(respuesta.error, respuesta.fallo);
}

async function firmar(evento) {
  evento.preventDefault();
  const pin = $("pin").value;
  if (estado.ocupado || $("confirmar-tarjeta").disabled) return;
  if (!pin) {
    $("pin").classList.add("mal");
    mostrarError("error-tarjeta", "Ingresá el PIN de la tarjeta.");
    return $("pin").focus();
  }
  estado.ocupado = true;
  ir("firmando");
  mostrarPasos(esLote() ? "Firmando el lote" : "Firmando tu PDF", PASOS_TARJETA, 0);
  if (esLote()) return firmarLoteConTarjeta(pin);
  let respuesta;
  try {
    respuesta = await api().firmar(opciones(), pin);
  } catch {
    respuesta = { error: "No se pudo confirmar el resultado de la firma." };
  } finally {
    estado.ocupado = false;
  }
  if (respuesta.error) {
    ir("tarjeta");
    return mostrarFalloTarjeta(respuesta);
  }
  terminar(respuesta, estado.persona);
}

// GAUDI

function pedirAccesoGaudi(alConectar = null) {
  const dialogo = $("acceso-gaudi");
  if (dialogo.open) return;
  alConectarGaudi = alConectar;
  $("ayuda-reenvio-gaudi").hidden = estado.pantalla !== "espera";
  mostrarError("error-acceso-gaudi");
  dialogo.showModal();
}

const leerGaudi = () => ({ nombre: $("gaudi-nombre").value, identificacion: $("gaudi-numero").value, tipo: $("gaudi-tipo").value });

function ajustarNumeroGaudi(campo = $("gaudi-numero"), tipo = $("gaudi-tipo").value) {
  const cedula = tipo === "Cédula";
  campo.inputMode = cedula ? "numeric" : "text";
  campo.placeholder = cedula ? "0-0000-0000" : "";
  if (!cedula) return;

  const { value, selectionStart, selectionEnd, selectionDirection } = campo;
  const digitos = value.replace(/\D/g, "");
  // Los certificados pueden traer la provincia con un cero adicional.
  const ceroInicial = /^0[1-9]\d{8}$/.test(digitos) ? 1 : 0;
  const numero = digitos.slice(ceroInicial);
  const conGuiones = [numero.slice(0, 1), numero.slice(1, 5), numero.slice(5)].filter(Boolean).join("-");
  if (value === conGuiones) return;

  const posicion = (indice) => {
    const cantidad = Math.max(0, value.slice(0, indice).replace(/\D/g, "").length - ceroInicial);
    return cantidad + Number(cantidad > 1) + Number(cantidad > 5);
  };
  campo.value = conGuiones;
  campo.setSelectionRange(posicion(selectionStart), posicion(selectionEnd), selectionDirection);
}

function borrarJuntoAlGuion(evento) {
  const campo = evento.currentTarget;
  const cursor = campo.selectionStart;
  if ($("gaudi-tipo").value !== "Cédula" || cursor !== campo.selectionEnd) return;
  // Si el cursor está frente a un separador, borrá el dígito vecino.
  if (evento.inputType === "deleteContentBackward" && campo.value[cursor - 1] === "-") {
    campo.setSelectionRange(cursor - 1, cursor - 1);
  } else if (evento.inputType === "deleteContentForward" && campo.value[cursor] === "-") {
    campo.setSelectionRange(cursor + 1, cursor + 1);
  }
}

async function prepararGaudi(evento) {
  evento.preventDefault();
  if (estado.ocupado || !accesoGaudi) return;
  estado.gaudi = leerGaudi();
  const compatibilidadAcrobat = $("gaudi-acrobat").checked;
  if (esLote()) {
    loteGaudi = { documentos: pendientes(), persona: estado.gaudi, compatibilidadAcrobat, indice: 0 };
    return siguienteGaudi();
  }
  estado.ocupado = true;
  const boton = evento.submitter ?? $("formulario-gaudi").querySelector("[type=submit]");
  const respuesta = await conEspera(boton, "Preparando la copia…", () => api().preparar_gaudi(opciones({ compatibilidadAcrobat })));
  estado.ocupado = false;
  if (respuesta.error) return mostrarError("error-gaudi", respuesta.error);
  mostrarEsperaGaudi(respuesta);
}

async function siguienteGaudi() {
  const lote = loteGaudi;
  const actual = lote.documentos[lote.indice];
  if (!actual) return mostrarResultadoLote();
  const seleccion = await activarPdf(actual.id);
  if (seleccion.error || !actual.aviso) {
    return mostrarResultadoLote(seleccion.error ?? "Revisá la posición del aviso en este PDF.", actual.id);
  }
  estado.ocupado = true;
  ir("firmando");
  estado.gaudi = lote.persona;
  mostrarPasos("Preparando el PDF para GAUDI", pasosGaudi(), 0);
  mostrarDocumentoEnFirma(actual.id, lote.indice + 1, lote.documentos.length);
  let respuesta;
  try {
    respuesta = await api().preparar_gaudi({ ...actual.aviso, modo: "gaudi", persona: lote.persona,
      compatibilidadAcrobat: lote.compatibilidadAcrobat });
  } catch {
    respuesta = { error: "No se pudo preparar el PDF para GAUDI." };
  } finally {
    estado.ocupado = false;
  }
  if (respuesta.error) return mostrarResultadoLote(respuesta.error, actual.id);
  mostrarEsperaGaudi(respuesta);
  mostrarDocumentoEnFirma(actual.id, lote.indice + 1, lote.documentos.length);
}

function mostrarEsperaGaudi(respuesta) {
  ir("espera");
  $("mostrar-copia-gaudi").hidden = !respuesta.asistida;
  if (respuesta.asistida) {
    // En macOS el agente no recibe archivos de otras aplicaciones: se le arrastra la copia.
    mostrarPasos("Firmá la copia en el Agente GAUDI", pasosGaudi(), 1);
    $("nota-pasos").textContent = `La copia es ${respuesta.archivo} y está en ${respuesta.carpeta}. Guardá la copia firmada en esa misma carpeta.`;
    $("nota-pasos").hidden = false;
  } else {
    mostrarPasos("Aprobá la firma en tu teléfono", pasosGaudi(), 1);
  }
  if (!respuesta.abierta && !respuesta.asistida) {
    $("nota-pasos").textContent = `Si GAUDI no se abrió, elegí esta copia desde el Agente GAUDI. ${respuesta.ruta}`;
    $("nota-pasos").hidden = false;
  }
  programarRevisionGaudi();
}

function programarRevisionGaudi() {
  clearTimeout(revisionGaudi);
  if ($("acceso-gaudi").open) return;
  revisionGaudi = setTimeout(() => recibirGaudi(() => api().comprobar_gaudi()), 2000);
}

async function recibirGaudi(pedir, boton) {
  if (estado.ocupado || estado.pantalla !== "espera") return;
  clearTimeout(revisionGaudi);
  if (boton) mostrarError("error-pasos");
  estado.ocupado = true;
  let respuesta;
  try {
    respuesta = await (boton ? conEspera(boton, "Comprobando…", pedir) : pedir());
  } catch {
    respuesta = { error: "No se pudo comprobar la copia. Volvé a intentar o elegí el archivo firmado." };
  } finally {
    estado.ocupado = false;
  }
  if (respuesta.error) {
    $("pasos-titulo").textContent = "Revisá la copia de GAUDI";
    const indicador = $("pasos").querySelector(".ahora");
    if (indicador) {
      indicador.classList.replace("ahora", "fallo");
      indicador.setAttribute("aria-label", ICONOS.fallo[0]);
      indicador.innerHTML = ICONOS.fallo[1];
    }
    mostrarError("error-pasos", respuesta.error);
  } else if (respuesta.ruta) {
    mostrarEsperaGaudi(respuesta);
    if (loteGaudi) mostrarDocumentoEnFirma(estado.documento.id, loteGaudi.indice + 1, loteGaudi.documentos.length);
  } else if (respuesta.archivo) {
    identidadGaudi = estado.persona = estado.gaudi;
    if (loteGaudi) {
      loteGaudi.documentos[loteGaudi.indice].resultado = respuesta;
      loteGaudi.indice += 1;
      if (loteGaudi.indice === loteGaudi.documentos.length) return mostrarResultadoLote();
      estado.firmada = Boolean(respuesta.visible);
      if (estado.firmada) estado.documento.version = ++version;
      ir("gaudi-siguiente");
      mostrarPasos("PDF firmado", pasosGaudi(), 3);
      mostrarDocumentoEnFirma(estado.documento.id, loteGaudi.indice, loteGaudi.documentos.length);
      $("nota-pasos").textContent = "Cerrá el aviso de éxito del Agente GAUDI. Cuando esté listo, enviá el siguiente PDF.";
      $("nota-pasos").hidden = false;
      return $("gaudi-siguiente").focus();
    }
    terminar(respuesta, estado.gaudi);
  } else {
    if (boton && respuesta.pendiente) {
      mostrarPasos("Esperando la copia firmada", pasosGaudi(), 1);
      $("nota-pasos").textContent = respuesta.pendiente;
      $("nota-pasos").hidden = false;
    }
    programarRevisionGaudi();
  }
  dibujar();
}

async function cancelarGaudi() {
  if (estado.ocupado) return;
  clearTimeout(revisionGaudi);
  estado.ocupado = true;
  try {
    const respuesta = await api().cancelar_gaudi();
    if (respuesta.error) {
      mostrarError("error-pasos", respuesta.error);
      programarRevisionGaudi();
    } else if (loteGaudi) {
      accesoGaudi = false;
      mostrarResultadoLote(null, estado.documento.id);
    } else {
      accesoGaudi = false;
      ir("editor");
    }
  } finally {
    estado.ocupado = false;
    dibujar();
  }
}

// Conexiones

/** Aplica el cambio, redibuja y recuerda la elección para la próxima vez. */
function elegir(cambios) {
  Object.assign(estado, cambios);
  dibujar();
  const { estilo, fondo, tema, modo } = estado;
  api().guardar_preferencias({ estilo, fondo, tema, modo });
}

// En macOS no hay instalador que revise el software oficial: se avisa al abrir eSign.
function revisarRequisitos(requisitos) {
  const dialogo = $("requisitos");
  $("portal-tarjeta").addEventListener("click", () => api().abrir_portal("tarjeta"));
  $("portal-gaudi").addEventListener("click", () => api().abrir_portal("gaudi"));
  $("cerrar-requisitos").addEventListener("click", () => dialogo.close());
  if (requisitos && !requisitos.tarjeta && !requisitos.gaudi) dialogo.showModal();
}

function conectarAcerca({ version, puedeActualizar, puedeReiniciar, actualizacionesAutomaticas, sistema }) {
  const dialogo = $("acerca"), boton = $("buscar-actualizaciones"), mensaje = $("estado-actualizacion");
  const reiniciar = $("reiniciar-actualizacion");
  const descarga = $("descarga-manual");
  const automaticas = $("actualizaciones-automaticas");
  const progreso = $("progreso-actualizacion"), barra = $("barra-actualizacion");
  let ultimoEstado, seguimiento, descargando = false;
  const textos = {
    al_dia: "Tenés la versión más reciente.",
    disponible: "Hay una actualización disponible.",
    preparada: "Actualización descargada.",
    sin_canal: "La búsqueda de actualizaciones está disponible en la edición instalada.",
    en_curso: "Ya hay una búsqueda en curso. Probá de nuevo en unos segundos.",
    error: "No se pudo completar la búsqueda. Probá de nuevo.",
  };
  const mostrarEstado = (estado) => {
    // Mientras la barra avanza, el resultado de una consulta no la tapa. La descarga termina con «preparada» o «error».
    if (descargando && !["preparada", "error"].includes(estado)) return;
    descargando = false;
    ultimoEstado = estado;
    progreso.hidden = true;
    $("abrir-acerca").classList.toggle("novedad", estado === "disponible" && sistema === "macos");
    const enWindows = sistema !== "macos";
    mensaje.textContent = estado === "preparada" && !puedeReiniciar
      ? `${textos.preparada} Volvé a abrir eSign para instalarla.` : textos[estado] ?? textos.error;
    // En Windows la actualización se instala desde acá. El instalador queda para un error o la versión portátil.
    descarga.hidden = !(["error", "sin_canal"].includes(estado) || (estado === "disponible" && !enWindows));
    reiniciar.hidden = !(estado === "preparada" && puedeReiniciar);
    boton.hidden = !puedeActualizar || !reiniciar.hidden;
    boton.textContent = estado === "disponible" && enWindows ? "Descargar e instalar" : "Buscar actualizaciones";
  };
  $("version-esign").textContent = `Versión ${version}`;
  boton.hidden = !puedeActualizar;
  $("opcion-actualizaciones").hidden = !puedeActualizar;
  automaticas.checked = actualizacionesAutomaticas;
  if (!puedeActualizar) mostrarEstado("sin_canal");
  // macOS no se actualiza solo: al abrir se busca una vez y el botón de Acerca muestra un punto si hay versión nueva.
  else if (sistema === "macos") buscar(false);
  // La descarga ocurre en otro proceso. Mientras el diálogo está abierto, se consulta su avance.
  async function seguirDescarga() {
    clearTimeout(seguimiento);
    if (!dialogo.open || !puedeActualizar) return;
    let porcentaje = null;
    try {
      porcentaje = (await api().avance_actualizacion()).porcentaje ?? null;
    } catch {
      porcentaje = null;
    }
    if (porcentaje !== null) {
      descargando = true;
      progreso.hidden = false;
      barra.value = porcentaje;
      mensaje.textContent = `Descargando la actualización… ${porcentaje} %`;
      descarga.hidden = true;
    } else if (descargando) {
      descargando = false;
      progreso.hidden = true;
      if (!boton.disabled) buscar(false);
    }
    seguimiento = setTimeout(seguirDescarga, 500);
  }
  $("abrir-acerca").addEventListener("click", () => {
    dialogo.showModal();
    if (puedeActualizar) {
      buscar(false);
      seguirDescarga();
    }
  });
  dialogo.addEventListener("close", () => clearTimeout(seguimiento));
  $("cerrar-acerca").addEventListener("click", () => dialogo.close());
  $("ver-licencia").addEventListener("click", () => api().abrir_licencia());
  descarga.addEventListener("click", () => api().abrir_instalador());
  async function buscar(descargar) {
    if (boton.disabled) return;
    boton.disabled = true;
    descarga.hidden = true;
    mensaje.textContent = "Buscando actualizaciones…";
    try {
      const respuesta = await api().buscar_actualizaciones(descargar);
      mostrarEstado(Object.hasOwn(textos, respuesta?.estado) ? respuesta.estado : "error");
    } catch {
      mostrarEstado("error");
    } finally {
      boton.disabled = false;
    }
  }
  // Con una versión disponible, el botón la descarga aunque las automáticas estén desactivadas: lo pide la persona.
  boton.addEventListener("click", () => buscar(ultimoEstado === "disponible" || automaticas.checked));
  reiniciar.addEventListener("click", async () => {
    const respuesta = await conEspera(reiniciar, "Reiniciando…", () => api().reiniciar_para_actualizar());
    if (respuesta?.error) mensaje.textContent = respuesta.error;
  });
  automaticas.addEventListener("change", async () => {
    const habilitadas = automaticas.checked;
    automaticas.disabled = true;
    try {
      const respuesta = await api().configurar_actualizaciones(habilitadas);
      if (respuesta.error) throw new Error(respuesta.error);
      if (!boton.disabled && ultimoEstado) mostrarEstado(ultimoEstado);
    } catch {
      automaticas.checked = !habilitadas;
      mensaje.textContent = "No se pudo guardar la preferencia.";
    } finally {
      automaticas.disabled = false;
    }
  });
}

function conectarOffice(tipos) {
  const dialogo = $("office"), campos = $("office-campos");
  let fase = "seleccion", documento = null, timer;
  $("office-tipo").replaceChildren(...tipos.map((tipo) => new Option(tipo, tipo)));

  function mostrarFase(nueva) {
    fase = nueva;
    $("formulario-office").hidden = fase !== "seleccion";
    $("office-espera").hidden = fase !== "espera";
    $("office-listo").hidden = fase !== "listo";
    mostrarError("error-office");
  }

  async function consultar(pedir) {
    if (estado.ocupado) return {};
    estado.ocupado = true;
    for (const boton of dialogo.querySelectorAll("button")) boton.disabled = true;
    try {
      return await pedir();
    } catch {
      return { error: "No se pudo completar la operación con el documento de Office." };
    } finally {
      estado.ocupado = false;
      for (const boton of dialogo.querySelectorAll("button")) boton.disabled = false;
    }
  }

  async function elegir() {
    const respuesta = await consultar(() => api().elegir_office());
    if (respuesta.error) return mostrarError("error-office", respuesta.error);
    if (!respuesta.archivo) return;
    documento = respuesta;
    mostrarFase("seleccion");
    $("office-archivo").textContent = $("office-archivo").title = documento.archivo;
    $("office-carpeta").textContent = $("office-carpeta").title = documento.carpeta;
    const persona = estado.persona ?? { nombre: "", tipo: "Cédula", identificacion: "" };
    $("office-nombre").value = persona.nombre;
    $("office-tipo").value = persona.tipo;
    $("office-numero").value = persona.identificacion;
    ajustarNumeroGaudi($("office-numero"), $("office-tipo").value);
    campos.hidden = false;
    $("office-nombre").focus();
  }

  function programar() {
    clearTimeout(timer);
    if (dialogo.open && fase === "espera") timer = setTimeout(() => comprobar(), 2000);
  }

  async function comprobar(pedir = () => api().comprobar_office(), manual = false) {
    if (fase !== "espera") return;
    clearTimeout(timer);
    if (manual) {
      $("office-estado").textContent = "Comprobando la firma…";
      mostrarError("error-office");
    }
    const respuesta = await consultar(pedir);
    if (respuesta.error) {
      $("office-estado").textContent = "Revisá la copia firmada en GAUDI.";
      return mostrarError("error-office", respuesta.error);
    }
    if (respuesta.archivo) {
      estado.persona = respuesta.identidad;
      mostrarFase("listo");
      $("office-resultado").textContent = respuesta.archivo;
      $("office-destino").textContent = respuesta.carpeta;
      $("office-nota-listo").textContent = respuesta.nota ?? "";
      $("office-nota-listo").hidden = !respuesta.nota;
      $("abrir-office-firmado").focus();
      return;
    }
    if (manual) $("office-estado").textContent = respuesta.pendiente ?? `Esperando la firma de ${documento.archivo} en GAUDI.`;
    programar();
  }

  $("abrir-office").addEventListener("click", () => {
    dialogo.showModal();
    if (!documento) elegir();
    else programar();
  });
  $("cerrar-office").addEventListener("click", () => dialogo.close());
  dialogo.addEventListener("cancel", (evento) => { if (estado.ocupado) evento.preventDefault(); });
  dialogo.addEventListener("close", () => clearTimeout(timer));
  $("elegir-office").addEventListener("click", elegir);
  $("otro-office").addEventListener("click", elegir);
  for (const [id, evento] of [["office-numero", "input"], ["office-tipo", "change"]]) {
    $(id).addEventListener(evento, (e) => {
      if (!e.isComposing) ajustarNumeroGaudi($("office-numero"), $("office-tipo").value);
    });
  }
  $("formulario-office").addEventListener("submit", async (evento) => {
    evento.preventDefault();
    if (!documento) return;
    const persona = { nombre: $("office-nombre").value, tipo: $("office-tipo").value,
      identificacion: $("office-numero").value };
    mostrarError("error-office");
    const respuesta = await consultar(() => api().enviar_office(persona));
    if (respuesta.error) return mostrarError("error-office", respuesta.error);
    if (!respuesta.archivo) return;
    mostrarFase("espera");
    $("office-estado").textContent = `Esperando la firma de ${documento.archivo} en GAUDI.`;
    $("office-nota").textContent = respuesta.abierta ? "" : `Elegí la copia ${respuesta.archivo} en el Agente GAUDI. Está en ${respuesta.carpeta}`;
    $("office-nota").hidden = respuesta.abierta;
    $("comprobar-office").focus();
    programar();
  });
  $("comprobar-office").addEventListener("click", () => comprobar(() => api().comprobar_office(), true));
  $("elegir-office-firmado").addEventListener("click", () => comprobar(() => api().elegir_office_firmado(), true));
  $("cancelar-office").addEventListener("click", async () => {
    clearTimeout(timer);
    const respuesta = await consultar(() => api().cancelar_office());
    if (respuesta.error) return mostrarError("error-office", respuesta.error);
    mostrarFase("seleccion");
    $("elegir-office").focus();
  });
  $("abrir-office-firmado").addEventListener("click", async () => {
    const respuesta = await consultar(() => api().abrir_office_firmado());
    if (respuesta.error) mostrarError("error-office", respuesta.error);
  });
}

function crearEstilo(id, nombre) {
  const boton = document.createElement("button");
  boton.type = "button";
  boton.className = "estilo";
  boton.id = `estilo-${id}`;
  boton.dataset.valor = id;
  const marco = document.createElement("span"), etiqueta = document.createElement("span"), imagen = new Image();
  imagen.alt = "";
  imagen.draggable = false;
  marco.append(imagen);
  etiqueta.textContent = nombre;
  boton.append(marco, etiqueta);
  pedirEstilo[id] = cola((o, escala) => api().aviso(o, escala), (src) => { imagen.src = src; });
  boton.addEventListener("click", () => elegir({ estilo: id }));
  return boton;
}

// Mi firma: la imagen la carga la persona; los datos los escribe eSign.

function conectarMiFirma(configurada) {
  const dialogo = $("mi-firma"), abrir = $("abrir-mi-firma"), tamano = $("firma-tamano");
  const marcos = [...dialogo.querySelectorAll(".marco-firma")];
  let ajustes = null, vista = null;
  const escalaVista = () => 1.5 * puntos();
  const entre = (valor) => Math.min(1, Math.max(0, valor));
  const marcar = (hay) => {
    abrir.textContent = hay ? "Editar mi firma" : "Cargar mi firma";
    $("quitar-mi-firma").hidden = !hay;
  };

  // La misma cuenta que `aviso_dibujo.ubicar_firma`: lo que se ve acá es lo que queda en el PDF.
  function recuadro(formato) {
    const [zx, zy, zancho, zalto] = vista.zonas[formato];
    const [ancho, alto] = vista.proporcion;
    const escala = Math.min(zancho / ancho, zalto / alto) * ajustes.tamano;
    const w = ancho * escala, h = alto * escala;
    return { x: zx + (zancho - w) * ajustes.horizontal, y: zy + (zalto - h) * ajustes.vertical, w, h, libreX: zancho - w, libreY: zalto - h };
  }
  function ubicar() {
    for (const marco of marcos) {
      const formato = marco.dataset.formato, [ancho, alto] = vista.formatos[formato], r = recuadro(formato);
      Object.assign(marco.querySelector(".firma-movil").style, {
        left: `${(r.x / ancho) * 100}%`, top: `${(r.y / alto) * 100}%`,
        width: `${(r.w / ancho) * 100}%`, height: `${(r.h / alto) * 100}%`,
      });
    }
  }
  function mostrarFondos(respuesta) {
    vista = { ...vista, fondos: respuesta.fondos, zonas: respuesta.zonas, formatos: respuesta.formatos };
    for (const marco of marcos) marco.querySelector(".fondo-firma").src = respuesta.fondos[marco.dataset.formato];
  }
  function mostrar(respuesta) {
    ajustes = respuesta.ajustes ? { ...respuesta.ajustes } : null;
    if (ajustes) {
      vista = { imagen: respuesta.imagen, proporcion: respuesta.proporcion };
      mostrarFondos(respuesta);
      for (const marco of marcos) marco.querySelector(".firma-movil img").src = respuesta.imagen;
      presionar($("distribucion-firma"), ajustes.distribucion);
      tamano.value = Math.round(ajustes.tamano * 100);
      ubicar();
    }
    $("ajustes-firma").hidden = !ajustes;
    $("guardar-mi-firma").disabled = !ajustes;
    $("cargar-imagen-firma").textContent = ajustes ? "Cambiar imagen" : "Elegir imagen";
  }
  function cambiar(cambios) {
    Object.assign(ajustes, cambios);
    tamano.value = Math.round(ajustes.tamano * 100);
    ubicar();
  }
  function actualizarEstilos(hay) {
    versionFirma += 1;
    marcar(hay);
    const boton = $("estilo-mifirma");
    if (hay && !boton) {
      ESTILOS.mifirma = "Mi firma";
      $("cambiar-fondo").before(crearEstilo("mifirma", "Mi firma"));
    } else if (!hay && boton) {
      delete ESTILOS.mifirma;
      delete pedirEstilo.mifirma;
      boton.remove();
    }
    if (hay) elegir({ estilo: "mifirma" });
    else if (estado.estilo === "mifirma") elegir({ estilo: "roseta" });
    else dibujar();
  }

  // Arrastrar con el ratón, el dedo o el lápiz. La firma no sale de su espacio.
  for (const marco of marcos) {
    const firma = marco.querySelector(".firma-movil"), formato = marco.dataset.formato;
    let inicio = null;
    firma.addEventListener("pointerdown", (evento) => {
      if (!ajustes || evento.button !== 0) return;
      evento.preventDefault();
      firma.setPointerCapture(evento.pointerId);
      firma.classList.add("moviendo");
      inicio = { x: evento.clientX, y: evento.clientY, horizontal: ajustes.horizontal, vertical: ajustes.vertical };
    });
    firma.addEventListener("pointermove", (evento) => {
      if (!inicio) return;
      const r = recuadro(formato), puntosPorPixel = vista.formatos[formato][0] / marco.clientWidth;
      cambiar({
        horizontal: r.libreX > 0.5 ? entre(inicio.horizontal + ((evento.clientX - inicio.x) * puntosPorPixel) / r.libreX) : ajustes.horizontal,
        vertical: r.libreY > 0.5 ? entre(inicio.vertical + ((evento.clientY - inicio.y) * puntosPorPixel) / r.libreY) : ajustes.vertical,
      });
    });
    const soltar = () => { inicio = null; firma.classList.remove("moviendo"); };
    firma.addEventListener("pointerup", soltar);
    firma.addEventListener("pointercancel", soltar);
    firma.addEventListener("wheel", (evento) => {
      if (!ajustes) return;
      evento.preventDefault();
      cambiar({ tamano: Math.min(1, Math.max(0.5, ajustes.tamano - evento.deltaY * 0.001)) });
    }, { passive: false });
    firma.addEventListener("keydown", (evento) => {
      const paso = evento.shiftKey ? 0.2 : 0.05;
      const flechas = { ArrowLeft: ["horizontal", -paso], ArrowRight: ["horizontal", paso], ArrowUp: ["vertical", -paso], ArrowDown: ["vertical", paso] };
      const [clave, cambio] = flechas[evento.key] ?? [];
      if (!clave || !ajustes) return;
      evento.preventDefault();
      cambiar({ [clave]: entre(ajustes[clave] + cambio) });
    });
  }
  tamano.addEventListener("input", () => cambiar({ tamano: Number(tamano.value) / 100 }));

  marcar(configurada);
  abrir.addEventListener("click", async () => {
    mostrarError("error-mi-firma");
    mostrar(await api().editar_mi_firma(opciones(), escalaVista()));
    dialogo.showModal();
  });
  $("cargar-imagen-firma").addEventListener("click", async (evento) => {
    mostrarError("error-mi-firma");
    const respuesta = await conEspera(evento.currentTarget, "Preparando la imagen…",
      () => api().cargar_imagen_firma(ajustes, opciones(), escalaVista()));
    if (respuesta.error) return mostrarError("error-mi-firma", respuesta.error);
    if (respuesta.ajustes) mostrar(respuesta);
  });
  for (const boton of $("distribucion-firma").children) {
    boton.addEventListener("click", async () => {
      if (!ajustes || ajustes.distribucion === boton.dataset.valor) return;
      presionar($("distribucion-firma"), boton.dataset.valor);
      const respuesta = await api().fondos_mi_firma(boton.dataset.valor, opciones(), escalaVista());
      if (respuesta.error) return mostrarError("error-mi-firma", respuesta.error);
      ajustes.distribucion = boton.dataset.valor;
      mostrarFondos(respuesta);
      ubicar();
    });
  }
  $("guardar-mi-firma").addEventListener("click", async (evento) => {
    const respuesta = await conEspera(evento.currentTarget, "Guardando…", () => api().guardar_mi_firma(ajustes));
    if (respuesta.error) return mostrarError("error-mi-firma", respuesta.error);
    dialogo.close();
    actualizarEstilos(true);
  });
  $("quitar-mi-firma").addEventListener("click", async () => {
    const respuesta = await api().quitar_mi_firma();
    if (respuesta.error) return mostrarError("error-mi-firma", respuesta.error);
    dialogo.close();
    actualizarEstilos(false);
  });
  $("cerrar-mi-firma").addEventListener("click", () => dialogo.close());
}

function conectar() {
  $("estilos").prepend(...Object.entries(ESTILOS).map(([id, nombre]) => crearEstilo(id, nombre)));
  $("cambiar-fondo").addEventListener("click", () => elegir({ fondo: estado.fondo === "oscuro" ? "claro" : "oscuro" }));
  $("cambiar-tema").addEventListener("click", () => elegir({ tema: estado.tema === "claro" ? "oscuro" : "claro" }));
  for (const boton of $("formatos").children) boton.addEventListener("click", () => { cambiarFormato(boton.dataset.valor); dibujar(); });
  for (const boton of $("modos").children) boton.addEventListener("click", () => {
    if (estado.ocupado) return;
    const modo = boton.dataset.valor;
    mostrarError("error-editor");
    if (modo !== estado.modo) {
      for (const doc of documentos.values()) delete doc.resultado;
    }
    elegir({ modo });
    if (modo === "gaudi") pedirAccesoGaudi();
  });
  $("razon").addEventListener("change", () => { estado.razon = $("razon").value; dibujar(); });
  $("mostrar-razon").checked = estado.mostrarRazon;
  $("mostrar-razon").addEventListener("change", () => { estado.mostrarRazon = $("mostrar-razon").checked; dibujar(); });

  $("abrir").addEventListener("click", abrir);
  $("abrir-otro").addEventListener("click", abrir);
  $("regresar").addEventListener("click", regresar);
  $("nuevo").addEventListener("click", nuevo);
  $("salir").addEventListener("click", () => api().salir());
  $("documentos-lote").addEventListener("change", (evento) => activarPdf(evento.target.value));
  $("guardar-aviso").addEventListener("click", guardarAviso);
  $("quitar-pdf").addEventListener("click", quitarPdf);
  $("buscar-tarjeta").addEventListener("click", buscarTarjeta);
  $("entendido-red-local").addEventListener("click", () => $("red-local").close());
  $("revisar-tarjeta").addEventListener("click", revisarTarjeta);
  $("ir-soporte").addEventListener("click", () => api().abrir_portal("tarjeta"));
  $("pagina-anterior").addEventListener("click", () => irPagina(estado.pagina - 1));
  $("pagina-siguiente").addEventListener("click", () => irPagina(estado.pagina + 1));
  $("alejar").addEventListener("click", () => cambiarZoom(-1));
  $("acercar").addEventListener("click", () => cambiarZoom(1));
  $("zoom").addEventListener("click", () => { ajustarZoom(); dibujar(); });

  $("continuar").addEventListener("click", continuar);
  $("exportar").addEventListener("click", async () => {
    mostrarError("error-editor");
    const respuesta = await api().exportar_muestra(opciones());
    if (respuesta.error) return mostrarError("error-editor", respuesta.error);
    if (respuesta.archivo) {
      $("nota-editor").textContent = `Muestra guardada en ${respuesta.archivo}`;
      $("nota-editor").hidden = false;
    }
  });
  for (const boton of document.querySelectorAll(".volver")) boton.addEventListener("click", () => { if (!estado.ocupado) ir("editor"); });
  $("cambiar-destino").addEventListener("click", async () => {
    const respuesta = await api().cambiar_destino();
    if (respuesta.error) mostrarError("error-tarjeta", respuesta.error);
    else if (respuesta.archivo) { mostrarError("error-tarjeta"); mostrarDestino(respuesta); }
  });
  $("pin").addEventListener("input", () => { $("pin").classList.remove("mal"); mostrarError("error-tarjeta"); });
  $("formulario-tarjeta").addEventListener("submit", firmar);
  $("formulario-gaudi").addEventListener("submit", prepararGaudi);
  $("gaudi-acrobat").addEventListener("change", (evento) => {
    if (esLote()) return;
    estado.documento.compatibilidadAcrobat = evento.currentTarget.checked;
    guardarBorradorActivo();
  });
  $("gaudi-numero").addEventListener("beforeinput", borrarJuntoAlGuion);
  $("formulario-gaudi").addEventListener("input", (evento) => {
    if (evento.isComposing) return;
    if (evento.target !== $("gaudi-nombre")) ajustarNumeroGaudi();
    estado.gaudi = leerGaudi();
    mostrarError("error-gaudi");
    dibujarAvisos();
  });
  $("comprobar-gaudi").addEventListener("click", (e) => recibirGaudi(() => api().comprobar_gaudi(), e.currentTarget));
  $("elegir-gaudi").addEventListener("click", (e) => recibirGaudi(() => api().elegir_gaudi(), e.currentTarget));
  $("reenviar-gaudi").addEventListener("click", (e) => {
    if (estado.ocupado) return;
    clearTimeout(revisionGaudi);
    pedirAccesoGaudi(() => recibirGaudi(() => api().reenviar_gaudi(), e.target));
  });
  $("gaudi-siguiente").addEventListener("click", () => { if (!estado.ocupado) siguienteGaudi(); });
  $("pausar-lote-gaudi").addEventListener("click", () => { if (!estado.ocupado) mostrarResultadoLote(); });
  $("cancelar-gaudi").addEventListener("click", cancelarGaudi);
  $("abrir-copia").addEventListener("click", () => api().abrir_copia());
  $("mostrar-carpeta").addEventListener("click", () => api().mostrar_en_carpeta());
  $("abrir-validador").addEventListener("click", () => api().abrir_validador());
  $("mostrar-copia-gaudi").addEventListener("click", async () => {
    const respuesta = await api().mostrar_copia_gaudi();
    if (respuesta.error) mostrarError("error-pasos", respuesta.error);
  });
  const acceso = $("acceso-gaudi");
  $("abrir-agente-gaudi").addEventListener("click", async (e) => {
    try {
      const respuesta = await conEspera(e.currentTarget, "Abriendo GAUDI…", () => api().abrir_gaudi());
      if (respuesta.abierta) return mostrarError("error-acceso-gaudi");
    } catch {
      // El atajo y el acceso desde el área de notificaciones siguen disponibles.
    }
    mostrarError("error-acceso-gaudi", document.documentElement.dataset.sistema === "macos"
      ? "Abrí el Agente GAUDI desde la barra de menús."
      : "Abrí el Agente GAUDI desde el área de notificaciones de Windows.");
  });
  $("confirmar-acceso-gaudi").addEventListener("click", () => {
    const continuar = alConectarGaudi;
    accesoGaudi = true;
    acceso.close();
    continuar?.();
  });
  $("cerrar-acceso-gaudi").addEventListener("click", () => acceso.close());
  acceso.addEventListener("close", () => {
    alConectarGaudi = null;
    if (!estado.ocupado && estado.pantalla === "espera") programarRevisionGaudi();
  });

  conectarArrastre();
  conectarDesplazamiento();
  let espera;
  new ResizeObserver(() => {
    clearTimeout(espera);
    espera = setTimeout(() => {
      if (!estado.documento || estado.pantalla === "inicio") return;
      if (estado.ajustado) ajustarZoom();
      dibujar();
    }, 60);
  }).observe($("mesa"));
  $("mesa").addEventListener("wheel", ruedaEnMesa, { passive: false });

  document.addEventListener("keydown", (evento) => {
    if ($("acerca").open || $("office").open || $("acceso-gaudi").open || $("mi-firma").open || $("red-local").open) return;
    // Ctrl + O en Windows y ⌘ + O en macOS.
    if ((evento.ctrlKey || evento.metaKey) && evento.key.toLowerCase() === "o") { evento.preventDefault(); abrir(); }
    if (evento.key === "Escape" && !estado.ocupado && ["tarjeta", "gaudi"].includes(estado.pantalla)) ir("editor");
  });
  // Python recibe la ruta del archivo que se suelta. Acá solo se muestra la zona.
  let profundidad = 0;
  const zona = (cambio) => { profundidad = Math.max(0, profundidad + cambio); document.body.classList.toggle("arrastrando", profundidad > 0); };
  document.addEventListener("dragenter", (e) => { e.preventDefault(); zona(1); });
  document.addEventListener("dragleave", () => zona(-1));
  document.addEventListener("dragover", (e) => e.preventDefault());
  document.addEventListener("drop", (e) => { e.preventDefault(); profundidad = 0; zona(0); });
}

// Con la página más grande que la mesa, se la puede mover arrastrando con la mano.
function conectarDesplazamiento() {
  const mesa = $("mesa");
  let toma = null;
  const desplazable = () => mesa.scrollWidth > mesa.clientWidth + 1 || mesa.scrollHeight > mesa.clientHeight + 1;
  const marcar = () => mesa.classList.toggle("desplazable", desplazable());
  new ResizeObserver(marcar).observe(mesa);
  new ResizeObserver(marcar).observe($("pagina"));
  mesa.addEventListener("pointerdown", (evento) => {
    // El tacto ya desplaza solo; los botones del aviso tienen su propio arrastre.
    if (evento.button !== 0 || evento.pointerType === "touch" || evento.target.closest("button") || !desplazable()) return;
    evento.preventDefault();
    mesa.setPointerCapture(evento.pointerId);
    toma = { id: evento.pointerId, x: evento.clientX, y: evento.clientY, izquierda: mesa.scrollLeft, arriba: mesa.scrollTop };
    mesa.classList.add("moviendo");
  });
  mesa.addEventListener("pointermove", (evento) => {
    if (evento.pointerId !== toma?.id) return;
    mesa.scrollLeft = toma.izquierda - (evento.clientX - toma.x);
    mesa.scrollTop = toma.arriba - (evento.clientY - toma.y);
  });
  const soltar = (evento) => {
    if (evento.pointerId !== toma?.id) return;
    toma = null;
    mesa.classList.remove("moviendo");
  };
  for (const tipo of ["pointerup", "pointercancel", "lostpointercapture"]) mesa.addEventListener(tipo, soltar);
}

function conectarArrastre() {
  let agarre = null;
  const tomar = (tipo) => (evento) => {
    if (evento.button !== 0) return;
    const lugar = ubicacion(), [a, b] = FORMATOS[estado.formato];
    evento.currentTarget.setPointerCapture(evento.pointerId);
    agarre = { tipo, px: evento.clientX, py: evento.clientY, ...lugar, ancho: a * lugar.escala, alto: b * lugar.escala };
  };
  const mover = (evento) => {
    if (!agarre) return;
    const dx = (evento.clientX - agarre.px) / estado.zoom, dy = (evento.clientY - agarre.py) / estado.zoom;
    if (agarre.tipo === "mover") {
      ubicar(agarre.x + dx, agarre.y + dy, agarre.escala);
      colocarAviso();
    } else {
      estirar(agarre.x, agarre.y, agarre.ancho + dx, agarre.alto + dy);
      dibujar();
    }
  };
  const soltar = () => { agarre = null; };
  const FLECHAS = { ArrowLeft: [-4, 0], ArrowRight: [4, 0], ArrowUp: [0, -4], ArrowDown: [0, 4] };
  for (const [id, tipo] of [["aviso-mover", "mover"], ["aviso-esquina", "estirar"]]) {
    const boton = $(id);
    boton.addEventListener("pointerdown", tomar(tipo));
    boton.addEventListener("pointermove", mover);
    boton.addEventListener("pointerup", soltar);
    boton.addEventListener("pointercancel", soltar);
    boton.addEventListener("keydown", (evento) => {
      const paso = FLECHAS[evento.key];
      if (!paso) return;
      evento.preventDefault();
      const { x, y, escala } = ubicacion();
      if (tipo === "estirar" || evento.shiftKey) ubicar(x, y, escala + (paso[0] + paso[1]) * 0.01);
      else ubicar(x + paso[0], y + paso[1], escala);
      dibujar();
    });
  }
}

window.firmaPDF = {
  recibir(evento, detalle) {
    if (evento === "avance" && estado.pantalla === "firmando") {
      mostrarPasos("Firmando tu PDF", PASOS_TARJETA, { sello: 1, validacion: 2 }[detalle]);
    } else if (evento === "avance-lote" && firmaEnCurso) {
      const orden = firmaEnCurso.findIndex((doc) => doc.id === detalle.id) + 1;
      mostrarDocumentoEnFirma(detalle.id, orden, firmaEnCurso.length);
      mostrarPasos("Firmando el lote", PASOS_TARJETA, { firma: 0, sello: 1, validacion: 2 }[detalle.paso]);
    } else if (evento === "comprobando-gaudi" && estado.pantalla === "espera" && estado.ocupado) {
      mostrarPasos("Comprobando la firma", pasosGaudi(), 2);
    } else if (evento === "abierto" && !estado.ocupado && !loteGaudi) {
      recibirDocumento(detalle);
    }
  },
};

async function iniciar() {
  const inicial = await api().iniciar();
  if (inicial.avisoPersonal) ESTILOS.personalizado = inicial.avisoPersonal;
  if (inicial.miFirma) ESTILOS.mifirma = "Mi firma";
  Object.assign(estado, { tema: matchMedia("(prefers-color-scheme: dark)").matches ? "oscuro" : "claro" }, inicial.preferencias);
  estado.persona = inicial.identidad ?? null;
  identidadGaudi = inicial.identidad ?? null;
  $("gaudi-tipo").replaceChildren(...inicial.tipos.map((tipo) => new Option(tipo, tipo)));
  conectar();
  conectarAcerca(inicial);
  conectarMiFirma(inicial.miFirma);
  revisarRequisitos(inicial.requisitos);
  document.documentElement.dataset.sistema = inicial.sistema;
  conectarOffice(inicial.tipos);
  // La firma de Office solo está disponible en Windows por ahora.
  $("abrir-office").hidden = !inicial.office;
  if (inicial.documento) recibirDocumento(inicial);
  else ir("inicio");
  if (inicial.aviso) mostrarError("error-inicio", inicial.aviso);
  explicarRedLocal = Boolean(inicial.explicarRedLocal);
  // En macOS la tarjeta se busca al elegirla: cargar el controlador al abrir dispara el pedido de red local.
  if (inicial.sistema === "macos") {
    $("estado-tarjeta").textContent = "La tarjeta se busca cuando elegís firmar con ella.";
    $("buscar-tarjeta").textContent = "Buscar ahora";
    $("buscar-tarjeta").hidden = false;
  } else {
    buscarTarjeta();
  }
}

if (window.pywebview?.api?.iniciar) iniciar();
else window.addEventListener("pywebviewready", iniciar, { once: true });
