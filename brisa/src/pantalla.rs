//! Encendido y apagado de la pantalla mediante la retroiluminación
//! (/sys/class/backlight). El instalador da permiso de escritura al grupo
//! `video`, así que no hace falta ser root.

use std::fs;
use std::path::PathBuf;

use tracing::warn;

pub struct Pantalla {
    ruta: Option<PathBuf>,
    brillo_guardado: u32,
    encendida: bool,
}

impl Pantalla {
    pub fn new() -> Self {
        let ruta = fs::read_dir("/sys/class/backlight")
            .ok()
            .and_then(|mut d| d.next())
            .and_then(|e| e.ok())
            .map(|e| e.path());
        let brillo = ruta.as_ref().and_then(|r| leer(r, "brightness")).unwrap_or(0);
        Pantalla { ruta, brillo_guardado: brillo.max(1), encendida: true }
    }

    pub fn encendida(&self) -> bool {
        self.encendida
    }

    pub fn apagar(&mut self) {
        if !self.encendida {
            return;
        }
        if let Some(r) = &self.ruta {
            if let Some(b) = leer(r, "brightness").filter(|b| *b > 0) {
                self.brillo_guardado = b;
            }
            escribir(r, "brightness", 0);
            escribir(r, "bl_power", 4); // FB_BLANK_POWERDOWN
        }
        self.encendida = false;
    }

    pub fn encender(&mut self) {
        if self.encendida {
            return;
        }
        if let Some(r) = &self.ruta {
            escribir(r, "bl_power", 0);
            escribir(r, "brightness", self.brillo_guardado);
        }
        self.encendida = true;
    }
}

fn leer(r: &PathBuf, f: &str) -> Option<u32> {
    fs::read_to_string(r.join(f)).ok().and_then(|s| s.trim().parse().ok())
}

fn escribir(r: &PathBuf, f: &str, v: u32) {
    if let Err(e) = fs::write(r.join(f), v.to_string()) {
        warn!("No se pudo escribir {}/{f}: {e} (¿falta `brisa --instalar`?)", r.display());
    }
}
