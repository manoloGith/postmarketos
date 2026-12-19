//! Centro de control (deslizar hacia abajo desde la mitad derecha de arriba) y
//! notificaciones (desde la mitad izquierda). Los dos siguen al dedo y se
//! cierran deslizando hacia arriba o tocando fuera.
//!
//! Todo lo del centro de control actúa de verdad sobre el móvil (control.rs);
//! lo que el móvil no tiene no se muestra.

use smithay::backend::renderer::gles::{GlesError, GlesFrame, GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Color32F, Frame, Texture};
use smithay::utils::{Buffer as CoordBuffer, Physical, Rectangle, Transform};
use tiny_skia::{Pixmap, PixmapPaint, Transform as Tf};

use crate::control::{self, Radio};
use crate::dibujo::{self, color, Alineacion, Peso};
use crate::escena::{subir, Caja, Escena, ModoToque, APPS};
use crate::muelle::Muelle;
use crate::sistema;

// ---------- datos ----------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CualPanel {
    Control,
    Avisos,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Boton {
    Avion,
    Wifi,
    Bluetooth,
    Linterna,
    NoMolestar,
    Ajustes,
    Apagar,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Deslizador {
    Brillo,
    Volumen,
}

#[derive(Default, Clone)]
pub struct EstadoControl {
    pub avion: Option<bool>,
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub linterna: Option<bool>,
    pub brillo: Option<f32>,
    pub volumen: Option<f32>,
    pub red: Option<String>,
}

impl EstadoControl {
    /// Para las capturas en un PC sin Wi-Fi, brillo ni linterna.
    pub fn simulado() -> Self {
        EstadoControl {
            avion: Some(false),
            wifi: Some(true),
            bluetooth: Some(false),
            linterna: Some(false),
            brillo: Some(0.55),
            volumen: Some(0.4),
            red: Some("MiCasa_5G".into()),
        }
    }

    pub fn leer() -> Self {
        EstadoControl {
            avion: control::modo_avion(),
            wifi: control::radio_activa(Radio::Wifi),
            bluetooth: control::radio_activa(Radio::Bluetooth),
            linterna: control::linterna(),
            brillo: control::brillo(),
            volumen: control::volumen(),
            red: control::red_wifi(),
        }
    }
}

pub struct Aviso {
    pub id: u64,
    pub titulo: String,
    pub cuerpo: String,
    pub icono: Option<usize>,
    pub hora: String,
    pub tex: Option<GlesTexture>,
    /// Desplazamiento horizontal al deslizarlo para descartarlo.
    pub dx: Muelle,
    pub saliendo: bool,
}

pub struct Banner {
    pub id: u64,
    pub desde: f32,
    pub m: Muelle,
}

pub struct Paneles {
    pub cual: Option<CualPanel>,
    pub m: Muelle,
    pub estado: EstadoControl,
    pub no_molestar: bool,
    pub tex_control: Option<GlesTexture>,
    pub tex_cabecera: Option<GlesTexture>,
    pub tex_relleno: Option<GlesTexture>,
    pub tex_icono_brillo: Option<GlesTexture>,
    pub tex_icono_volumen: Option<GlesTexture>,
    pub sucio_control: bool,
    pub sucio_cabecera: bool,
    pub avisos: Vec<Aviso>,
    pub siguiente_id: u64,
    pub banner: Option<Banner>,
    /// Capturas: no tocar el sistema, simular los controles.
    pub simulado: bool,
}

impl Paneles {
    pub fn new() -> Self {
        Paneles {
            cual: None,
            m: Muelle::new(0.0, 230.0, 0.1),
            estado: EstadoControl::default(),
            no_molestar: false,
            tex_control: None,
            tex_cabecera: None,
            tex_relleno: None,
            tex_icono_brillo: None,
            tex_icono_volumen: None,
            sucio_control: true,
            sucio_cabecera: true,
            avisos: Vec::new(),
            siguiente_id: 1,
            banner: None,
            simulado: false,
        }
    }

    /// Botones que existen de verdad en este móvil, en orden.
    pub fn botones(&self) -> Vec<Boton> {
        let e = &self.estado;
        let mut b = Vec::new();
        if e.avion.is_some() {
            b.push(Boton::Avion);
        }
        if e.wifi.is_some() {
            b.push(Boton::Wifi);
        }
        if e.bluetooth.is_some() {
            b.push(Boton::Bluetooth);
        }
        if e.linterna.is_some() {
            b.push(Boton::Linterna);
        }
        b.extend([Boton::NoMolestar, Boton::Ajustes, Boton::Apagar]);
        b
    }

    fn activo(&self, b: Boton) -> bool {
        let e = &self.estado;
        match b {
            Boton::Avion => e.avion == Some(true),
            Boton::Wifi => e.wifi == Some(true),
            Boton::Bluetooth => e.bluetooth == Some(true),
            Boton::Linterna => e.linterna == Some(true),
            Boton::NoMolestar => self.no_molestar,
            Boton::Ajustes | Boton::Apagar => false,
        }
    }
}

// ---------- geometría (diseño de 1080 px, en relación al panel) ----------

const BLOQUE: f32 = 450.0;
const AZULEJO: f32 = 207.0;
const Y0: f32 = 200.0;

impl Escena {
    fn zona_superior(&self) -> f32 {
        0.09 * self.alto
    }

    /// Caja de cada hueco: los 4 primeros, botones redondos en el bloque de
    /// arriba a la izquierda; los demás, azulejos cuadrados debajo.
    fn caja_hueco(&self, i: usize) -> (Caja, bool) {
        let e = self.e;
        if i < 4 {
            let (c, f) = ((i % 2) as f32, (i / 2) as f32);
            let d = 140.0 * e;
            let cx = (72.0 + 117.0 + c * 216.0) * e;
            let cy = (Y0 + 100.0 + f * 210.0) * e;
            (Caja { x: cx - d / 2.0, y: cy - d / 2.0, w: d, h: d }, true)
        } else {
            let k = i - 4;
            let (c, f) = ((k % 2) as f32, (k / 2) as f32);
            (Caja { x: (72.0 + c * 243.0) * e, y: (Y0 + 486.0 + f * 243.0) * e, w: AZULEJO * e, h: AZULEJO * e }, false)
        }
    }

    fn caja_deslizador(&self, d: Deslizador) -> Caja {
        let e = self.e;
        let solo_brillo = self.paneles.estado.volumen.is_none();
        let x = match (d, solo_brillo) {
            (Deslizador::Brillo, true) => 558.0 + (BLOQUE - AZULEJO) / 2.0,
            (Deslizador::Brillo, false) => 558.0,
            (Deslizador::Volumen, _) => 801.0,
        };
        Caja { x: x * e, y: (Y0 + 486.0) * e, w: AZULEJO * e, h: BLOQUE * e }
    }

    fn alto_tarjeta(&self) -> f32 {
        let (e, tx) = (self.e, self.tx);
        40.0 * e + 26.0 * tx + 14.0 * e + 32.0 * tx + 10.0 * e + 28.0 * tx + 34.0 * e
    }

    fn caja_tarjeta(&self, k: usize) -> Caja {
        let e = self.e;
        let h = self.alto_tarjeta();
        Caja { x: 72.0 * e, y: 600.0 * e + k as f32 * (h + 24.0 * e), w: 936.0 * e, h }
    }

    fn tarjetas_visibles(&self) -> usize {
        let h = self.alto_tarjeta() + 24.0 * self.e;
        (((self.alto - 600.0 * self.e - 160.0 * self.e) / h).floor().max(0.0) as usize).min(self.paneles.avisos.len())
    }

    fn caja_borrar(&self) -> Caja {
        let e = self.e;
        Caja { x: 800.0 * e, y: 506.0 * e, w: 208.0 * e, h: 72.0 * e }
    }

    // ---------- abrir y cerrar ----------

    pub fn panel_abierto(&self) -> bool {
        self.paneles.cual.is_some()
    }

    fn preparar_panel(&mut self, cual: CualPanel) {
        self.paneles.banner = None; // con un panel abierto, el banner sobra
        if self.paneles.cual != Some(cual) {
            self.paneles.cual = Some(cual);
            self.paneles.m.fijar(0.0, 0.0);
            if cual == CualPanel::Control {
                self.paneles.estado = if self.paneles.simulado { EstadoControl::simulado() } else { EstadoControl::leer() };
                self.paneles.sucio_control = true;
            } else {
                self.paneles.sucio_cabecera = true;
            }
        }
    }

    pub fn abrir_panel(&mut self, cual: CualPanel) {
        self.preparar_panel(cual);
        self.paneles.m.ir_a(1.0);
        self.paneles.banner = None;
        self.sucio = true;
    }

    pub fn cerrar_panel(&mut self) {
        self.paneles.m.ir_a(0.0);
        self.sucio = true;
    }

    /// Avanza las animaciones de los paneles; true si algo se mueve.
    pub(crate) fn avanzar_paneles(&mut self, dt: f32) -> bool {
        let t = self.t;
        let p = &mut self.paneles;
        let mut vivo = p.m.avanzar(dt);
        if p.cual.is_some() && p.m.objetivo == 0.0 && p.m.en_reposo() {
            p.cual = None; // texturas fuera en preparar_paneles()
            vivo = true;
        }
        for a in p.avisos.iter_mut() {
            vivo |= a.dx.avanzar(dt);
        }
        let antes = p.avisos.len();
        p.avisos.retain(|a| !(a.saliendo && a.dx.en_reposo()));
        if p.avisos.len() != antes {
            p.sucio_cabecera = true;
            vivo = true;
        }
        if let Some(b) = &mut p.banner {
            if t - b.desde > 4.0 {
                b.m.ir_a(0.0);
            }
            vivo |= b.m.avanzar(dt);
            if b.m.objetivo == 0.0 && b.m.en_reposo() {
                p.banner = None;
                vivo = true;
            }
        }
        vivo
    }

    // ---------- avisos ----------

    /// Añade un aviso. Devuelve true si debe encender la pantalla.
    pub fn nuevo_aviso(&mut self, titulo: &str, cuerpo: &str, icono: Option<usize>) -> bool {
        let p = &mut self.paneles;
        let id = p.siguiente_id;
        p.siguiente_id += 1;
        p.avisos.insert(
            0,
            Aviso {
                id,
                titulo: titulo.chars().take(80).collect(),
                cuerpo: cuerpo.chars().take(200).collect(),
                icono: icono.filter(|i| *i < APPS.len()),
                hora: chrono::Local::now().format("%H:%M").to_string(),
                tex: None,
                dx: Muelle::new(0.0, 300.0, 0.0),
                saliendo: false,
            },
        );
        p.avisos.truncate(30);
        p.sucio_cabecera = true;
        // Si un panel se está cerrando, el banner sí sale.
        let mostrar = !p.no_molestar && !(p.cual.is_some() && p.m.objetivo > 0.5);
        if mostrar {
            let mut m = Muelle::new(0.0, 220.0, 0.15);
            m.ir_a(1.0);
            p.banner = Some(Banner { id, desde: self.t, m });
        }
        self.sucio = true;
        mostrar
    }

    // ---------- toques ----------

    /// Un dedo baja: ¿lo atienden los paneles? Devuelve el modo si es así.
    pub(crate) fn toque_paneles(&mut self, x: f32, y: f32) -> Option<ModoToque> {
        // Banner: tocarlo abre las notificaciones; arrastrarlo arriba lo quita.
        if let Some(b) = &self.paneles.banner {
            if self.caja_banner(b.m.valor).contiene(x, y) {
                return Some(ModoToque::Banner);
            }
        }
        if let Some(cual) = self.paneles.cual.filter(|_| self.paneles.m.objetivo > 0.5) {
            if cual == CualPanel::Control {
                for d in [Deslizador::Brillo, Deslizador::Volumen] {
                    let disponible = match d {
                        Deslizador::Brillo => self.paneles.estado.brillo,
                        Deslizador::Volumen => self.paneles.estado.volumen,
                    };
                    if let Some(v) = disponible {
                        if self.caja_deslizador(d).contiene(x, y) {
                            return Some(ModoToque::Deslizador(d, v, y));
                        }
                    }
                }
                let botones = self.paneles.botones();
                for (i, b) in botones.iter().enumerate() {
                    if self.caja_hueco(i).0.contiene(x, y) {
                        return Some(ModoToque::BotonPanel(*b));
                    }
                }
            } else {
                if !self.paneles.avisos.is_empty() && self.caja_borrar().contiene(x, y) {
                    return Some(ModoToque::BorrarAvisos);
                }
                for k in 0..self.tarjetas_visibles() {
                    if self.caja_tarjeta(k).contiene(x, y) && !self.paneles.avisos[k].saliendo {
                        return Some(ModoToque::Tarjeta(self.paneles.avisos[k].id));
                    }
                }
            }
            return Some(ModoToque::FondoPanel);
        }
        if self.menu.is_none() && y < self.zona_superior() {
            let cual = if x >= self.ancho / 2.0 { CualPanel::Control } else { CualPanel::Avisos };
            return Some(ModoToque::AbrirPanel(cual));
        }
        None
    }

    /// El dedo se mueve con un modo de los paneles.
    pub(crate) fn mover_paneles(&mut self, modo: &mut ModoToque, x0: f32, y0: f32, x: f32, y: f32) {
        let (dx, dy) = (x - x0, y - y0);
        let recorrido = self.alto * 0.42;
        // Arrastrar hacia arriba dentro de un panel abierto: cerrarlo.
        let cerrar_con_dedo = matches!(modo, ModoToque::FondoPanel | ModoToque::BotonPanel(_) | ModoToque::BorrarAvisos)
            || matches!(modo, ModoToque::Tarjeta(_) if dy < -25.0 * self.e && dy.abs() > dx.abs() * 1.2);
        if cerrar_con_dedo && dy < -25.0 * self.e {
            *modo = ModoToque::CerrarPanel;
        }
        match modo {
            ModoToque::AbrirPanel(cual) => {
                let cual = *cual;
                if dy > 12.0 * self.e {
                    self.preparar_panel(cual);
                }
                if self.paneles.cual == Some(cual) {
                    let p = (dy / recorrido).max(0.0);
                    let p = if p > 1.0 { 1.0 + (p - 1.0) * 0.2 } else { p };
                    self.paneles.m.fijar(p, 0.0);
                }
            }
            ModoToque::CerrarPanel => {
                let p = (1.0 + dy / recorrido).clamp(0.0, 1.0);
                self.paneles.m.fijar(p, 0.0);
            }
            ModoToque::Deslizador(d, v0, ys) => {
                let caja = self.caja_deslizador(*d);
                let v = (*v0 + (*ys - y) / caja.h).clamp(0.0, 1.0);
                match d {
                    Deslizador::Brillo => {
                        self.paneles.estado.brillo = Some(v);
                        if !self.paneles.simulado {
                            control::poner_brillo(v);
                        }
                    }
                    Deslizador::Volumen => self.paneles.estado.volumen = Some(v),
                }
            }
            ModoToque::Tarjeta(id) => {
                let id = *id;
                if let Some(a) = self.paneles.avisos.iter_mut().find(|a| a.id == id) {
                    a.dx.fijar(dx.min(0.0) + dx.max(0.0) * 0.3, 0.0);
                }
            }
            ModoToque::Banner => {
                if let Some(b) = &mut self.paneles.banner {
                    let p = (1.0 + dy.min(0.0) / (200.0 * self.e)).clamp(0.0, 1.0);
                    b.m.fijar(p, 0.0);
                }
            }
            _ => {}
        }
        self.sucio = true;
    }

    /// El dedo se levanta con un modo de los paneles. `v` = velocidad vertical
    /// (pantallas por segundo, positiva hacia abajo); `quieto` = apenas se movió.
    pub(crate) fn soltar_paneles(&mut self, modo: ModoToque, x: f32, y: f32, v: f32, quieto: bool) {
        match modo {
            ModoToque::AbrirPanel(cual) => {
                if self.paneles.cual == Some(cual) && (self.paneles.m.valor > 0.3 || v > 0.8) {
                    self.paneles.m.ir_a(1.0);
                } else {
                    self.paneles.m.ir_a(0.0);
                }
            }
            ModoToque::CerrarPanel => {
                if self.paneles.m.valor < 0.75 || v < -0.8 {
                    self.cerrar_panel();
                } else {
                    self.paneles.m.ir_a(1.0);
                }
            }
            ModoToque::FondoPanel => {
                if quieto {
                    self.cerrar_panel();
                }
            }
            ModoToque::BotonPanel(b) => {
                let (i, _) = self.paneles.botones().iter().enumerate().find(|(_, x)| **x == b).map(|(i, x)| (i, *x)).unwrap_or((0, b));
                if quieto && self.caja_hueco(i).0.contiene(x, y) {
                    self.pulsar_boton(b);
                }
            }
            ModoToque::Deslizador(Deslizador::Volumen, _, _) => {
                if let Some(v) = self.paneles.estado.volumen.filter(|_| !self.paneles.simulado) {
                    if control::poner_volumen(v) {
                        control::pitido();
                    }
                }
            }
            ModoToque::BorrarAvisos => {
                if quieto {
                    for a in self.paneles.avisos.iter_mut() {
                        a.saliendo = true;
                        a.dx.ir_a(-self.ancho * 1.1);
                    }
                }
            }
            ModoToque::Tarjeta(id) => {
                let ancho = self.ancho;
                if let Some(a) = self.paneles.avisos.iter_mut().find(|a| a.id == id) {
                    if a.dx.valor < -0.3 * ancho {
                        a.saliendo = true;
                        a.dx.ir_a(-ancho * 1.1);
                    } else {
                        a.dx.ir_a(0.0);
                    }
                }
            }
            ModoToque::Banner => {
                let quitar = self.paneles.banner.as_ref().is_some_and(|b| b.m.valor < 0.7);
                if quieto {
                    self.abrir_panel(CualPanel::Avisos);
                } else if let Some(b) = &mut self.paneles.banner {
                    b.m.ir_a(if quitar { 0.0 } else { 1.0 });
                }
            }
            _ => {}
        }
        self.sucio = true;
    }

    fn pulsar_boton(&mut self, b: Boton) {
        let e = self.paneles.estado.clone();
        if self.paneles.simulado && !matches!(b, Boton::Ajustes | Boton::Apagar | Boton::NoMolestar) {
            let s = &mut self.paneles.estado;
            match b {
                Boton::Avion => s.avion = s.avion.map(|v| !v),
                Boton::Wifi => s.wifi = s.wifi.map(|v| !v),
                Boton::Bluetooth => s.bluetooth = s.bluetooth.map(|v| !v),
                Boton::Linterna => s.linterna = s.linterna.map(|v| !v),
                _ => {}
            }
            self.paneles.sucio_control = true;
            return;
        }
        match b {
            Boton::Avion => {
                control::poner_modo_avion(e.avion != Some(true));
            }
            Boton::Wifi => {
                control::poner_radio(Radio::Wifi, e.wifi != Some(true));
            }
            Boton::Bluetooth => {
                control::poner_radio(Radio::Bluetooth, e.bluetooth != Some(true));
            }
            Boton::Linterna => {
                control::poner_linterna(e.linterna != Some(true));
            }
            Boton::NoMolestar => self.paneles.no_molestar = !self.paneles.no_molestar,
            Boton::Ajustes => {
                self.cerrar_panel();
                if let Some(i) = APPS.iter().position(|a| a.clave == "ajustes") {
                    self.abrir_app(i);
                }
                return;
            }
            Boton::Apagar => {
                self.cerrar_panel();
                self.abrir_menu_apagado();
                return;
            }
        }
        // Volver a leer lo que de verdad ha quedado (si algo falló, se ve).
        let anterior_red = self.paneles.estado.red.clone();
        self.paneles.estado = EstadoControl { red: anterior_red, ..EstadoControl::leer() };
        self.paneles.sucio_control = true;
    }

    // ---------- texturas (solo mientras se ven) ----------

    pub(crate) fn preparar_paneles(&mut self, r: &mut GlesRenderer) -> Result<(), GlesError> {
        let e = self.e;
        match self.paneles.cual {
            Some(CualPanel::Control) => {
                if self.paneles.sucio_control || self.paneles.tex_control.is_none() {
                    self.paneles.tex_control = Some(subir(r, self.pintar_control())?);
                    self.paneles.sucio_control = false;
                }
                if self.paneles.tex_relleno.is_none() {
                    let (w, h) = ((AZULEJO * e) as u32, (BLOQUE * e) as u32);
                    let mut l = Pixmap::new(w, h).unwrap();
                    dibujo::rellenar_redondeado(&mut l, 0.0, 0.0, w as f32, h as f32, 54.0 * e, color(255, 255, 255, 245));
                    self.paneles.tex_relleno = Some(subir(r, l)?);
                    let icono = |svg: &str| dibujo::svg(svg, (70.0 * e) as u32, (70.0 * e) as u32);
                    self.paneles.tex_icono_brillo = Some(subir(r, icono(SVG_BRILLO))?);
                    self.paneles.tex_icono_volumen = Some(subir(r, icono(SVG_VOLUMEN))?);
                }
            }
            Some(CualPanel::Avisos) => {
                if self.paneles.sucio_cabecera || self.paneles.tex_cabecera.is_none() {
                    self.paneles.tex_cabecera = Some(subir(r, self.pintar_cabecera_avisos())?);
                    self.paneles.sucio_cabecera = false;
                }
                for k in 0..self.tarjetas_visibles() {
                    if self.paneles.avisos[k].tex.is_none() {
                        let l = self.pintar_tarjeta(k);
                        self.paneles.avisos[k].tex = Some(subir(r, l)?);
                    }
                }
            }
            None => {
                // Soltar la memoria de la GPU al cerrar.
                self.paneles.tex_control = None;
                self.paneles.tex_cabecera = None;
                self.paneles.tex_relleno = None;
                self.paneles.tex_icono_brillo = None;
                self.paneles.tex_icono_volumen = None;
                let banner = self.paneles.banner.as_ref().map(|b| b.id);
                for a in self.paneles.avisos.iter_mut() {
                    if Some(a.id) != banner {
                        a.tex = None;
                    }
                }
            }
        }
        if let Some(id) = self.paneles.banner.as_ref().map(|b| b.id) {
            if let Some(k) = self.paneles.avisos.iter().position(|a| a.id == id) {
                if self.paneles.avisos[k].tex.is_none() {
                    let l = self.pintar_tarjeta(k);
                    self.paneles.avisos[k].tex = Some(subir(r, l)?);
                }
            }
        }
        Ok(())
    }

    fn pintar_control(&self) -> Pixmap {
        let (e, tx) = (self.e, self.tx);
        let alto = ((Y0 + 486.0 + BLOQUE + 120.0) * e) as u32;
        let mut l = Pixmap::new(self.ancho as u32, alto).unwrap();
        let f = &self.fuentes;
        let blanco = [255, 255, 255, 255];
        let gris = [255, 255, 255, 150];
        let fondo = color(36, 36, 48, 238);
        let borde = color(255, 255, 255, 34);
        let bloque = |l: &mut Pixmap, x: f32, y: f32, w: f32, h: f32| {
            dibujo::rellenar_redondeado(l, x * e, y * e, w * e, h * e, 54.0 * e, fondo);
            dibujo::borde_redondeado(l, x * e + 1.0, y * e + 1.0, w * e - 2.0, h * e - 2.0, 53.0 * e, 1.5, borde);
        };
        // Bloque de botones redondos y bloque de información
        bloque(&mut l, 72.0, Y0, BLOQUE, BLOQUE);
        bloque(&mut l, 558.0, Y0, BLOQUE, BLOQUE);

        let botones = self.paneles.botones();
        for (i, b) in botones.iter().enumerate() {
            let (c, redondo) = self.caja_hueco(i);
            let on = self.paneles.activo(*b);
            let (fondo_boton, trazo) = match (*b, on) {
                (Boton::Avion, true) => ("#ff9f0a", "#fff"),
                (Boton::Wifi | Boton::Bluetooth, true) => ("#0a84ff", "#fff"),
                (Boton::Linterna, true) => ("#ffffff", "#1c1c22"),
                (Boton::NoMolestar, true) => ("#5e5ce6", "#fff"),
                (Boton::Apagar, _) => ("rgba(255,69,58,0.85)", "#fff"),
                _ => ("rgba(255,255,255,0.18)", "#fff"),
            };
            if !redondo {
                dibujo::rellenar_redondeado(&mut l, c.x, c.y, c.w, c.h, 48.0 * e, fondo);
                dibujo::borde_redondeado(&mut l, c.x + 1.0, c.y + 1.0, c.w - 2.0, c.h - 2.0, 47.0 * e, 1.5, borde);
            }
            let d = if redondo { c.w } else { 112.0 * e };
            let (cx, cy) = if redondo { (c.x + c.w / 2.0, c.y + c.h / 2.0) } else { (c.x + c.w / 2.0, c.y + 86.0 * e) };
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="12" fill="{fondo_boton}"/><g transform="translate(6 6) scale(0.5)" fill="none" stroke="{trazo}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">{}</g></svg>"##,
                glifo(*b)
            );
            let icono = dibujo::svg(&svg, d as u32, d as u32);
            l.draw_pixmap((cx - d / 2.0) as i32, (cy - d / 2.0) as i32, icono.as_ref(), &PixmapPaint::default(), Tf::identity(), None);
            let etiqueta = nombre(*b);
            let (ey, tam) = if redondo { (c.y + c.h + 44.0 * e, 20.0 * tx) } else { (c.y + c.h - 28.0 * e, 20.0 * tx) };
            f.escribir(&mut l, etiqueta, cx, ey, tam, Peso::Media, if on || !redondo { blanco } else { gris }, Alineacion::Centro);
        }

        // Información real: batería, Wi-Fi, memoria
        let bat = sistema::bateria();
        let (usada, total) = sistema::memoria();
        let x = 600.0 * e;
        f.escribir(&mut l, "Batería", x, (Y0 + 72.0) * e, 22.0 * tx, Peso::Media, gris, Alineacion::Izquierda);
        let pct = bat.porcentaje.map(|p| format!("{p} %")).unwrap_or_else(|| "—".into());
        f.escribir(&mut l, &pct, x, (Y0 + 168.0) * e, 66.0 * tx, Peso::Ligera, blanco, Alineacion::Izquierda);
        if bat.cargando {
            f.escribir(&mut l, "Cargando", x + 270.0 * e, (Y0 + 166.0) * e, 22.0 * tx, Peso::Seminegrita, [48, 209, 88, 255], Alineacion::Izquierda);
        }
        let wifi = match (self.paneles.estado.wifi, &self.paneles.estado.red) {
            (Some(false), _) => "Wi-Fi apagado".to_string(),
            (_, Some(r)) => r.clone(),
            (Some(true), None) => "Sin conexión".to_string(),
            (None, _) => "Sin Wi-Fi".to_string(),
        };
        f.escribir(&mut l, "Wi-Fi", x, (Y0 + 252.0) * e, 22.0 * tx, Peso::Media, gris, Alineacion::Izquierda);
        f.escribir(&mut l, &recortar(f, &wifi, 360.0 * e, 28.0 * tx), x, (Y0 + 300.0) * e, 28.0 * tx, Peso::Seminegrita, blanco, Alineacion::Izquierda);
        f.escribir(&mut l, "Memoria", x, (Y0 + 362.0) * e, 22.0 * tx, Peso::Media, gris, Alineacion::Izquierda);
        f.escribir(&mut l, &format!("{usada} / {total} MB"), x, (Y0 + 410.0) * e, 28.0 * tx, Peso::Seminegrita, blanco, Alineacion::Izquierda);

        // Fondos de los deslizadores (el relleno se pinta en cada fotograma)
        for (d, existe) in [(Deslizador::Brillo, self.paneles.estado.brillo.is_some()), (Deslizador::Volumen, self.paneles.estado.volumen.is_some())] {
            if existe {
                let c = self.caja_deslizador(d);
                dibujo::rellenar_redondeado(&mut l, c.x, c.y, c.w, c.h, 54.0 * e, fondo);
                dibujo::borde_redondeado(&mut l, c.x + 1.0, c.y + 1.0, c.w - 2.0, c.h - 2.0, 53.0 * e, 1.5, borde);
            }
        }
        f.escribir(&mut l, "Desliza hacia arriba para cerrar", self.ancho / 2.0, alto as f32 - 30.0 * e, 22.0 * tx, Peso::Media, [255, 255, 255, 120], Alineacion::Centro);
        l
    }

    fn pintar_cabecera_avisos(&self) -> Pixmap {
        let (e, tx) = (self.e, self.tx);
        let mut l = Pixmap::new(self.ancho as u32, (600.0 * e) as u32).unwrap();
        let f = &self.fuentes;
        let ahora = chrono::Local::now();
        let c = self.ancho / 2.0;
        f.escribir(&mut l, &sistema::fecha_larga(&ahora), c, 200.0 * e, 26.0 * tx, Peso::Seminegrita, [255, 255, 255, 230], Alineacion::Centro);
        f.escribir(&mut l, &ahora.format("%H:%M").to_string(), c, 400.0 * e, 190.0 * e, Peso::Ligera, [255, 255, 255, 255], Alineacion::Centro);
        if self.paneles.avisos.is_empty() {
            f.escribir(&mut l, "Sin notificaciones", c, 560.0 * e, 28.0 * tx, Peso::Media, [255, 255, 255, 150], Alineacion::Centro);
        } else {
            f.escribir(&mut l, "Notificaciones", 84.0 * e, 556.0 * e, 28.0 * tx, Peso::Seminegrita, [255, 255, 255, 255], Alineacion::Izquierda);
            let b = self.caja_borrar();
            dibujo::rellenar_redondeado(&mut l, b.x, b.y, b.w, b.h, b.h / 2.0, color(255, 255, 255, 40));
            f.escribir(&mut l, "Borrar", b.x + b.w / 2.0, b.y + b.h / 2.0 + 9.0 * tx, 24.0 * tx, Peso::Seminegrita, [255, 255, 255, 255], Alineacion::Centro);
        }
        l
    }

    fn pintar_tarjeta(&self, k: usize) -> Pixmap {
        let (e, tx) = (self.e, self.tx);
        let a = &self.paneles.avisos[k];
        let c = self.caja_tarjeta(0);
        let mut l = Pixmap::new(c.w as u32, c.h as u32).unwrap();
        dibujo::rellenar_redondeado(&mut l, 0.0, 0.0, c.w, c.h, 42.0 * e, color(44, 44, 58, 245));
        dibujo::borde_redondeado(&mut l, 1.0, 1.0, c.w - 2.0, c.h - 2.0, 41.0 * e, 1.5, color(255, 255, 255, 36));
        let f = &self.fuentes;
        let lado = (84.0 * e) as u32;
        let icono = match a.icono {
            Some(i) => Escena::pintar_icono(f, &APPS[i], lado),
            None => dibujo::svg(crate::escena::LOGO_SVG, lado, lado),
        };
        l.draw_pixmap((36.0 * e) as i32, (40.0 * e) as i32, icono.as_ref(), &PixmapPaint::default(), Tf::identity(), None);
        let x = 150.0 * e;
        let ancho_texto = c.w - x - 40.0 * e;
        let y1 = 40.0 * e + 26.0 * tx;
        let app = a.icono.map(|i| APPS[i].nombre.to_uppercase()).unwrap_or_else(|| "BRISA".into());
        f.escribir(&mut l, &app, x, y1, 20.0 * tx, Peso::Seminegrita, [255, 255, 255, 140], Alineacion::Izquierda);
        f.escribir(&mut l, &a.hora, c.w - 40.0 * e, y1, 20.0 * tx, Peso::Media, [255, 255, 255, 140], Alineacion::Derecha);
        let y2 = y1 + 14.0 * e + 32.0 * tx;
        f.escribir(&mut l, &recortar(f, &a.titulo, ancho_texto, 28.0 * tx), x, y2, 28.0 * tx, Peso::Seminegrita, [255, 255, 255, 255], Alineacion::Izquierda);
        let y3 = y2 + 10.0 * e + 28.0 * tx;
        f.escribir(&mut l, &recortar(f, &a.cuerpo, ancho_texto, 25.0 * tx), x, y3, 25.0 * tx, Peso::Media, [255, 255, 255, 200], Alineacion::Izquierda);
        l
    }

    fn caja_banner(&self, m: f32) -> Caja {
        let c = self.caja_tarjeta(0);
        Caja { y: 36.0 * self.e - (1.0 - m) * (c.h + 80.0 * self.e), ..c }
    }

    // ---------- pintado por fotograma ----------

    pub(crate) fn dibujar_paneles(&self, frame: &mut GlesFrame<'_, '_>) -> Result<(), GlesError> {
        let todo = Rectangle::<i32, Physical>::from_size((self.ancho as i32, self.alto as i32).into());
        let p = &self.paneles;
        if let Some(cual) = p.cual {
            let v = p.m.valor.clamp(0.0, 1.0);
            frame.draw_solid(todo, &[todo], Color32F::new(0.01, 0.01, 0.03, 0.9 * v))?;
            // Baja desde arriba y crece un poco desde la esquina de su lado.
            let desplaza = -(1.0 - p.m.valor.min(1.2)) * 160.0 * self.e + (p.m.valor - 1.0).max(0.0) * 120.0 * self.e;
            let s = 0.94 + 0.06 * v;
            let ox = if cual == CualPanel::Control { self.ancho } else { 0.0 };
            let colocar = |c: Caja| -> Caja { Caja { y: c.y + desplaza, ..c }.escalar(s, ox, 0.0) };
            match cual {
                CualPanel::Control => {
                    if let Some(t) = &p.tex_control {
                        let c = Caja { x: 0.0, y: 0.0, w: t.size().w as f32, h: t.size().h as f32 };
                        pintar(frame, todo, t, colocar(c), v, None)?;
                    }
                    // Relleno de los deslizadores (de abajo arriba) y su icono
                    for (d, valor, icono) in [
                        (Deslizador::Brillo, p.estado.brillo, &p.tex_icono_brillo),
                        (Deslizador::Volumen, p.estado.volumen, &p.tex_icono_volumen),
                    ] {
                        let (Some(valor), Some(relleno)) = (valor, &p.tex_relleno) else { continue };
                        let c = self.caja_deslizador(d);
                        let hr = (c.h * valor).max(1.0);
                        let src = (c.h - hr, hr);
                        pintar(frame, todo, relleno, colocar(Caja { y: c.y + c.h - hr, h: hr, ..c }), v, Some(src))?;
                        if let Some(i) = icono {
                            let (w, h) = (i.size().w as f32, i.size().h as f32);
                            pintar(frame, todo, i, colocar(Caja { x: c.x + (c.w - w) / 2.0, y: c.y + c.h - h - 40.0 * self.e, w, h }), v, None)?;
                        }
                    }
                }
                CualPanel::Avisos => {
                    if let Some(t) = &p.tex_cabecera {
                        let c = Caja { x: 0.0, y: 0.0, w: t.size().w as f32, h: t.size().h as f32 };
                        pintar(frame, todo, t, colocar(c), v, None)?;
                    }
                    for k in 0..self.tarjetas_visibles() {
                        let a = &p.avisos[k];
                        if let Some(t) = &a.tex {
                            let c = self.caja_tarjeta(k);
                            let alfa = v * (1.0 - (a.dx.valor.abs() / self.ancho).min(1.0));
                            pintar(frame, todo, t, colocar(Caja { x: c.x + a.dx.valor, ..c }), alfa, None)?;
                        }
                    }
                }
            }
        }
        if let Some(b) = &p.banner {
            if let Some(t) = p.avisos.iter().find(|a| a.id == b.id).and_then(|a| a.tex.as_ref()) {
                pintar(frame, todo, t, self.caja_banner(b.m.valor), b.m.valor.clamp(0.0, 1.0), None)?;
            }
        }
        Ok(())
    }
}

/// Pinta una textura (o una franja vertical suya: `src_y` = (desde, alto)).
fn pintar(frame: &mut GlesFrame<'_, '_>, todo: Rectangle<i32, Physical>, tex: &GlesTexture, c: Caja, alfa: f32, src_y: Option<(f32, f32)>) -> Result<(), GlesError> {
    if alfa <= 0.003 || c.w < 1.0 || c.h < 1.0 {
        return Ok(());
    }
    let (w, h) = (tex.size().w as f64, tex.size().h as f64);
    let src = match src_y {
        Some((y, alto)) => Rectangle::<f64, CoordBuffer>::new((0.0, y as f64).into(), (w, alto as f64).into()),
        None => Rectangle::<f64, CoordBuffer>::from_size((w, h).into()),
    };
    let dst = Rectangle::<i32, Physical>::new((c.x.round() as i32, c.y.round() as i32).into(), (c.w.round() as i32, c.h.round() as i32).into());
    Frame::render_texture_from_to(frame, tex, src, dst, &[todo], &[], Transform::Normal, alfa.min(1.0))
}

/// Recorta un texto con «…» para que quepa en `ancho`.
fn recortar(f: &dibujo::Fuentes, texto: &str, ancho: f32, tam: f32) -> String {
    if f.medir(texto, tam, Peso::Media) <= ancho {
        return texto.to_string();
    }
    let mut s: String = texto.to_string();
    while !s.is_empty() && f.medir(&format!("{s}…"), tam, Peso::Media) > ancho {
        s.pop();
    }
    format!("{}…", s.trim_end())
}

fn nombre(b: Boton) -> &'static str {
    match b {
        Boton::Avion => "Avión",
        Boton::Wifi => "Wi-Fi",
        Boton::Bluetooth => "Bluetooth",
        Boton::Linterna => "Linterna",
        Boton::NoMolestar => "No molestar",
        Boton::Ajustes => "Ajustes",
        Boton::Apagar => "Apagar",
    }
}

fn glifo(b: Boton) -> &'static str {
    match b {
        Boton::Avion => r##"<path d="M21 16v-2l-8-5V3.5a1.5 1.5 0 0 0-3 0V9l-8 5v2l8-2.5V19l-2 1.5V22l3.5-1 3.5 1v-1.5L13 19v-5.5z"/>"##,
        Boton::Wifi => r##"<path d="M2 9a15 15 0 0 1 20 0"/><path d="M5.5 12.5a10 10 0 0 1 13 0"/><path d="M9 16a5 5 0 0 1 6 0"/><circle cx="12" cy="19.5" r="0.8"/>"##,
        Boton::Bluetooth => r##"<path d="M7 7l10 10-5 4V3l5 4L7 17"/>"##,
        Boton::Linterna => r##"<path d="M8 2h8l-1 6H9z"/><path d="M9 9h6v12H9z"/><path d="M12 13v2"/>"##,
        Boton::NoMolestar => r##"<path d="M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z"/>"##,
        Boton::Ajustes => r##"<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1l2.1-2.1M17 7l2.1-2.1"/>"##,
        Boton::Apagar => r##"<path d="M12 3v8"/><path d="M6.3 6.8a8 8 0 1 0 11.4 0"/>"##,
    }
}

const SVG_BRILLO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g stroke="#6e6e78" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="4" fill="#6e6e78"/><path d="M12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5L19 19M5 19l1.5-1.5M17.5 6.5L19 5"/></g></svg>"##;
const SVG_VOLUMEN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 9h4l5-4v14l-5-4H4z" fill="#6e6e78"/><path d="M16 8.5a5 5 0 0 1 0 7" stroke="#6e6e78" stroke-width="2" fill="none" stroke-linecap="round"/></svg>"##;
