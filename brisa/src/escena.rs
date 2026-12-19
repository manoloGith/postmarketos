//! La interfaz: pantalla de inicio, dock, barra de estado y apps que se abren
//! desde su icono y se cierran deslizando desde abajo.
//!
//! Memoria: todo se pinta una vez en CPU, se sube a la GPU como textura y el
//! búfer de CPU se suelta. Por fotograma solo se componen texturas.

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::gles::{GlesError, GlesFrame, GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Color32F, Frame, ImportMem, Texture};
use smithay::utils::{Buffer as CoordBuffer, Physical, Rectangle, Transform};
use tiny_skia::Pixmap;

use crate::dibujo::{self, color, Alineacion, Fuentes, Peso};
use crate::muelle::{rebote, Muelle};
use crate::paneles::{Boton, CualPanel, Deslizador, Paneles};
use crate::sistema;

/// Diseño pensado para 1080×1920; se escala a la pantalla real.
const ANCHO_DISEÑO: f32 = 1080.0;

pub(crate) struct App {
    pub(crate) clave: &'static str,
    pub(crate) nombre: &'static str,
    fondo: (&'static str, &'static str),
    glifo: &'static str,
}

pub(crate) const APPS: [App; 16] = [
    App { clave: "notas", nombre: "Notas", fondo: ("#ffe27a", "#f5b400"), glifo: r##"<rect x="5" y="4" width="14" height="16" rx="2" fill="#fff"/><path d="M8 9h8M8 12.5h8M8 16h5" stroke="#d59a00" stroke-width="1.6" stroke-linecap="round"/>"## },
    App { clave: "fotos", nombre: "Fotos", fondo: ("#ffffff", "#e9e9ef"), glifo: r##"<g opacity=".9"><circle cx="12" cy="7.5" r="3.4" fill="#ff9f0a"/><circle cx="16.5" cy="12" r="3.4" fill="#30d158"/><circle cx="12" cy="16.5" r="3.4" fill="#0a84ff"/><circle cx="7.5" cy="12" r="3.4" fill="#ff375f"/></g>"## },
    App { clave: "musica", nombre: "Música", fondo: ("#ff6b8a", "#e5254f"), glifo: r##"<path d="M10 17V6l9-2v11" fill="none" stroke="#fff" stroke-width="2"/><circle cx="8" cy="17" r="2.6" fill="#fff"/><circle cx="17" cy="15" r="2.6" fill="#fff"/>"## },
    App { clave: "reloj", nombre: "Reloj", fondo: ("#3a3a44", "#111111"), glifo: r##"<circle cx="12" cy="12" r="8.5" fill="#fff"/><path d="M12 6.5V12l3.5 2" stroke="#111" stroke-width="1.8" fill="none" stroke-linecap="round"/>"## },
    App { clave: "tiempo", nombre: "Tiempo", fondo: ("#4fb3ff", "#1a6fe0"), glifo: r##"<circle cx="10" cy="9" r="4" fill="#ffd25a"/><path d="M8 19h9a3.5 3.5 0 0 0 0-7 4.5 4.5 0 0 0-8.6 1.5A2.8 2.8 0 0 0 8 19z" fill="#fff"/>"## },
    App { clave: "mapas", nombre: "Mapas", fondo: ("#8be38f", "#3cb371"), glifo: r##"<path d="M3 6l6-2 6 2 6-2v14l-6 2-6-2-6 2z" fill="#e9fbe9"/><path d="M12 6a3.5 3.5 0 0 1 3.5 3.5c0 2.6-3.5 6-3.5 6s-3.5-3.4-3.5-6A3.5 3.5 0 0 1 12 6z" fill="#ff3b30"/><circle cx="12" cy="9.5" r="1.3" fill="#fff"/>"## },
    App { clave: "calendario", nombre: "Calendario", fondo: ("#ffffff", "#f0f0f4"), glifo: "" },
    App { clave: "ajustes", nombre: "Ajustes", fondo: ("#a5a5b0", "#6c6c78"), glifo: r##"<circle cx="12" cy="12" r="7" fill="none" stroke="#fff" stroke-width="3.6" stroke-dasharray="2.6 2.1"/><circle cx="12" cy="12" r="5.2" fill="#fff"/><circle cx="12" cy="12" r="2.2" fill="#7c7c88"/>"## },
    App { clave: "terminal", nombre: "Terminal", fondo: ("#2b2b33", "#0c0c10"), glifo: r##"<path d="M6 8l4 4-4 4" stroke="#5ef08a" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M12 16h6" stroke="#fff" stroke-width="2" stroke-linecap="round"/>"## },
    App { clave: "archivos", nombre: "Archivos", fondo: ("#5ac8fa", "#1e88e5"), glifo: r##"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" fill="#fff"/>"## },
    App { clave: "correo", nombre: "Correo", fondo: ("#6ac4ff", "#1677ff"), glifo: r##"<rect x="3" y="6" width="18" height="12" rx="2.5" fill="#fff"/><path d="M4 7.5l8 6 8-6" stroke="#1677ff" stroke-width="1.6" fill="none"/>"## },
    App { clave: "calculadora", nombre: "Calculadora", fondo: ("#4a4a52", "#1c1c22"), glifo: r##"<g fill="#fff"><circle cx="7" cy="7" r="1.8"/><circle cx="12" cy="7" r="1.8"/><circle cx="7" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="7" cy="17" r="1.8"/><circle cx="12" cy="17" r="1.8"/></g><g fill="#ff9f0a"><circle cx="17" cy="7" r="1.8"/><circle cx="17" cy="12" r="1.8"/><circle cx="17" cy="17" r="1.8"/></g>"## },
    App { clave: "telefono", nombre: "Teléfono", fondo: ("#5ef08a", "#18b04a"), glifo: r##"<path d="M6.6 3.5l2.6.3 1.3 4-1.9 1.6a11 11 0 0 0 6 6l1.6-1.9 4 1.3.3 2.6c0 1.4-1.3 2.6-2.8 2.4C10.3 19.1 4.9 13.7 4.2 6.3 4 4.8 5.2 3.5 6.6 3.5z" fill="#fff"/>"## },
    App { clave: "mensajes", nombre: "Mensajes", fondo: ("#5ef08a", "#18b04a"), glifo: r##"<path d="M12 4C7 4 3 7.4 3 11.5c0 2.3 1.3 4.4 3.3 5.8L5.7 20.5l3.6-1.9c.8.2 1.7.3 2.7.3 5 0 9-3.4 9-7.5S17 4 12 4z" fill="#fff"/>"## },
    App { clave: "navegador", nombre: "Navegador", fondo: ("#ffffff", "#e9eef7"), glifo: r##"<circle cx="12" cy="12" r="8.5" fill="none" stroke="#1677ff" stroke-width="1.6"/><path d="M15.5 8.5l-2 5-5 2 2-5z" fill="#ff3b30"/><circle cx="12" cy="12" r="1" fill="#fff"/>"## },
    App { clave: "camara", nombre: "Cámara", fondo: ("#d7d7de", "#9c9ca8"), glifo: r##"<rect x="3" y="7" width="18" height="12" rx="3" fill="#2b2b33"/><path d="M8.5 7l1.5-2.5h4L15.5 7z" fill="#2b2b33"/><circle cx="12" cy="13" r="3.6" fill="#9c9ca8"/><circle cx="12" cy="13" r="2" fill="#2b2b33"/>"## },
];
const EN_CUADRICULA: usize = 12;
/// Los textos del diseño se ven pequeños a 401 ppi: se agrandan un 35 %.
const TEXTO_BASE: f32 = 1.35;

/// Ajuste extra sin recompilar: BRISA_TEXTO=1.0 (entre 0.7 y 2.0; por defecto 1.2).
fn factor_texto() -> f32 {
    std::env::var("BRISA_TEXTO").ok().and_then(|v| v.replace(',', ".").parse::<f32>().ok()).unwrap_or(1.2).clamp(0.7, 2.0)
}

#[derive(Clone, Copy)]
pub(crate) struct Caja {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}

impl Caja {
    pub(crate) fn contiene(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
    fn lerp(a: Caja, b: Caja, p: f32) -> Caja {
        Caja {
            x: a.x + (b.x - a.x) * p,
            y: a.y + (b.y - a.y) * p,
            w: a.w + (b.w - a.w) * p,
            h: a.h + (b.h - a.h) * p,
        }
    }
    /// Escala respecto a un punto.
    pub(crate) fn escalar(self, s: f32, cx: f32, cy: f32) -> Caja {
        Caja { x: cx + (self.x - cx) * s, y: cy + (self.y - cy) * s, w: self.w * s, h: self.h * s }
    }
}

pub(crate) enum ModoToque {
    Nada,
    Icono(usize),
    CerrarApp,
    Menu,
    // Paneles (paneles.rs)
    AbrirPanel(CualPanel),
    CerrarPanel,
    FondoPanel,
    BotonPanel(Boton),
    /// (cuál, valor al empezar, y al empezar)
    Deslizador(Deslizador, f32, f32),
    Tarjeta(u64),
    BorrarAvisos,
    Banner,
}

impl ModoToque {
    fn es_de_panel(&self) -> bool {
        !matches!(self, ModoToque::Nada | ModoToque::Icono(_) | ModoToque::CerrarApp | ModoToque::Menu)
    }
}

/// Acción que pide la ventana de apagado.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AccionSistema {
    Apagar,
    Reiniciar,
}

/// Ventana de apagado (pulsación larga del botón de encendido).
pub(crate) struct MenuApagado {
    /// Momento en que se confirmó una acción (para la animación de salida).
    confirmado: Option<(AccionSistema, f32)>,
    entregada: bool,
}

/// Pantalla de arranque: logo Gema y barra de progreso.
pub(crate) struct Arranque {
    barra: Muelle,
    pedido_fin: bool,
    terminado_en: Option<f32>,
}

pub static LOGO_SVG: &str = include_str!("../recursos/logo-gema.svg");

// Medidas de la ventana en el diseño de 1080 px.
const MENU_W: f32 = 840.0;
const MENU_H: f32 = 600.0;

pub(crate) struct Toque {
    pub(crate) id: u32,
    pub(crate) x0: f32,
    pub(crate) y0: f32,
    pub(crate) t0: f32,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) modo: ModoToque,
    pub(crate) muestras: Vec<(f32, f32)>, // (t, y) recientes para calcular la velocidad
}

pub(crate) struct Texturas {
    fondo: GlesTexture,
    iconos: Vec<GlesTexture>,
    etiquetas: Vec<GlesTexture>,
    dock: GlesTexture,
    pastilla_clara: GlesTexture,
    pastilla_oscura: GlesTexture,
    barra_clara: Option<GlesTexture>,
    barra_oscura: Option<GlesTexture>,
    widget: Option<GlesTexture>,
    app: Option<GlesTexture>,
    menu: Option<GlesTexture>,
    menu_aviso: Option<GlesTexture>,
    logo: GlesTexture,
    barra: GlesTexture,
    barra_fondo: GlesTexture,
}

pub struct Escena {
    pub(crate) ancho: f32,
    pub(crate) alto: f32,
    pub(crate) e: f32,
    /// Escala de los textos (la pantalla del OnePlus One es muy densa).
    pub(crate) tx: f32,
    pub(crate) fuentes: Fuentes,
    pub(crate) tex: Texturas,
    pub(crate) t: f32,
    pub(crate) minuto: String,
    pub(crate) toque: Option<Toque>,
    pub(crate) app_abierta: Option<usize>,
    pub(crate) abrir: Muelle,
    pub(crate) arrastre: Muelle,
    pub(crate) pulsar: Muelle,
    pub(crate) menu: Option<MenuApagado>,
    pub(crate) menu_m: Muelle,
    pub(crate) arranque: Option<Arranque>,
    pub(crate) paneles: Paneles,
    /// Momento en que empieza la entrada de los iconos.
    pub(crate) t_intro: f32,
    pub(crate) sucio: bool,
}

pub(crate) fn subir(r: &mut GlesRenderer, l: Pixmap) -> Result<GlesTexture, GlesError> {
    let (w, h) = (l.width() as i32, l.height() as i32);
    // tiny-skia guarda RGBA premultiplicado: en memoria es ABGR8888 (little endian).
    let t = r.import_memory(l.data(), Fourcc::Abgr8888, (w, h).into(), false)?;
    drop(l); // el búfer de CPU se libera aquí
    Ok(t)
}

impl Escena {
    pub fn new(r: &mut GlesRenderer, ancho: i32, alto: i32) -> Result<Self, GlesError> {
        let (ancho, alto) = (ancho as f32, alto as f32);
        let e = ancho / ANCHO_DISEÑO;
        let tx = e * TEXTO_BASE * factor_texto();
        let fuentes = Fuentes::new();

        // Fondo a 1/4 de resolución (lo escala la GPU).
        let fondo = subir(r, dibujo::fondo((ancho / 4.0) as u32, (alto / 4.0) as u32))?;

        let lado = (180.0 * e).round() as u32;
        let mut iconos = Vec::new();
        let mut etiquetas = Vec::new();
        for (i, app) in APPS.iter().enumerate() {
            iconos.push(subir(r, Self::pintar_icono(&fuentes, app, lado))?);
            if i < EN_CUADRICULA {
                let (w, h) = ((270.0 * tx) as u32, (50.0 * tx) as u32);
                let mut l = Pixmap::new(w, h).unwrap();
                let c = w as f32 / 2.0;
                let tam = 28.0 * tx;
                fuentes.escribir(&mut l, app.nombre, c, 37.0 * tx + 2.0 * e, tam, Peso::Media, [0, 0, 0, 90], Alineacion::Centro);
                fuentes.escribir(&mut l, app.nombre, c, 37.0 * tx, tam, Peso::Media, [255, 255, 255, 255], Alineacion::Centro);
                etiquetas.push(subir(r, l)?);
            }
        }

        let mut dock = Pixmap::new((1008.0 * e) as u32, (225.0 * e) as u32).unwrap();
        let (dw, dh) = (dock.width() as f32, dock.height() as f32);
        dibujo::rellenar_redondeado(&mut dock, 0.0, 0.0, dw, dh, 66.0 * e, color(255, 255, 255, 44));
        dibujo::borde_redondeado(&mut dock, 1.0, 1.0, dw - 2.0, dh - 2.0, 65.0 * e, 1.5, color(255, 255, 255, 52));
        let dock = subir(r, dock)?;

        let pastilla = |c| {
            let mut l = Pixmap::new((240.0 * e) as u32, (12.0 * e).max(4.0) as u32).unwrap();
            let (w, h) = (l.width() as f32, l.height() as f32);
            dibujo::rellenar_redondeado(&mut l, 0.0, 0.0, w, h, h / 2.0, c);
            l
        };
        let pastilla_clara = subir(r, pastilla(color(255, 255, 255, 255)))?;
        let lado_logo = (330.0 * e) as u32;
        let logo = subir(r, dibujo::svg(LOGO_SVG, lado_logo, lado_logo))?;
        let barra_img = |c| {
            let mut l = Pixmap::new((300.0 * e) as u32, (10.0 * e).max(4.0) as u32).unwrap();
            let (w, h) = (l.width() as f32, l.height() as f32);
            dibujo::rellenar_redondeado(&mut l, 0.0, 0.0, w, h, h / 2.0, c);
            l
        };
        let barra = subir(r, barra_img(color(255, 255, 255, 240)))?;
        let barra_fondo = subir(r, barra_img(color(255, 255, 255, 56)))?;
        let pastilla_oscura = subir(r, pastilla(color(20, 20, 24, 255)))?;

        let mut esc = Escena {
            ancho,
            alto,
            e,
            tx,
            fuentes,
            tex: Texturas {
                fondo,
                iconos,
                etiquetas,
                dock,
                pastilla_clara,
                pastilla_oscura,
                barra_clara: None,
                barra_oscura: None,
                widget: None,
                app: None,
                menu: None,
                menu_aviso: None,
                logo,
                barra,
                barra_fondo,
            },
            t: 0.0,
            minuto: String::new(),
            toque: None,
            app_abierta: None,
            abrir: Muelle::new(0.0, 170.0, 0.12),
            arrastre: Muelle::new(0.0, 260.0, 0.0),
            pulsar: Muelle::new(0.0, 600.0, 0.0),
            menu: None,
            menu_m: Muelle::new(0.0, 260.0, 0.18),
            arranque: None,
            paneles: Paneles::new(),
            t_intro: 0.0,
            sucio: true,
        };
        esc.preparar(r)?;
        Ok(esc)
    }

    pub(crate) fn pintar_icono(fuentes: &Fuentes, app: &App, lado: u32) -> Pixmap {
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120"><defs><linearGradient id="g" x1="0.3" y1="0" x2="0.7" y2="1"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient></defs><rect width="120" height="120" rx="30" fill="url(#g)"/><g transform="translate(28 28) scale(2.6667)">{}</g></svg>"##,
            app.fondo.0, app.fondo.1, app.glifo
        );
        let mut l = dibujo::svg(&svg, lado, lado);
        if app.clave == "calendario" {
            let s = lado as f32;
            let hoy = chrono::Local::now();
            let dia = sistema::fecha_larga(&hoy);
            let abrev: String = dia.chars().take(3).collect::<String>().to_uppercase();
            fuentes.escribir(&mut l, &abrev, s / 2.0, s * 0.33, s * 0.16, Peso::Seminegrita, [255, 59, 48, 255], Alineacion::Centro);
            fuentes.escribir(&mut l, &chrono::Datelike::day(&hoy).to_string(), s / 2.0, s * 0.78, s * 0.42, Peso::Ligera, [17, 17, 17, 255], Alineacion::Centro);
        }
        l
    }

    // ---------- geometría ----------

    fn caja_icono(&self, i: usize) -> Caja {
        let e = self.e;
        let lado = 180.0 * e;
        if i < EN_CUADRICULA {
            let (c, f) = ((i % 4) as f32, (i / 4) as f32);
            Caja { x: (72.0 + c * 252.0) * e, y: (510.0 + f * 285.0) * e, w: lado, h: lado }
        } else {
            let c = (i - EN_CUADRICULA) as f32;
            Caja { x: (72.0 + c * 252.0) * e, y: self.alto - (1920.0 - 1651.0) * e, w: lado, h: lado }
        }
    }

    fn caja_app(&self) -> Caja {
        let i = self.app_abierta.unwrap_or(0);
        let icono = self.caja_icono(i);
        let llena = Caja { x: 0.0, y: 0.0, w: self.ancho, h: self.alto };
        let a = self.arrastre.valor.clamp(0.0, 1.2);
        let arrastrada = llena.escalar(1.0 - 0.42 * a, self.ancho / 2.0, self.alto * 0.62);
        let arrastrada = Caja { y: arrastrada.y - 0.10 * self.alto * a, ..arrastrada };
        Caja::lerp(icono, arrastrada, self.abrir.valor.max(0.0))
    }

    // ---------- entrada táctil ----------

    pub fn toque_inicio(&mut self, id: u32, x: f32, y: f32) {
        if self.toque.is_some() {
            return; // de momento, un solo dedo
        }
        let de_panel = if self.menu.is_none() { self.toque_paneles(x, y) } else { None };
        let modo = if self.menu.is_some() {
            ModoToque::Menu
        } else if let Some(m) = de_panel {
            m
        } else if self.app_abierta.is_some() {
            if y > self.alto - 130.0 * self.e && self.abrir.objetivo > 0.5 {
                ModoToque::CerrarApp
            } else {
                ModoToque::Nada
            }
        } else if let Some(i) = (0..APPS.len()).find(|&i| self.caja_icono(i).contiene(x, y)) {
            self.pulsar.ir_a(1.0);
            ModoToque::Icono(i)
        } else {
            ModoToque::Nada
        };
        self.toque = Some(Toque { id, x0: x, y0: y, t0: self.t, x, y, modo, muestras: vec![(self.t, y)] });
        self.sucio = true;
    }

    pub fn toque_mover(&mut self, id: u32, x: f32, y: f32) {
        let alto = self.alto;
        let t = self.t;
        let Some(toque) = self.toque.as_mut().filter(|tq| tq.id == id) else { return };
        toque.x = x;
        toque.y = y;
        toque.muestras.push((t, y));
        toque.muestras.retain(|(ts, _)| t - *ts < 0.08);
        if toque.modo.es_de_panel() {
            let (x0, y0) = (toque.x0, toque.y0);
            let mut modo = std::mem::replace(&mut toque.modo, ModoToque::Nada);
            self.mover_paneles(&mut modo, x0, y0, x, y);
            if let Some(tq) = self.toque.as_mut() {
                tq.modo = modo;
            }
            return;
        }
        let (dx, dy) = (x - toque.x0, y - toque.y0);
        match toque.modo {
            ModoToque::Icono(_) if dx.hypot(dy) > 30.0 * self.e => {
                toque.modo = ModoToque::Nada;
                self.pulsar.ir_a(0.0);
            }
            ModoToque::CerrarApp => {
                let a = ((toque.y0 - y) / (alto * 0.45)).max(0.0);
                let a = if a > 1.0 { 1.0 + (a - 1.0) * 0.25 } else { a }; // resistencia al final
                self.arrastre.fijar(a, 0.0);
            }
            _ => {}
        }
        self.sucio = true;
    }

    pub fn toque_fin(&mut self, id: u32) {
        let Some(toque) = self.toque.take() else { return };
        if toque.id != id {
            self.toque = Some(toque);
            return;
        }
        self.pulsar.ir_a(0.0);
        match toque.modo {
            ModoToque::Icono(i) => {
                if self.caja_icono(i).contiene(toque.x, toque.y) && self.t - toque.t0 < 0.8 {
                    self.abrir_app(i);
                }
            }
            ModoToque::CerrarApp => {
                // Velocidad hacia arriba en "pantallas por segundo".
                let v = match (toque.muestras.first(), toque.muestras.last()) {
                    (Some(a), Some(b)) if b.0 > a.0 => (a.1 - b.1) / (b.0 - a.0) / self.alto,
                    _ => 0.0,
                };
                if self.arrastre.valor > 0.22 || v > 0.9 {
                    self.cerrar_app();
                } else {
                    self.arrastre.ir_a(0.0);
                }
            }
            ModoToque::Menu => self.toque_menu(toque.x, toque.y),
            ModoToque::Nada => {}
            modo => {
                // Velocidad vertical (pantallas/s, hacia abajo positiva) y si fue un toque quieto.
                let v = match (toque.muestras.first(), toque.muestras.last()) {
                    (Some(a), Some(b)) if b.0 > a.0 => (b.1 - a.1) / (b.0 - a.0) / self.alto,
                    _ => 0.0,
                };
                let quieto = (toque.x - toque.x0).hypot(toque.y - toque.y0) < 24.0 * self.e;
                self.soltar_paneles(modo, toque.x, toque.y, v, quieto);
            }
        }
        self.sucio = true;
    }

    // ---------- pantalla de arranque ----------

    /// Empezar con el logo y la barra de carga (al encender el móvil).
    pub fn con_arranque(&mut self) {
        self.arranque = Some(Arranque { barra: Muelle::new(0.0, 60.0, 0.0), pedido_fin: false, terminado_en: None });
        self.t_intro = f32::MAX;
    }


    /// Progreso real (0–1) y si el sistema ya terminó de arrancar.
    pub fn progreso_arranque(&mut self, fraccion: f32, terminado: bool) {
        if let Some(a) = &mut self.arranque {
            if terminado {
                a.pedido_fin = true;
                a.barra.ir_a(1.0);
            } else if fraccion > a.barra.objetivo {
                // La barra nunca retrocede y no llega al final hasta que termina.
                a.barra.ir_a(fraccion.min(0.98));
            }
            self.sucio = true;
        }
    }

    // ---------- ventana de apagado ----------

    fn caja_menu(&self) -> Caja {
        let (w, h) = (MENU_W * self.e, MENU_H * self.e);
        Caja { x: (self.ancho - w) / 2.0, y: (self.alto - h) / 2.0, w, h }
    }

    pub fn abrir_menu_apagado(&mut self) {
        if self.menu.is_none() {
            self.menu = Some(MenuApagado { confirmado: None, entregada: false });
            self.menu_m.fijar(0.0, 0.0);
        }
        self.menu_m.ir_a(1.0);
        self.toque = None;
        self.pulsar.ir_a(0.0);
        self.sucio = true;
    }

    pub fn cerrar_menu_apagado(&mut self) {
        if let Some(m) = &self.menu {
            if m.confirmado.is_none() {
                self.menu_m.ir_a(0.0);
            }
        }
    }

    pub fn menu_abierto(&self) -> bool {
        self.menu.is_some() && self.menu_m.objetivo > 0.5
    }

    fn toque_menu(&mut self, x: f32, y: f32) {
        let c = self.caja_menu();
        let e = self.e;
        let t = self.t;
        let Some(m) = &mut self.menu else { return };
        if m.confirmado.is_some() {
            return;
        }
        let dentro = |cx: f32, cy: f32, r: f32| ((x - (c.x + cx * e)).powi(2) + (y - (c.y + cy * e)).powi(2)).sqrt() <= r * e;
        if dentro(230.0, 340.0, 130.0) {
            m.confirmado = Some((AccionSistema::Apagar, t));
            self.tex.menu_aviso = None;
        } else if dentro(610.0, 340.0, 130.0) {
            m.confirmado = Some((AccionSistema::Reiniciar, t));
            self.tex.menu_aviso = None;
        } else if !c.contiene(x, y) {
            // Toque fuera de la ventana: se cierra
            self.menu_m.ir_a(0.0);
        }
    }

    /// La acción confirmada, cuando su animación ya se ha visto (una sola vez).
    pub fn tomar_accion(&mut self) -> Option<AccionSistema> {
        let t = self.t;
        let m = self.menu.as_mut()?;
        match m.confirmado {
            Some((a, t0)) if !m.entregada && t - t0 > 0.9 => {
                m.entregada = true;
                Some(a)
            }
            _ => None,
        }
    }

    /// Si apagar o reiniciar falla, se cierra la ventana y se vuelve a Brisa.
    pub fn accion_fallida(&mut self) {
        if let Some(m) = &mut self.menu {
            m.confirmado = None;
            m.entregada = false;
        }
        self.menu_m.ir_a(0.0);
        self.sucio = true;
    }

    pub fn toque_cancelar(&mut self) {
        if self.toque.as_ref().is_some_and(|t| t.modo.es_de_panel()) {
            let t = self.toque.take().unwrap();
            self.soltar_paneles(t.modo, t.x, t.y, 0.0, false);
            return;
        }
        if let Some(t) = self.toque.as_ref() {
            let id = t.id;
            self.toque.as_mut().unwrap().modo = ModoToque::Nada;
            self.toque_fin(id);
        }
        self.arrastre.ir_a(0.0);
    }

    pub(crate) fn abrir_app(&mut self, i: usize) {
        self.app_abierta = Some(i);
        self.arrastre.fijar(0.0, 0.0);
        self.abrir.fijar(0.0, 0.0);
        self.abrir.ir_a(1.0);
        self.tex.app = None; // se pinta en preparar()
    }

    fn cerrar_app(&mut self) {
        self.abrir.ir_a(0.0);
        self.arrastre.ir_a(0.0);
    }

    // ---------- tiempo ----------

    /// Avanza `dt` segundos. Devuelve true si hay que seguir pintando.
    pub fn avanzar(&mut self, dt: f32) -> bool {
        self.t += dt;
        let mut vivo = false;
        vivo |= self.abrir.avanzar(dt);
        vivo |= self.arrastre.avanzar(dt);
        vivo |= self.pulsar.avanzar(dt);
        vivo |= self.menu_m.avanzar(dt);
        vivo |= self.avanzar_paneles(dt);
        if self.menu.is_some() && self.menu_m.objetivo == 0.0 && self.menu_m.en_reposo() {
            self.menu = None; // las texturas se sueltan en preparar()
            vivo = true;
        }
        if self.menu.as_ref().is_some_and(|m| m.confirmado.is_some()) {
            vivo = true;
        }
        if self.app_abierta.is_some() && self.abrir.objetivo == 0.0 && self.abrir.en_reposo() {
            self.app_abierta = None; // la textura se suelta en preparar()
            vivo = true;
        }
        if let Some(a) = &mut self.arranque {
            vivo |= a.barra.avanzar(dt);
            if a.pedido_fin && a.terminado_en.is_none() && a.barra.valor > 0.985 && self.t > 1.2 {
                a.terminado_en = Some(self.t);
                self.t_intro = self.t + 0.2;
            }
            match a.terminado_en {
                Some(t0) if self.t - t0 > 0.9 => self.arranque = None,
                Some(_) => vivo = true,
                None => {}
            }
        }
        let intro = (0.0..2.2).contains(&(self.t - self.t_intro));
        let s = std::mem::replace(&mut self.sucio, false);
        vivo || intro || s || self.toque.is_some()
    }

    pub fn marcar_sucio(&mut self) {
        self.sucio = true;
    }

    /// Crea o suelta texturas fuera del fotograma (reloj, app abierta).
    pub fn preparar(&mut self, r: &mut GlesRenderer) -> Result<(), GlesError> {
        let ahora = chrono::Local::now();
        let minuto = ahora.format("%H:%M").to_string();
        if minuto != self.minuto {
            self.minuto = minuto;
            self.tex.barra_clara = Some(subir(r, self.pintar_barra(&ahora, [255, 255, 255, 255]))?);
            self.tex.barra_oscura = Some(subir(r, self.pintar_barra(&ahora, [20, 20, 24, 255]))?);
            self.tex.widget = Some(subir(r, self.pintar_widget(&ahora))?);
        }
        match (self.app_abierta, self.tex.app.is_some()) {
            (Some(i), false) => self.tex.app = Some(subir(r, self.pintar_app(i))?),
            (None, true) => self.tex.app = None, // libera la memoria de la GPU
            _ => {}
        }
        self.preparar_paneles(r)?;
        match &self.menu {
            Some(m) => {
                if self.tex.menu.is_none() {
                    self.tex.menu = Some(subir(r, self.pintar_menu())?);
                }
                if let (Some((accion, _)), None) = (m.confirmado, &self.tex.menu_aviso) {
                    self.tex.menu_aviso = Some(subir(r, self.pintar_aviso(accion))?);
                }
            }
            None => {
                self.tex.menu = None;
                self.tex.menu_aviso = None;
            }
        }
        Ok(())
    }

    fn pintar_menu(&self) -> Pixmap {
        let (e, tx) = (self.e, self.tx);
        let (w, h) = (MENU_W * e, MENU_H * e);
        let mut l = Pixmap::new(w as u32, h as u32).unwrap();
        dibujo::rellenar_redondeado(&mut l, 0.0, 0.0, w, h, 66.0 * e, color(38, 38, 50, 248));
        dibujo::borde_redondeado(&mut l, 1.0, 1.0, w - 2.0, h - 2.0, 65.0 * e, 1.5, color(255, 255, 255, 50));
        let f = &self.fuentes;
        let blanco = [255, 255, 255, 255];
        f.escribir(&mut l, "OnePlus One", w / 2.0, 120.0 * e, 30.0 * tx, Peso::Seminegrita, blanco, Alineacion::Centro);
        let boton = |l: &mut Pixmap, cx: f32, fondo: &str, glifo: &str, texto: &str| {
            let d = (210.0 * e) as u32;
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="12" fill="{fondo}"/><g transform="translate(5.5 5.5) scale(0.54)" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">{glifo}</g></svg>"##
            );
            let icono = dibujo::svg(&svg, d, d);
            l.draw_pixmap((cx * e - d as f32 / 2.0) as i32, (235.0 * e) as i32, icono.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
            f.escribir(l, texto, cx * e, 500.0 * e, 28.0 * tx, Peso::Media, blanco, Alineacion::Centro);
        };
        boton(&mut l, 230.0, "#ff453a", r##"<path d="M12 3v8"/><path d="M6.3 6.8a8 8 0 1 0 11.4 0"/>"##, "Apagar");
        boton(&mut l, 610.0, "rgba(255,255,255,0.22)", r##"<path d="M20 12a8 8 0 1 1-2.34-5.66"/><path d="M20 4v5h-5"/>"##, "Reiniciar");
        l
    }

    fn pintar_aviso(&self, accion: AccionSistema) -> Pixmap {
        let tx = self.tx;
        let texto = match accion {
            AccionSistema::Apagar => "Apagando…",
            AccionSistema::Reiniciar => "Reiniciando…",
        };
        let aviso = (accion == AccionSistema::Apagar && sistema::cargador_conectado())
            .then_some("Con el cable conectado, el móvil se volverá a encender para cargar");
        let mut w = self.fuentes.medir(texto, 40.0 * tx, Peso::Media) + 40.0 * tx;
        if let Some(a) = aviso {
            w = w.max(self.fuentes.medir(a, 22.0 * tx, Peso::Media) + 40.0 * tx).min(self.ancho);
        }
        let h = if aviso.is_some() { 140.0 * tx } else { 80.0 * tx };
        let mut l = Pixmap::new(w as u32, h as u32).unwrap();
        self.fuentes.escribir(&mut l, texto, w / 2.0, 56.0 * tx, 40.0 * tx, Peso::Media, [255, 255, 255, 230], Alineacion::Centro);
        if let Some(a) = aviso {
            self.fuentes.escribir(&mut l, a, w / 2.0, 118.0 * tx, 22.0 * tx, Peso::Media, [255, 255, 255, 140], Alineacion::Centro);
        }
        l
    }

    fn pintar_barra(&self, ahora: &chrono::DateTime<chrono::Local>, c: [u8; 4]) -> Pixmap {
        let e = self.tx;
        let mut l = Pixmap::new(self.ancho as u32, (84.0 * e) as u32).unwrap();
        let f = &self.fuentes;
        f.escribir(&mut l, &ahora.format("%H:%M").to_string(), 54.0 * e, 58.0 * e, 33.0 * e, Peso::Seminegrita, c, Alineacion::Izquierda);
        let col = |a: u8| color(c[0], c[1], c[2], a);
        let t = e; // tamaño de los textos
        let e = self.e * TEXTO_BASE; // iconos: tamaño fijo
        // Batería
        let bat = sistema::bateria();
        let centro = 46.0 * t; // centro vertical de los textos de la barra
        let (bx, bw, bh) = (self.ancho - 54.0 * t - 66.0 * e, 60.0 * e, 30.0 * e);
        let by = centro - bh / 2.0;
        dibujo::borde_redondeado(&mut l, bx, by, bw, bh, 9.0 * e, 3.0 * e, col(150));
        let p = bat.porcentaje.unwrap_or(50) as f32 / 100.0;
        let relleno = if bat.porcentaje.is_some_and(|v| v <= 15) { color(255, 69, 58, 255) } else if bat.cargando { color(48, 209, 88, 255) } else { col(255) };
        dibujo::rellenar_redondeado(&mut l, bx + 5.0 * e, by + 5.0 * e, (bw - 10.0 * e) * p, bh - 10.0 * e, 5.0 * e, relleno);
        dibujo::rellenar_redondeado(&mut l, bx + bw + 3.0 * e, by + 9.0 * e, 4.5 * e, 12.0 * e, 2.0 * e, col(150));
        if let Some(v) = bat.porcentaje {
            f.escribir(&mut l, &format!("{v} %"), bx - 14.0 * e, 55.0 * t, 26.0 * t, Peso::Media, c, Alineacion::Derecha);
        }
        // Wi-Fi: tres arcos, rellenos según la calidad
        if let Some(q) = sistema::wifi() {
            let nivel = if q > 45.0 { 3 } else if q > 25.0 { 2 } else { 1 };
            let cx = bx - 14.0 * e - f.medir("100 %", 26.0 * t, Peso::Media) - 60.0 * e;
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 19"><g fill="none" stroke-width="2.6" stroke-linecap="round"><path d="M2 7a15 15 0 0 1 20 0" stroke="rgb({r},{g},{b})" stroke-opacity="{a3}"/><path d="M5.5 10.5a10 10 0 0 1 13 0" stroke="rgb({r},{g},{b})" stroke-opacity="{a2}"/></g><circle cx="12" cy="15.5" r="2.2" fill="rgb({r},{g},{b})"/></svg>"##,
                r = c[0], g = c[1], b = c[2],
                a3 = if nivel >= 3 { 1.0 } else { 0.35 },
                a2 = if nivel >= 2 { 1.0 } else { 0.35 },
            );
            let icono = dibujo::svg(&svg, (42.0 * e) as u32, (33.0 * e) as u32);
            l.draw_pixmap((cx) as i32, (centro - 16.5 * e) as i32, icono.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
        }
        l
    }

    fn pintar_widget(&self, ahora: &chrono::DateTime<chrono::Local>) -> Pixmap {
        let e = self.e;
        let (w, h) = (936.0 * e, 255.0 * e);
        let mut l = Pixmap::new(w as u32, h as u32).unwrap();
        dibujo::rellenar_redondeado(&mut l, 0.0, 0.0, w, h, 51.0 * e, color(255, 255, 255, 41));
        dibujo::borde_redondeado(&mut l, 1.0, 1.0, w - 2.0, h - 2.0, 50.0 * e, 1.5, color(255, 255, 255, 56));
        let f = &self.fuentes;
        let blanco = [255, 255, 255, 255];
        let tx = self.tx;
        f.escribir(&mut l, &ahora.format("%H:%M").to_string(), 44.0 * e, 140.0 * e, 120.0 * e, Peso::Ligera, blanco, Alineacion::Izquierda);
        let fecha = sistema::fecha_larga(ahora);
        f.escribir(&mut l, &fecha, 48.0 * e, 212.0 * e, 30.0 * tx, Peso::Seminegrita, blanco, Alineacion::Izquierda);
        let (usada, total) = sistema::memoria();
        let linea = format!("RAM {usada} / {total} MB");
        f.escribir(&mut l, &linea, w - 48.0 * e, 92.0 * e, 26.0 * tx, Peso::Media, [255, 255, 255, 210], Alineacion::Derecha);
        f.escribir(&mut l, "Nura · OnePlus One", w - 48.0 * e, 140.0 * e, 24.0 * tx, Peso::Media, [255, 255, 255, 160], Alineacion::Derecha);
        l
    }

    fn pintar_app(&self, i: usize) -> Pixmap {
        let e = self.tx;
        let (w, h) = (self.ancho, self.alto);
        let mut l = Pixmap::new(w as u32, h as u32).unwrap();
        l.fill(color(0xf4, 0xf3, 0xf8, 255));
        let f = &self.fuentes;
        let app = &APPS[i];
        let negro = [17, 17, 17, 255];
        let gris = [138, 138, 147, 255];
        f.escribir(&mut l, app.nombre, 60.0 * e, 250.0 * e, 78.0 * e, Peso::Seminegrita, negro, Alineacion::Izquierda);

        if app.clave == "ajustes" {
            let (usada, total) = sistema::memoria();
            let bat = sistema::bateria();
            let filas: Vec<(String, String)> = vec![
                ("Dispositivo".into(), "OnePlus One".into()),
                ("Sistema".into(), sistema::sistema_operativo()),
                ("Kernel".into(), sistema::kernel()),
                ("Memoria".into(), format!("{usada} de {total} MB")),
                ("Brisa (este proceso)".into(), format!("{:.1} MB", sistema::memoria_propia())),
                ("Batería".into(), match bat.porcentaje { Some(p) => format!("{p} %{}", if bat.cargando { " · cargando" } else { "" }), None => "—".into() }),
                ("Encendido".into(), sistema::encendido()),
                ("Interfaz".into(), format!("Brisa {}", env!("CARGO_PKG_VERSION"))),
            ];
            f.escribir(&mut l, "INFORMACIÓN", 84.0 * e, 360.0 * e, 28.0 * e, Peso::Seminegrita, gris, Alineacion::Izquierda);
            let alto_fila = 110.0 * e;
            let (cx, cy, cw) = (48.0 * e, 384.0 * e, w - 96.0 * e);
            dibujo::rellenar_redondeado(&mut l, cx, cy, cw, alto_fila * filas.len() as f32, 33.0 * e, color(255, 255, 255, 255));
            for (k, (a, b)) in filas.iter().enumerate() {
                let y = cy + alto_fila * k as f32;
                f.escribir(&mut l, a, cx + 39.0 * e, y + 68.0 * e, 34.0 * e, Peso::Media, negro, Alineacion::Izquierda);
                f.escribir(&mut l, b, cx + cw - 39.0 * e, y + 68.0 * e, 32.0 * e, Peso::Media, gris, Alineacion::Derecha);
                if k + 1 < filas.len() {
                    dibujo::rellenar_redondeado(&mut l, cx + 39.0 * e, y + alto_fila - 1.0, cw - 39.0 * e, 1.5, 0.0, color(225, 225, 230, 255));
                }
            }
        } else {
            let lado = (300.0 * e) as u32;
            let icono = Self::pintar_icono(f, app, lado);
            l.draw_pixmap(((w - lado as f32) / 2.0) as i32, (h * 0.36) as i32, icono.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
            f.escribir(&mut l, "Próximamente", w / 2.0, h * 0.36 + lado as f32 + 110.0 * e, 52.0 * e, Peso::Seminegrita, negro, Alineacion::Centro);
            f.escribir(&mut l, "Esta app llegará en la fase 2.", w / 2.0, h * 0.36 + lado as f32 + 170.0 * e, 34.0 * e, Peso::Media, gris, Alineacion::Centro);
        }
        f.escribir(&mut l, "Desliza desde abajo para volver", w / 2.0, h - 90.0 * e, 28.0 * e, Peso::Media, [160, 160, 168, 255], Alineacion::Centro);
        dibujo::redondear_esquinas(&mut l, 54.0 * e);
        l
    }

    /// Logo Gema centrado y, si se pide, la barra de carga (estilo macOS) debajo.
    fn pintar_logo_y_barra(&self, frame: &mut GlesFrame<'_, '_>, barra: Option<f32>, alfa: f32, escala: f32) -> Result<(), GlesError> {
        let todo = Rectangle::<i32, Physical>::from_size((self.ancho as i32, self.alto as i32).into());
        let dibuja = |frame: &mut GlesFrame<'_, '_>, tex: &GlesTexture, src: (f32, f32), dst: Caja, a: f32| -> Result<(), GlesError> {
            if a <= 0.003 || dst.w < 0.5 {
                return Ok(());
            }
            let s = Rectangle::<f64, CoordBuffer>::new((src.0 as f64, 0.0).into(), (src.1 as f64, tex.size().h as f64).into());
            let d = Rectangle::<i32, Physical>::new((dst.x.round() as i32, dst.y.round() as i32).into(), (dst.w.round().max(1.0) as i32, dst.h.round() as i32).into());
            Frame::render_texture_from_to(frame, tex, s, d, &[todo], &[], Transform::Normal, a.min(1.0))
        };
        let lado = self.tex.logo.size().w as f32;
        let cy = self.alto * 0.44;
        let logo = Caja { x: (self.ancho - lado) / 2.0, y: cy - lado / 2.0, w: lado, h: lado }.escalar(escala, self.ancho / 2.0, cy);
        dibuja(frame, &self.tex.logo, (0.0, lado), logo, alfa)?;
        if let Some(p) = barra {
            let (w, h) = (self.tex.barra.size().w as f32, self.tex.barra.size().h as f32);
            let (x, y) = ((self.ancho - w) / 2.0, cy + 300.0 * self.e);
            let a = alfa * alfa;
            dibuja(frame, &self.tex.barra_fondo, (0.0, w), Caja { x, y, w, h }, a)?;
            // Relleno: parte izquierda de la píldora + su extremo derecho redondeado
            let lleno = (w * p).max(h);
            let r = h / 2.0;
            dibuja(frame, &self.tex.barra, (0.0, lleno - r), Caja { x, y, w: lleno - r, h }, a)?;
            dibuja(frame, &self.tex.barra, (w - r, r), Caja { x: x + lleno - r, y, w: r, h }, a)?;
        }
        Ok(())
    }

    // ---------- pintado por fotograma (solo composición de texturas) ----------

    pub fn dibujar(&self, frame: &mut GlesFrame<'_, '_>) -> Result<(), GlesError> {
        let todo = Rectangle::<i32, Physical>::from_size((self.ancho as i32, self.alto as i32).into());
        frame.clear(Color32F::new(0.0, 0.0, 0.0, 1.0), &[todo])?;

        let pintar = |frame: &mut GlesFrame<'_, '_>, tex: &GlesTexture, c: Caja, alfa: f32| -> Result<(), GlesError> {
            if alfa <= 0.003 || c.w < 1.0 || c.h < 1.0 {
                return Ok(());
            }
            let src = Rectangle::<f64, CoordBuffer>::from_size(tex.size().to_f64());
            let dst = Rectangle::<i32, Physical>::new(
                (c.x.round() as i32, c.y.round() as i32).into(),
                (c.w.round() as i32, c.h.round() as i32).into(),
            );
            Frame::render_texture_from_to(frame, tex, src, dst, &[todo], &[], Transform::Normal, alfa.min(1.0))
        };

        let abrir = self.abrir.valor.clamp(0.0, 1.0);
        // La pantalla de inicio se aleja un poco cuando hay una app delante.
        let s_inicio = 1.0 - 0.06 * abrir;
        let (cx, cy) = (self.ancho / 2.0, self.alto / 2.0);
        let inicio = |c: Caja| c.escalar(s_inicio, cx, cy);

        pintar(frame, &self.tex.fondo, Caja { x: 0.0, y: 0.0, w: self.ancho, h: self.alto }, 1.0)?;

        // Widget
        if let Some(w) = &self.tex.widget {
            let p = rebote((self.t - self.t_intro - 0.1) / 1.0);
            let c = Caja { x: 72.0 * self.e, y: 180.0 * self.e, w: w.size().w as f32, h: w.size().h as f32 };
            let c = c.escalar(0.9 + 0.1 * p, c.x + c.w / 2.0, c.y + c.h / 2.0);
            pintar(frame, w, inicio(c), (p * 1.5).min(1.0))?;
        }
        // Dock
        let dock = Caja { x: 36.0 * self.e, y: self.alto - (1920.0 - 1629.0) * self.e, w: self.tex.dock.size().w as f32, h: self.tex.dock.size().h as f32 };
        pintar(frame, &self.tex.dock, inicio(dock), ((self.t - self.t_intro - 0.05) / 0.5).clamp(0.0, 1.0))?;

        // Iconos con entrada escalonada y rebote
        for i in 0..APPS.len() {
            if self.app_abierta == Some(i) && abrir > 0.02 {
                continue; // el icono "se convierte" en la app
            }
            let c = self.caja_icono(i);
            let dist = ((c.x - 450.0 * self.e).powi(2) + (c.y - 960.0 * self.e).powi(2)).sqrt() / (1050.0 * self.e);
            let p = rebote((self.t - self.t_intro - 0.15 - dist * 0.35) / 1.0);
            let mut s = 0.55 + 0.45 * p;
            if let Some(Toque { modo: ModoToque::Icono(k), .. }) = &self.toque {
                if *k == i {
                    s *= 1.0 - 0.1 * self.pulsar.valor;
                }
            }
            let ce = c.escalar(s, c.x + c.w / 2.0, c.y + c.h / 2.0);
            let alfa = (p * 1.5).min(1.0);
            pintar(frame, &self.tex.iconos[i], inicio(ce), alfa)?;
            if i < EN_CUADRICULA {
                let et = &self.tex.etiquetas[i];
                let (ew, eh) = (et.size().w as f32, et.size().h as f32);
                let ce = Caja { x: c.x + c.w / 2.0 - ew / 2.0, y: c.y + c.h + 6.0 * self.e, w: ew, h: eh };
                pintar(frame, et, inicio(ce), alfa)?;
            }
        }

        // Oscurecer el inicio detrás de la app
        if abrir > 0.0 {
            frame.draw_solid(todo, &[todo], Color32F::new(0.0, 0.0, 0.0, 0.35 * abrir))?;
        }

        // App abierta (o abriéndose / cerrándose)
        if let (Some(i), Some(tex)) = (self.app_abierta, &self.tex.app) {
            let c = self.caja_app();
            pintar(frame, tex, c, (self.abrir.valor * 2.5).clamp(0.0, 1.0))?;
            // Al principio y al final se ve el icono creciendo/encogiendo
            let alfa_icono = (1.0 - self.abrir.valor * 2.2).clamp(0.0, 1.0);
            pintar(frame, &self.tex.iconos[i], c, alfa_icono)?;
        }

        // Barra de estado y pastilla de inicio (oscuras sobre la app, claras sobre el fondo)
        let k = if self.app_abierta.is_some() {
            ((abrir * (1.0 - self.arrastre.valor.clamp(0.0, 1.0)) - 0.6) / 0.3).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if let (Some(bc), Some(bo)) = (&self.tex.barra_clara, &self.tex.barra_oscura) {
            let c = Caja { x: 0.0, y: 0.0, w: bc.size().w as f32, h: bc.size().h as f32 };
            pintar(frame, bc, c, 1.0 - k)?;
            pintar(frame, bo, c, k)?;
        }
        let pc = &self.tex.pastilla_clara;
        let (pw, ph) = (pc.size().w as f32, pc.size().h as f32);
        let p = Caja { x: (self.ancho - pw) / 2.0, y: self.alto - 33.0 * self.e - ph, w: pw, h: ph };
        pintar(frame, pc, p, 1.0 - k)?;
        pintar(frame, &self.tex.pastilla_oscura, p, k)?;

        // Centro de control, notificaciones y banners
        self.dibujar_paneles(frame)?;

        // Pantalla de arranque
        if let Some(a) = &self.arranque {
            let k = a.terminado_en.map(|t0| ((self.t - t0) / 0.7).clamp(0.0, 1.0)).unwrap_or(0.0);
            let k = k * k * (3.0 - 2.0 * k); // suavizado
            frame.draw_solid(todo, &[todo], Color32F::new(0.0, 0.0, 0.0, 1.0 - k))?;
            self.pintar_logo_y_barra(frame, Some(a.barra.valor.clamp(0.0, 1.0)), 1.0 - k, 1.0 + 0.12 * k)?;
        }

        // Ventana de apagado
        if let Some(m) = &self.menu {
            let v = self.menu_m.valor.clamp(0.0, 1.0);
            frame.draw_solid(todo, &[todo], Color32F::new(0.0, 0.0, 0.0, 0.62 * v))?;
            let fin = m.confirmado.map(|(_, t0)| ((self.t - t0) / 0.6).clamp(0.0, 1.0)).unwrap_or(0.0);
            if let Some(tex) = &self.tex.menu {
                let c = self.caja_menu();
                let s = 0.9 + 0.1 * self.menu_m.valor;
                let c = c.escalar(s, c.x + c.w / 2.0, c.y + c.h / 2.0);
                pintar(frame, tex, c, v * (1.0 - fin))?;
            }
            if fin > 0.0 {
                frame.draw_solid(todo, &[todo], Color32F::new(0.0, 0.0, 0.0, fin))?;
                self.pintar_logo_y_barra(frame, None, fin, 1.0)?;
                if let Some(a) = &self.tex.menu_aviso {
                    let (w, h) = (a.size().w as f32, a.size().h as f32);
                    let y = self.alto * 0.44 + 300.0 * self.e - h / 2.0;
                    pintar(frame, a, Caja { x: (self.ancho - w) / 2.0, y, w, h }, fin)?;
                }
            }
        }
        Ok(())
    }
}
