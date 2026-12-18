//! Modo de prueba sin pantalla: dibuja la interfaz con EGL «surfaceless»
//! (en un PC sirve el render por software de Mesa), simula toques y guarda
//! los fotogramas como PNG. Sirve para revisar el diseño sin el móvil.

use std::path::Path;

use smithay::backend::allocator::Fourcc;
use smithay::backend::egl::{native::EGLSurfacelessDisplay, EGLContext, EGLDisplay};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::{Bind, ExportMem, Frame, Offscreen, Renderer};
use smithay::utils::{Rectangle, Transform};

use crate::escena::Escena;

enum Accion {
    MenuApagado,
    Bajar(f32, f32),
    Mover(f32, f32),
    Subir,
}

pub fn ejecutar(dir: &Path, ancho: i32, alto: i32, todas: bool, con_arranque: bool) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let display = unsafe { EGLDisplay::new(EGLSurfacelessDisplay)? };
    let contexto = EGLContext::new(&display)?;
    let mut r = unsafe { GlesRenderer::new(contexto)? };
    let mut escena = Escena::new(&mut r, ancho, alto)?;
    // Con --arranque: logo y barra durante ~3 s (progreso simulado) antes del guion.
    let desfase = if con_arranque { 3.6 } else { 0.0 };
    if con_arranque {
        escena.con_arranque();
    }
    let e = ancho as f32 / 1080.0;
    let (w, h) = (ancho as f32, alto as f32);

    // Guion de toques (segundos, acción). Coordenadas en el diseño de 1080×1920.
    let icono = |i: usize| -> (f32, f32) {
        let (c, f) = ((i % 4) as f32, (i / 4) as f32);
        ((72.0 + c * 252.0 + 90.0) * e, (510.0 + f * 285.0 + 90.0) * e)
    };
    let (ax, ay) = icono(7); // Ajustes
    let (nx, ny) = icono(0); // Notas
    let mut guion: Vec<(f32, Accion)> = vec![
        (2.6, Accion::Bajar(ax, ay)),
        (2.75, Accion::Subir),
    ];
    // Cerrar deslizando desde abajo, siguiendo el dedo
    let deslizar = |t0: f32, g: &mut Vec<(f32, Accion)>| {
        g.push((t0, Accion::Bajar(w / 2.0, h - 20.0 * e)));
        for k in 1..=10 {
            let p = k as f32 / 10.0;
            g.push((t0 + 0.03 * k as f32, Accion::Mover(w / 2.0, h - 20.0 * e - p * h * 0.32)));
        }
        g.push((t0 + 0.33, Accion::Subir));
    };
    deslizar(4.6, &mut guion);
    guion.push((6.2, Accion::Bajar(nx, ny)));
    guion.push((6.32, Accion::Subir));
    deslizar(7.9, &mut guion);
    // Pulsación larga del botón de encendido y «Apagar»
    guion.push((9.0, Accion::MenuApagado));
    guion.push((9.9, Accion::Bajar(w / 2.0 - 190.0 * e, h / 2.0 + 40.0 * e)));
    guion.push((10.0, Accion::Subir));

    let fps = 30.0;
    for (t, _) in guion.iter_mut() {
        *t += desfase;
    }
    let total = 11.2 + desfase;
    let clave: Vec<f32> = if con_arranque {
        vec![0.3, 1.2, 2.4, 3.2, 3.45, 3.7, 4.2, 5.6]
    } else {
        vec![0.4, 2.2, 2.9, 3.4, 4.75, 4.95, 5.4, 6.6, 8.1, 9.1, 9.6, 10.25, 11.0]
    };
    let n = (total * fps) as usize;
    let mut idx_guion = 0;
    let tamaño = (ancho, alto).into();
    let todo = Rectangle::from_size(tamaño);
    for f in 0..n {
        let t = f as f32 / fps;
        if con_arranque && t < desfase {
            // Servicios que van arrancando a saltos, y fin a los 2,8 s
            let p = ((t / 0.5).floor() * 0.5 / 2.8).min(1.0);
            escena.progreso_arranque(p, t >= 2.8);
        }
        while idx_guion < guion.len() && guion[idx_guion].0 <= t {
            match guion[idx_guion].1 {
                Accion::MenuApagado => escena.abrir_menu_apagado(),
                Accion::Bajar(x, y) => escena.toque_inicio(0, x, y),
                Accion::Mover(x, y) => escena.toque_mover(0, x, y),
                Accion::Subir => escena.toque_fin(0),
            }
            idx_guion += 1;
        }
        escena.avanzar(1.0 / fps);
        let guardar = todas || clave.iter().any(|c| (c - t).abs() < 0.5 / fps);
        if !guardar {
            continue;
        }
        escena.preparar(&mut r)?;
        let mut destino: smithay::backend::renderer::gles::GlesTexture = r.create_buffer(Fourcc::Abgr8888, (ancho, alto).into())?;
        let mut fb = r.bind(&mut destino)?;
        {
            let mut frame = r.render(&mut fb, tamaño, Transform::Normal)?;
            escena.dibujar(&mut frame)?;
            let sync = frame.finish()?;
            r.wait(&sync)?;
        }
        let mapa = r.copy_framebuffer(&fb, Rectangle::from_size((ancho, alto).into()), Fourcc::Abgr8888)?;
        let datos = r.map_texture(&mapa)?.to_vec();
        let _ = todo;
        let pix = tiny_skia::Pixmap::from_vec(datos, tiny_skia::IntSize::from_wh(ancho as u32, alto as u32).unwrap())
            .ok_or("tamaño de imagen")?;
        let nombre = if todas { format!("f{:04}.png", f) } else { format!("t{:.2}.png", t) };
        pix.save_png(dir.join(nombre))?;
    }
    println!("Memoria de este proceso al terminar: {:.1} MB", crate::sistema::memoria_propia());
    Ok(())
}
