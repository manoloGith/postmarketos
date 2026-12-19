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

/// Cambia el bloqueo de radios con /dev/rfkill: escribir en
/// /sys/class/rfkill/*/soft exige CAP_NET_ADMIN, pero /dev/rfkill solo pide
/// permiso de escritura en el archivo (el instalador se lo da al grupo video).
/// Evento rfkill v1: idx u32, tipo u8, operación u8, soft u8, hard u8.
fn rfkill_cambiar_todas(tipo: u8, bloquear: bool) -> bool {
    use std::io::Write;
    const CAMBIAR_TODAS: u8 = 3; // RFKILL_OP_CHANGE_ALL
    let evento = [0, 0, 0, 0, tipo, CAMBIAR_TODAS, bloquear as u8, 0];
    match fs::OpenOptions::new().write(true).open("/dev/rfkill").and_then(|mut f| f.write_all(&evento)) {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!("rfkill: {e} (¿falta `doas brisa --instalar`?)");
            false
        }
    }
}

/// Encender o apagar una radio. NetworkManager reacciona solo al cambio.
pub fn poner_radio(r: Radio, activa: bool) -> bool {
    let tipo = match r {
        Radio::Wifi => 1,      // RFKILL_TYPE_WLAN
        Radio::Bluetooth => 2, // RFKILL_TYPE_BLUETOOTH
    };
    rfkill_cambiar_todas(tipo, !activa)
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
    rfkill_cambiar_todas(0, activo) // RFKILL_TYPE_ALL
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

/// Pitido corto (880 Hz, 0,15 s) para oír el volumen elegido. Se genera aquí
/// y se reproduce con `aplay`, en segundo plano para no frenar la interfaz.
pub fn pitido() {
    std::thread::spawn(|| {
        use std::io::Write;
        let muestras = pitido_pcm(48_000);
        let hijo = Command::new("aplay")
            .args(["-q", "-t", "raw", "-f", "S16_LE", "-r", "48000", "-c", "1", "-"])
            .stdin(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn();
        if let Ok(mut h) = hijo {
            if let Some(mut entrada) = h.stdin.take() {
                let _ = entrada.write_all(&muestras);
            }
            let _ = h.wait();
        }
    });
}

/// PCM S16_LE mono: seno de 880 Hz con subida y bajada suaves (sin chasquido).
fn pitido_pcm(frecuencia: u32) -> Vec<u8> {
    let n = (frecuencia as f32 * 0.15) as usize;
    let rampa = (frecuencia as f32 * 0.012) as usize;
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let env = (i.min(n - 1 - i) as f32 / rampa as f32).min(1.0);
        let v = (2.0 * std::f32::consts::PI * 880.0 * i as f32 / frecuencia as f32).sin() * env * 0.6;
        out.extend_from_slice(&((v * i16::MAX as f32) as i16).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn lee_el_porcentaje_de_amixer() {
        let texto = "Simple mixer control 'Master',0\n  Front Left: Playback 40 [63%] [on]\n";
        let pct = texto.split('[').find_map(|p| p.strip_suffix("%]").or_else(|| p.split("%]").next().filter(|_| p.contains("%]"))));
        assert_eq!(pct, Some("63"));
    }

    #[test]
    fn el_pitido_empieza_y_acaba_en_silencio() {
        let pcm = super::pitido_pcm(48_000);
        assert_eq!(pcm.len(), 7200 * 2);
        assert_eq!(&pcm[..2], &[0, 0]);
        let ultimo = i16::from_le_bytes([pcm[pcm.len() - 2], pcm[pcm.len() - 1]]);
        assert!(ultimo.abs() < 400);
    }
}
