//! Arranque real en el móvil: pantalla por DRM/KMS, GPU por GBM + EGL (GLES)
//! y pantalla táctil por libinput. Solo se pinta cuando hay animación o un
//! toque; en reposo el proceso duerme (0 % de CPU).

use std::time::{Duration, Instant};

use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::allocator::Fourcc;
use smithay::backend::drm::{DrmDevice, DrmDeviceFd, DrmEvent, GbmBufferedSurface};
use smithay::backend::egl::{EGLContext, EGLDisplay};
use smithay::backend::input::{AbsolutePositionEvent, InputEvent, KeyState, KeyboardKeyEvent, TouchEvent};
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::{Bind, Frame, Renderer};
use smithay::backend::session::libseat::LibSeatSession;
use smithay::backend::session::{Event as EventoSesion, Session};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::EventLoop;
use smithay::reexports::drm::control::{connector, Device as _, ModeTypeFlags};
use smithay::reexports::input::Libinput;
use smithay::reexports::rustix::fs::OFlags;
use smithay::utils::{DeviceFd, Transform};
use tracing::{error, info, warn};

use crate::escena::Escena;

type Superficie = GbmBufferedSurface<GbmAllocator<DrmDeviceFd>, ()>;

struct Estado {
    escena: Escena,
    renderer: GlesRenderer,
    superficie: Superficie,
    drm: DrmDevice,
    tamaño: (i32, i32),
    pendiente: bool,
    animando: bool,
    activo: bool,
    ultimo: Instant,
}

impl Estado {
    fn pintar(&mut self) {
        if self.pendiente || !self.activo {
            return;
        }
        let ahora = Instant::now();
        let dt = (ahora - self.ultimo).as_secs_f32().min(1.0 / 20.0);
        self.ultimo = ahora;
        self.animando = self.escena.avanzar(dt);
        if let Err(e) = self.pintar_fotograma() {
            warn!("Error al pintar: {e}");
            self.superficie.reset_buffers();
        }
    }

    fn pintar_fotograma(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.escena.preparar(&mut self.renderer)?;
        let (mut dmabuf, _edad) = self.superficie.next_buffer()?;
        let sync = {
            let mut fb = self.renderer.bind(&mut dmabuf)?;
            let mut frame = self.renderer.render(&mut fb, self.tamaño.into(), Transform::Normal)?;
            self.escena.dibujar(&mut frame)?;
            frame.finish()?
        };
        self.superficie.queue_buffer(Some(sync), None, ())?;
        self.pendiente = true;
        Ok(())
    }

    /// Algo ha cambiado (toque, reloj): pintar en cuanto se pueda.
    fn despertar(&mut self) {
        if !self.animando && !self.pendiente {
            self.ultimo = Instant::now();
        }
        self.pintar();
    }
}

pub fn ejecutar() -> Result<(), Box<dyn std::error::Error>> {
    let mut bucle: EventLoop<Estado> = EventLoop::try_new()?;
    let manejador = bucle.handle();

    // Sesión: con LIBSEAT_BACKEND=noop abre los dispositivos directamente
    // (el usuario debe estar en los grupos video e input).
    let (mut sesion, aviso_sesion) = LibSeatSession::new()?;
    info!("Sesión en el asiento {}", sesion.seat());

    let ruta_gpu = smithay::backend::udev::primary_gpu(sesion.seat())
        .ok()
        .flatten()
        .unwrap_or_else(|| "/dev/dri/card0".into());
    info!("GPU: {}", ruta_gpu.display());
    let fd = sesion.open(&ruta_gpu, OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK)?;
    let fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (mut drm, aviso_drm) = DrmDevice::new(fd.clone(), true)?;
    let gbm = GbmDevice::new(fd.clone())?;
    let display = unsafe { EGLDisplay::new(gbm.clone())? };
    let contexto = EGLContext::new(&display)?;
    let formatos = contexto.dmabuf_render_formats().clone();
    let renderer = unsafe { GlesRenderer::new(contexto)? };

    // Primera pantalla conectada y su modo preferido.
    let recursos = drm.resource_handles()?;
    let conector = recursos
        .connectors()
        .iter()
        .filter_map(|c| drm.get_connector(*c, false).ok())
        .find(|c| c.state() == connector::State::Connected)
        .ok_or("no hay ninguna pantalla conectada")?;
    let modo = conector
        .modes()
        .iter()
        .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
        .or_else(|| conector.modes().first())
        .copied()
        .ok_or("la pantalla no tiene modos")?;
    let crtc = conector
        .encoders()
        .iter()
        .filter_map(|e| drm.get_encoder(*e).ok())
        .flat_map(|e| recursos.filter_crtcs(e.possible_crtcs()))
        .next()
        .ok_or("no hay CRTC disponible")?;
    let (w, h) = modo.size();
    info!("Pantalla {:?} {}x{} @ {} Hz", conector.interface(), w, h, modo.vrefresh());

    let superficie_drm = drm.create_surface(crtc, modo, &[conector.handle()])?;
    let asignador = GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT);
    let superficie = GbmBufferedSurface::new(superficie_drm, asignador, &[Fourcc::Xrgb8888, Fourcc::Argb8888], formatos)?;

    let mut renderer = renderer;
    let escena = Escena::new(&mut renderer, w as i32, h as i32)?;
    info!("Escena lista. Memoria: {:.1} MB", crate::sistema::memoria_propia());

    let mut estado = Estado {
        escena,
        renderer,
        superficie,
        drm,
        tamaño: (w as i32, h as i32),
        pendiente: false,
        animando: true,
        activo: true,
        ultimo: Instant::now(),
    };

    // Vblank: el fotograma ya está en pantalla.
    manejador.insert_source(aviso_drm, |evento, _, st| match evento {
        DrmEvent::VBlank(_) => {
            if let Err(e) = st.superficie.frame_submitted() {
                warn!("frame_submitted: {e}");
            }
            st.pendiente = false;
            if st.animando {
                st.pintar();
            }
        }
        DrmEvent::Error(e) => error!("DRM: {e}"),
    })?;

    // Pantalla táctil y botones.
    let mut libinput = Libinput::new_with_udev(LibinputSessionInterface::from(sesion.clone()));
    libinput
        .udev_assign_seat(&sesion.seat())
        .map_err(|_| "libinput no puede usar el asiento")?;
    let entrada = LibinputInputBackend::new(libinput.clone());
    manejador.insert_source(entrada, |evento, _, st| {
        let (w, h) = st.tamaño;
        match evento {
            InputEvent::TouchDown { event } => {
                let id = i32::from(event.slot()).max(0) as u32;
                st.escena.toque_inicio(id, event.x_transformed(w) as f32, event.y_transformed(h) as f32);
                st.despertar();
            }
            InputEvent::TouchMotion { event } => {
                let id = i32::from(event.slot()).max(0) as u32;
                st.escena.toque_mover(id, event.x_transformed(w) as f32, event.y_transformed(h) as f32);
                st.despertar();
            }
            InputEvent::TouchUp { event } => {
                let id = i32::from(event.slot()).max(0) as u32;
                st.escena.toque_fin(id);
                st.despertar();
            }
            InputEvent::TouchCancel { .. } => {
                st.escena.toque_cancelar();
                st.despertar();
            }
            InputEvent::Keyboard { event } => {
                // Botón de encendido: de momento, cerrar Brisa (volver a la consola).
                if event.key_code().raw() == 116 + 8 && event.state() == KeyState::Pressed {
                    info!("Botón de encendido: saliendo");
                    std::process::exit(0);
                }
            }
            _ => {}
        }
    })?;

    // Cambio de VT / suspensión de la sesión.
    let mut libinput_sesion = libinput.clone();
    manejador.insert_source(aviso_sesion, move |evento, _, st| match evento {
        EventoSesion::PauseSession => {
            info!("Sesión en pausa");
            libinput_sesion.suspend();
            st.drm.pause();
            st.activo = false;
        }
        EventoSesion::ActivateSession => {
            info!("Sesión activa de nuevo");
            if libinput_sesion.resume().is_err() {
                warn!("No se pudo reanudar libinput");
            }
            if let Err(e) = st.drm.activate(false) {
                warn!("No se pudo reactivar DRM: {e}");
            }
            st.superficie.reset_buffers();
            st.activo = true;
            st.pendiente = false;
            st.escena.marcar_sucio();
            st.despertar();
        }
    })?;

    // Reloj: repintar justo al cambiar de minuto.
    let hasta_minuto = || {
        let s = chrono::Timelike::second(&chrono::Local::now()) as u64;
        Duration::from_secs(60 - s.min(59)) + Duration::from_millis(50)
    };
    manejador.insert_source(Timer::from_duration(hasta_minuto()), move |_, _, st| {
        st.escena.marcar_sucio();
        st.despertar();
        TimeoutAction::ToDuration(hasta_minuto())
    })?;

    estado.pintar();
    info!("Brisa en marcha. Pulsa el botón de encendido (o Ctrl+C) para salir.");
    bucle.run(None, &mut estado, |_| {})?;
    Ok(())
}
