//! Progreso real del arranque: cuántos servicios de OpenRC (sysinit, boot y
//! default) ya están en marcha respecto al total.

use std::collections::HashSet;
use std::fs;

fn nombres(dir: &str) -> HashSet<String> {
    fs::read_dir(dir)
        .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default()
}

pub struct Progreso {
    /// 0.0 – 1.0
    pub fraccion: f32,
    pub terminado: bool,
}

pub fn progreso() -> Progreso {
    let mut total = HashSet::new();
    for nivel in ["sysinit", "boot", "default"] {
        total.extend(nombres(&format!("/etc/runlevels/{nivel}")));
    }
    let defecto = nombres("/etc/runlevels/default");
    // Un servicio cuenta como «hecho» si arrancó, falló o quedó inactivo.
    let mut hechos = nombres("/run/openrc/started");
    hechos.extend(nombres("/run/openrc/failed"));
    hechos.extend(nombres("/run/openrc/inactive"));
    let arrancando = nombres("/run/openrc/starting");

    let listos = total.iter().filter(|s| hechos.contains(*s)).count();
    let fraccion = if total.is_empty() { 1.0 } else { listos as f32 / total.len() as f32 };
    let terminado = !defecto.is_empty() && defecto.iter().all(|s| hechos.contains(s)) && arrancando.is_empty();
    Progreso { fraccion: fraccion.clamp(0.0, 1.0), terminado }
}
