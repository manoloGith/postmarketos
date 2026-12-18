//! Progreso del arranque, al estilo de macOS: la barra avanza al ritmo de lo
//! que tardó el arranque anterior (Brisa lo mide y lo guarda), y el final lo
//! marca OpenRC al terminar de verdad su trabajo.

use std::fs;

/// Dónde se guarda la duración del último arranque (el instalador crea la carpeta).
const DURACION: &str = "/var/lib/brisa/arranque";
/// Primera vez, sin medida previa.
const DURACION_INICIAL: f32 = 15.0;

/// Segundos que tardó el último arranque (desde que aparece el logo).
pub fn duracion_esperada() -> f32 {
    fs::read_to_string(DURACION)
        .ok()
        .and_then(|s| s.trim().parse::<f32>().ok())
        .filter(|d| (2.0..120.0).contains(d))
        .unwrap_or(DURACION_INICIAL)
}

pub fn guardar_duracion(segundos: f32) {
    let _ = fs::write(DURACION, format!("{segundos:.1}\n"));
}

/// Fracción de la barra según el tiempo: llega al 92 % en el tiempo esperado
/// y, si tarda más, sigue avanzando muy despacio sin llegar al final.
pub fn fraccion_por_tiempo(t: f32, esperado: f32) -> f32 {
    if t < esperado {
        0.92 * (t / esperado)
    } else {
        0.92 + 0.06 * (1.0 - (-(t - esperado) / 8.0).exp())
    }
}

/// ¿Sigue OpenRC cambiando de nivel (sysinit, boot o default)?
fn openrc_trabajando() -> bool {
    let Ok(dir) = fs::read_dir("/proc") else { return false };
    dir.flatten().any(|e| {
        let Ok(cmd) = fs::read(e.path().join("cmdline")) else { return false };
        let partes: Vec<&[u8]> = cmd.split(|b| *b == 0).collect();
        let es_openrc = partes.first().is_some_and(|p| p.ends_with(b"openrc"));
        es_openrc && partes.iter().skip(1).any(|a| matches!(*a, b"sysinit" | b"boot" | b"default"))
    })
}

/// El arranque ha terminado cuando OpenRC ya está en el nivel `default`, no
/// queda ningún proceso `openrc` cambiando de nivel y no arranca ningún servicio.
pub fn terminado() -> bool {
    let nivel = fs::read_to_string("/run/openrc/softlevel").unwrap_or_default();
    let arrancando = fs::read_dir("/run/openrc/starting").map(|d| d.count()).unwrap_or(0);
    nivel.trim() == "default" && arrancando == 0 && !openrc_trabajando()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_barra_avanza_y_no_llega_al_final_sola() {
        assert_eq!(fraccion_por_tiempo(0.0, 10.0), 0.0);
        assert!((fraccion_por_tiempo(5.0, 10.0) - 0.46).abs() < 1e-4);
        assert!((fraccion_por_tiempo(10.0, 10.0) - 0.92).abs() < 1e-4);
        let tarde = fraccion_por_tiempo(60.0, 10.0);
        assert!(tarde > 0.97 && tarde < 0.98);
    }
}
