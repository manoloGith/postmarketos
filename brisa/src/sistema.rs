//! Lectura barata del estado del sistema desde /proc y /sys (sin procesos externos).

use std::fs;

pub struct Bateria {
    pub porcentaje: Option<u8>,
    pub cargando: bool,
}

pub fn bateria() -> Bateria {
    let mut b = Bateria { porcentaje: None, cargando: false };
    if let Ok(dir) = fs::read_dir("/sys/class/power_supply") {
        for e in dir.flatten() {
            let p = e.path();
            let tipo = fs::read_to_string(p.join("type")).unwrap_or_default();
            if tipo.trim() == "Battery" {
                b.porcentaje = porcentaje_bateria(&p);
                let estado = fs::read_to_string(p.join("status")).unwrap_or_default();
                b.cargando = estado.trim() == "Charging" || estado.trim() == "Full";
                break;
            }
        }
    }
    b
}

fn leer_num(p: &std::path::Path, f: &str) -> Option<f64> {
    fs::read_to_string(p.join(f)).ok()?.trim().parse::<f64>().ok()
}

/// Porcentaje de batería: `capacity` si el driver lo da; si no, por carga,
/// por energía o, en último caso, por voltaje (aproximado, Li-ion 3,4–4,35 V).
fn porcentaje_bateria(p: &std::path::Path) -> Option<u8> {
    if let Some(c) = leer_num(p, "capacity") {
        return Some(c.clamp(0.0, 100.0) as u8);
    }
    for (ahora, lleno) in [("charge_now", "charge_full"), ("charge_now", "charge_full_design"), ("energy_now", "energy_full"), ("energy_now", "energy_full_design")] {
        if let (Some(a), Some(l)) = (leer_num(p, ahora), leer_num(p, lleno)) {
            if l > 0.0 {
                return Some((a / l * 100.0).clamp(0.0, 100.0).round() as u8);
            }
        }
    }
    let v = leer_num(p, "voltage_now")? / 1_000_000.0; // µV → V
    let (min, max) = (
        leer_num(p, "voltage_min_design").map(|x| x / 1e6).unwrap_or(3.4),
        leer_num(p, "voltage_max_design").map(|x| x / 1e6).unwrap_or(4.35),
    );
    (v > 2.5).then(|| ((v - min) / (max - min) * 100.0).clamp(0.0, 100.0).round() as u8)
}

/// Calidad del enlace Wi-Fi (0-70 aprox.) si hay una interfaz inalámbrica asociada.
pub fn wifi() -> Option<f32> {
    let s = fs::read_to_string("/proc/net/wireless").ok()?;
    for linea in s.lines().skip(2) {
        let campos: Vec<&str> = linea.split_whitespace().collect();
        if campos.len() > 2 {
            return campos[2].trim_end_matches('.').parse::<f32>().ok();
        }
    }
    None
}

fn meminfo(clave: &str) -> Option<u64> {
    let s = fs::read_to_string("/proc/meminfo").ok()?;
    s.lines()
        .find(|l| l.starts_with(clave))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse().ok())
}

/// (usada, total) en MB
pub fn memoria() -> (u64, u64) {
    let total = meminfo("MemTotal:").unwrap_or(0) / 1024;
    let libre = meminfo("MemAvailable:").unwrap_or(0) / 1024;
    (total.saturating_sub(libre), total)
}

/// Memoria residente de este proceso, en MB con un decimal.
pub fn memoria_propia() -> f32 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse::<f32>().ok())
        })
        .map(|kb| kb / 1024.0)
        .unwrap_or(0.0)
}

pub fn kernel() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "?".into())
}

pub fn sistema_operativo() -> String {
    fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("PRETTY_NAME="))
                .map(|l| l.trim_start_matches("PRETTY_NAME=").trim_matches('"').to_string())
        })
        .unwrap_or_else(|| "Linux".into())
}

pub fn encendido() -> String {
    let seg = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()))
        .unwrap_or(0.0) as u64;
    let (h, m) = (seg / 3600, (seg % 3600) / 60);
    if h > 0 {
        format!("{h} h {m} min")
    } else {
        format!("{m} min")
    }
}

pub fn fecha_larga(ahora: &chrono::DateTime<chrono::Local>) -> String {
    use chrono::Datelike;
    const DIAS: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
    const MESES: [&str; 12] = [
        "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre",
        "noviembre", "diciembre",
    ];
    format!(
        "{}, {} de {}",
        DIAS[ahora.weekday().num_days_from_monday() as usize],
        ahora.day(),
        MESES[ahora.month0() as usize]
    )
}

/// ¿Hay un cargador o un cable USB dando corriente?
pub fn cargador_conectado() -> bool {
    let Ok(dir) = fs::read_dir("/sys/class/power_supply") else { return false };
    dir.flatten().any(|e| {
        let p = e.path();
        let tipo = fs::read_to_string(p.join("type")).unwrap_or_default();
        tipo.trim() != "Battery" && fs::read_to_string(p.join("online")).is_ok_and(|v| v.trim() == "1")
    })
}
