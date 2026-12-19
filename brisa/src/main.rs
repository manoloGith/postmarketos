//! Brisa: interfaz táctil ligera para el OnePlus One con Nura (postmarketOS).
//!
//! Uso en el móvil:   LIBSEAT_BACKEND=noop brisa
//! Instalar:          doas ./brisa --instalar   (arranque automático)
//! Prueba en un PC:   brisa --captura carpeta [--tam 1080x1920] [--todas]

mod arranque;
mod captura;
mod dibujo;
mod drm;
mod escena;
mod instalar;
mod logo_oneplus;
mod muelle;
mod paneles;
mod control;
mod pantalla;
mod sistema;

use tracing_subscriber::EnvFilter;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("brisa=info,smithay=warn")))
        .init();

    let args: Vec<String> = std::env::args().collect();
    let resultado = if let Some(i) = args.iter().position(|a| a == "--captura") {
        let dir = args.get(i + 1).cloned().unwrap_or_else(|| "capturas".into());
        let (mut w, mut h) = (1080, 1920);
        if let Some(j) = args.iter().position(|a| a == "--tam") {
            if let Some((a, b)) = args.get(j + 1).and_then(|s| s.split_once('x')) {
                w = a.parse().unwrap_or(w);
                h = b.parse().unwrap_or(h);
            }
        }
        let todas = args.iter().any(|a| a == "--todas");
        let con_arranque = args.iter().any(|a| a == "--arranque");
        let paneles = args.iter().any(|a| a == "--paneles");
        captura::ejecutar(std::path::Path::new(&dir), w, h, todas, con_arranque, paneles)
    } else if args.iter().any(|a| a == "--instalar") {
        instalar::instalar()
    } else if args.iter().any(|a| a == "--logo-oneplus") {
        logo_oneplus::instalar()
    } else if args.iter().any(|a| a == "--logo-oneplus-restaurar") {
        logo_oneplus::restaurar()
    } else if let Some(i) = args.iter().position(|a| a == "--logo-oneplus-prueba") {
        match (args.get(i + 1), args.get(i + 2)) {
            (Some(a), Some(b)) => logo_oneplus::prueba(a, b),
            _ => Err("uso: brisa --logo-oneplus-prueba original.bin nueva.bin".into()),
        }
    } else if let Some(i) = args.iter().position(|a| a == "--notificar") {
        match args.get(i + 1) {
            Some(t) => drm::enviar_aviso(t, args.get(i + 2).map(String::as_str).unwrap_or("")),
            None => Err("uso: brisa --notificar \"Título\" [\"Texto\"]".into()),
        }
    } else if let Some(i) = args.iter().position(|a| a == "--sistema") {
        instalar::sistema(args.get(i + 1).map(String::as_str).unwrap_or(""))
    } else if args.iter().any(|a| a == "--desinstalar") {
        instalar::desinstalar()
    } else if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("brisa {}", env!("CARGO_PKG_VERSION"));
        Ok(())
    } else {
        drm::ejecutar(args.iter().any(|a| a == "--arranque"))
    };
    if let Err(e) = resultado {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}
