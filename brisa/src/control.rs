//! Controles reales del móvil para el centro de control. Cada función detecta
//! si el hardware existe; si no, el control no se muestra (nada de botones de
//! adorno). Permisos: el instalador da al grupo `video` escritura en el brillo,
//! en rfkill (Wi-Fi, Bluetooth, modo avión) y en los LED (linterna).

use std::fs;
use std::path::PathBuf;
use std::process::Command;

// ---------- radios (rfkill) ----------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Radio {
    Wifi,
    Bluetooth,
}

fn rfkill(tipo: &str) -> Vec<PathBuf> {
    fs::read_dir("/sys/class/rfkill")
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| fs::read_to_string(p.join("type")).is_ok_and(|t| t.trim() == tipo))
                .collect()
        })
        .unwrap_or_default()
}

fn nombre_rfkill(r: Radio) -> &'static str {
    match r {
        Radio::Wifi => "wlan",
        Radio::Bluetooth => "bluetooth",
    }
}

/// None si el móvil no tiene esa radio.
pub fn radio_activa(r: Radio) -> Option<bool> {
    let rutas = rfkill(nombre_rfkill(r));
    if rutas.is_empty() {
        return None;
    }
    Some(rutas.iter().any(|p| {
        let soft = fs::read_to_string(p.join("soft")).unwrap_or_default();
        let hard = fs::read_to_string(p.join("hard")).unwrap_or_default();
        soft.trim() == "0" && hard.trim() == "0"
    }))
}

/// Encender o apagar una radio. NetworkManager reacciona solo al cambio.
pub fn poner_radio(r: Radio, activa: bool) -> bool {
    let mut ok = false;
    for p in rfkill(nombre_rfkill(r)) {
        ok |= fs::write(p.join("soft"), if activa { "0" } else { "1" }).is_ok();
    }
    ok
}

/// Modo avión: todas las radios apagadas.
pub fn modo_avion() -> Option<bool> {
    let todas: Vec<PathBuf> = fs::read_dir("/sys/class/rfkill").map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    if todas.is_empty() {
        return None;
    }
    Some(todas.iter().all(|p| fs::read_to_string(p.join("soft")).is_ok_and(|s| s.trim() == "1")))
}

pub fn poner_modo_avion(activo: bool) -> bool {
    let mut ok = false;
    if let Ok(d) = fs::read_dir("/sys/class/rfkill") {
        for e in d.flatten() {
            ok |= fs::write(e.path().join("soft"), if activo { "1" } else { "0" }).is_ok();
        }
    }
    ok
}

/// Nombre de la red Wi-Fi a la que está conectado (si NetworkManager lo sabe).
pub fn red_wifi() -> Option<String> {
    let salida = Command::new("nmcli").args(["-t", "-f", "ACTIVE,SSID", "dev", "wifi"]).output().ok()?;
    String::from_utf8_lossy(&salida.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("yes:").or_else(|| l.strip_prefix("sí:")).map(|s| s.replace("\\:", ":")))
        .filter(|s| !s.is_empty())
}

// ---------- brillo ----------

fn retroiluminacion() -> Option<PathBuf> {
    fs::read_dir("/sys/class/backlight").ok()?.flatten().next().map(|e| e.path())
}

/// Brillo 0.0–1.0 (None si no hay control).
pub fn brillo() -> Option<f32> {
    let r = retroiluminacion()?;
    let max: f32 = fs::read_to_string(r.join("max_brightness")).ok()?.trim().parse().ok()?;
    let v: f32 = fs::read_to_string(r.join("brightness")).ok()?.trim().parse().ok()?;
    Some((v / max).clamp(0.0, 1.0))
}

pub fn poner_brillo(f: f32) -> bool {
    let Some(r) = retroiluminacion() else { return false };
    let Some(max) = fs::read_to_string(r.join("max_brightness")).ok().and_then(|s| s.trim().parse::<f32>().ok()) else {
        return false;
    };
    // Nunca a 0: la pantalla parecería apagada.
    let v = (f.clamp(0.0, 1.0) * max).round().max(max * 0.03).max(1.0) as u32;
    fs::write(r.join("brightness"), v.to_string()).is_ok()
}

// ---------- linterna (LED del flash) ----------

fn led_linterna() -> Option<PathBuf> {
    fs::read_dir("/sys/class/leds").ok()?.flatten().map(|e| e.path()).find(|p| {
        let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        n.contains("torch") || n.contains("flash")
    })
}

pub fn linterna() -> Option<bool> {
    let p = led_linterna()?;
    Some(fs::read_to_string(p.join("brightness")).ok()?.trim() != "0")
}

pub fn poner_linterna(encendida: bool) -> bool {
    let Some(p) = led_linterna() else { return false };
    let max = fs::read_to_string(p.join("max_brightness")).ok().and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(1);
    // Para la linterna, una intensidad media (el flash a tope se calienta).
    let v = if encendida { (max / 2).max(1) } else { 0 };
    fs::write(p.join("brightness"), v.to_string()).is_ok()
}

// ---------- volumen (ALSA con amixer) ----------

/// Primer control de volumen de reproducción que tenga el móvil.
fn control_volumen() -> Option<String> {
    let salida = Command::new("amixer").arg("scontrols").output().ok()?;
    let texto = String::from_utf8_lossy(&salida.stdout).to_string();
    let nombres: Vec<String> = texto
        .lines()
        .filter_map(|l| l.split('\'').nth(1).map(String::from))
        .collect();
    for preferido in ["Master", "Speaker", "Headphone", "PCM"] {
        if let Some(n) = nombres.iter().find(|n| n.as_str() == preferido) {
            return Some(n.clone());
        }
    }
    None
}

/// Volumen 0.0–1.0 (None si no hay audio).
pub fn volumen() -> Option<f32> {
    let control = control_volumen()?;
    let salida = Command::new("amixer").args(["get", &control]).output().ok()?;
    let texto = String::from_utf8_lossy(&salida.stdout).to_string();
    let pct = texto.split('[').find_map(|p| p.strip_suffix("%]").or_else(|| p.split("%]").next().filter(|_| p.contains("%]"))))?;
    pct.trim().parse::<f32>().ok().map(|v| v / 100.0)
}

pub fn poner_volumen(f: f32) -> bool {
    let Some(control) = control_volumen() else { return false };
    let pct = format!("{}%", (f.clamp(0.0, 1.0) * 100.0).round() as u32);
    Command::new("amixer").args(["-q", "sset", &control, &pct]).status().is_ok_and(|s| s.success())
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn lee_el_porcentaje_de_amixer() {
        let texto = "Simple mixer control 'Master',0\n  Front Left: Playback 40 [63%] [on]\n";
        let pct = texto.split('[').find_map(|p| p.strip_suffix("%]").or_else(|| p.split("%]").next().filter(|_| p.contains("%]"))));
        assert_eq!(pct, Some("63"));
    }
}
