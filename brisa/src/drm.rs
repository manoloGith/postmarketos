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
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{EventLoop, Interest, LoopHandle, Mode, PostAction};
use smithay::reexports::drm::control::{connector, Device as _, ModeTypeFlags};
use smithay::reexports::input::Libinput;
use smithay::reexports::rustix::fs::OFlags;
use smithay::utils::{DeviceFd, Transform};
use tracing::{error, info, warn};

use crate::escena::{AccionSistema, Escena};
use crate::pantalla::Pantalla;

/// Código evdev del botón de encendido (KEY_POWER) más el desplazamiento de xkb.
const BOTON_ENCENDIDO: u32 = 116 + 8;
/// Pulsación larga del botón de encendido.
const PULSACION_LARGA: Duration = Duration::from_millis(600);

/// Socket local por el que otros programas envían avisos (`brisa --notificar`).
pub const SOCKET_AVISOS: &str = "/tmp/brisa-avisos.sock";

/// `brisa --notificar "Título" "Texto"`: envía un aviso a Brisa.
pub fn enviar_aviso(titulo: &str, texto: &str) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    let mut s = std::os::unix::net::UnixStream::connect(SOCKET_AVISOS).map_err(|e| format!("Brisa no está en marcha ({e})"))?;
    s.write_all(format!("{titulo}\x1f{texto}").as_bytes())?;
    Ok(())
}

/// Estado anterior para generar avisos cuando algo cambia.
#[derive(Default)]
struct Vigilancia {
    bateria_baja: bool,
    cargando: Option<bool>,
    wifi: Option<bool>,
}

/// Segundos sin tocar la pantalla antes de apagarla (BRISA_APAGADO, por defecto 30).
fn apagado_tras() -> Duration {
    let s = std::env::var("BRISA_APAGADO").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(30);
    Duration::from_secs(s.clamp(5, 3600))
}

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
    pantalla: Pantalla,
    ultima_actividad: Instant,
    dedo_en_pantalla: bool,
    /// Pulsación del botón de encendido en curso: (número, inicio)
    boton: Option<(u64, Instant)>,
    pulsaciones: u64,
    menu_por_boton: bool,
    bucle: LoopHandle<'static, Estado>,
    vigilancia: Vigilancia,
}

impl Estado {
    fn pintar(&mut self) {
        if self.pendiente || !self.activo || !self.pantalla.encendida() {
            return;
        }
        let ahora = Instant::now();
        let dt = (ahora - self.ultimo).as_secs_f32().min(1.0 / 20.0);
        self.ultimo = ahora;
        self.animando = self.escena.avanzar(dt);
        if let Some(accion) = self.escena.tomar_accion() {
            if !ejecutar_accion(accion) {
                self.escena.accion_fallida();
            }
        }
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

    /// Nuevo aviso: banner y, si hace falta, encender la pantalla.
    fn aviso(&mut self, titulo: &str, texto: &str, icono: Option<usize>) {
        info!("Aviso: {titulo} — {texto}");
        if self.escena.nuevo_aviso(titulo, texto, icono) {
            self.encender_pantalla();
        }
        self.despertar();
    }

    /// Cada pocos segundos: avisos cuando cambian la batería, el cargador o el Wi-Fi.
    fn vigilar(&mut self) {
        let bat = crate::sistema::bateria();
        if let Some(p) = bat.porcentaje {
            let baja = p <= 15 && !bat.cargando;
            if baja && !self.vigilancia.bateria_baja {
                self.aviso("Batería baja", &format!("Queda un {p} %. Conecta el cargador."), None);
            }
            self.vigilancia.bateria_baja = baja;
        }
        if let Some(antes) = self.vigilancia.cargando.replace(bat.cargando) {
            if antes != bat.cargando {
                let texto = match bat.porcentaje {
                    Some(p) => format!("Batería al {p} %"),
                    None => String::new(),
                };
                self.aviso(if bat.cargando { "Cargando" } else { "Cargador desconectado" }, &texto, None);
            }
        }
        let wifi = crate::sistema::wifi().is_some();
        if let Some(antes) = self.vigilancia.wifi.replace(wifi) {
            if antes != wifi {
                if wifi {
                    let red = crate::control::red_wifi().unwrap_or_else(|| "la red Wi-Fi".into());
                    self.aviso("Wi-Fi conectado", &format!("Conectado a {red}"), None);
                } else {
                    self.aviso("Wi-Fi desconectado", "Sin conexión a ninguna red", None);
                }
            }
        }
    }

    fn apagar_pantalla(&mut self) {
        info!("Pantalla apagada");
        if self.escena.panel_abierto() {
            self.escena.cerrar_panel();
        }
        self.escena.toque_cancelar();
        self.escena.cerrar_menu_apagado();
        self.dedo_en_pantalla = false;
        self.pantalla.apagar();
        self.animando = false;
    }

    fn encender_pantalla(&mut self) {
        if self.pantalla.encendida() {
            return;
        }
        info!("Pantalla encendida");
        self.pantalla.encender();
        self.ultima_actividad = Instant::now();
        self.escena.marcar_sucio();
        self.despertar();
    }

    fn boton_pulsado(&mut self) {
        self.pulsaciones += 1;
        let numero = self.pulsaciones;
        self.boton = Some((numero, Instant::now()));
        self.menu_por_boton = false;
        // Si sigue pulsado al cumplirse el tiempo: ventana de apagado.
        let _ = self.bucle.insert_source(Timer::from_duration(PULSACION_LARGA), move |_, _, st| {
            if st.boton.map(|b| b.0) == Some(numero) {
                st.menu_por_boton = true;
                st.encender_pantalla();
                st.escena.abrir_menu_apagado();
                st.ultima_actividad = Instant::now();
                st.despertar();
            }
            TimeoutAction::Drop
        });
    }

    fn boton_soltado(&mut self) {
        let Some((_, inicio)) = self.boton.take() else { return };
        if self.menu_por_boton || inicio.elapsed() >= PULSACION_LARGA {
            return; // la pulsación larga ya abrió la ventana
        }
        if !self.pantalla.encendida() {
            self.encender_pantalla();
        } else if self.escena.menu_abierto() {
            self.escena.cerrar_menu_apagado();
            self.despertar();
        } else {
            self.apagar_pantalla();
        }
    }

    /// Algo ha cambiado (toque, reloj): pintar en cuanto se pueda.
    fn despertar(&mut self) {
        if !self.animando && !self.pendiente {
            self.ultimo = Instant::now();
        }
        self.pintar();
    }
}

pub fn ejecutar(con_arranque: bool) -> Result<(), Box<dyn std::error::Error>> {
    let mut bucle: EventLoop<'static, Estado> = EventLoop::try_new()?;
    let manejador = bucle.handle();

    // Sesión: con LIBSEAT_BACKEND=noop abre los dispositivos directamente
    // (el usuario debe estar en los grupos video e input).
    let (mut sesion, aviso_sesion) = LibSeatSession::new()?;
    let uptime = std::fs::read_to_string("/proc/uptime").unwrap_or_default();
    info!("Brisa {} empieza (segundos desde el encendido: {})", env!("CARGO_PKG_VERSION"), uptime.split_whitespace().next().unwrap_or("?"));
    info!("Sesión en el asiento {}", sesion.seat());

    // Tan pronto en el arranque, el driver de la pantalla puede no estar aún.
    let espera = Instant::now();
    while !std::path::Path::new("/dev/dri/card0").exists() && espera.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let ruta_gpu = smithay::backend::udev::primary_gpu(sesion.seat())
        .ok()
        .flatten()
        .unwrap_or_else(|| "/dev/dri/card0".into());
    info!("GPU: {}", ruta_gpu.display());
    // Al principio del arranque udev aún no ha dado permisos al grupo video.
    let fd = loop {
        match sesion.open(&ruta_gpu, OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK) {
            Ok(fd) => break fd,
            Err(e) if espera.elapsed() < Duration::from_secs(30) => {
                tracing::debug!("Pantalla aún no disponible ({e}); reintento");
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(e.into()),
        }
    };
    info!("Pantalla abierta a los {:.1} s de esperar", espera.elapsed().as_secs_f32());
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
    let mut escena = Escena::new(&mut renderer, w as i32, h as i32)?;
    if con_arranque {
        escena.con_arranque();
    }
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
        pantalla: Pantalla::new(),
        ultima_actividad: Instant::now(),
        dedo_en_pantalla: false,
        boton: None,
        pulsaciones: 0,
        menu_por_boton: false,
        bucle: manejador.clone(),
        vigilancia: Vigilancia::default(),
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
        let es_toque = matches!(
            evento,
            InputEvent::TouchDown { .. } | InputEvent::TouchMotion { .. } | InputEvent::TouchUp { .. } | InputEvent::TouchCancel { .. }
        );
        if es_toque {
            if !st.pantalla.encendida() {
                return; // con la pantalla apagada, la táctil no hace nada
            }
            st.ultima_actividad = Instant::now();
        }
        match evento {
            InputEvent::TouchDown { event } => {
                let id = i32::from(event.slot()).max(0) as u32;
                st.dedo_en_pantalla = true;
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
                st.dedo_en_pantalla = false;
                st.escena.toque_fin(id);
                st.despertar();
            }
            InputEvent::TouchCancel { .. } => {
                st.dedo_en_pantalla = false;
                st.escena.toque_cancelar();
                st.despertar();
            }
            InputEvent::Keyboard { event } => {
                // Corta: apagar/encender la pantalla. Larga: ventana de apagado.
                if event.key_code().raw() == BOTON_ENCENDIDO {
                    match event.state() {
                        KeyState::Pressed => st.boton_pulsado(),
                        KeyState::Released => st.boton_soltado(),
                    }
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

    // Apagar la pantalla tras un rato sin tocarla.
    let limite = apagado_tras();
    info!("La pantalla se apagará tras {} s sin uso", limite.as_secs());
    manejador.insert_source(Timer::from_duration(Duration::from_secs(5)), move |_, _, st| {
        st.vigilar();
        if st.pantalla.encendida()
            && !st.dedo_en_pantalla
            && !st.escena.menu_abierto()
            && st.ultima_actividad.elapsed() >= limite
        {
            st.apagar_pantalla();
        }
        TimeoutAction::ToDuration(Duration::from_secs(5))
    })?;

    // Barra de carga: seguir el arranque de OpenRC hasta que termine.
    if con_arranque {
        let inicio = Instant::now();
        let esperado = crate::arranque::duracion_esperada();
        info!("Arranque: se esperan {esperado:.1} s (medido en el anterior)");
        manejador.insert_source(Timer::from_duration(Duration::from_millis(100)), move |_, _, st| {
            let t = inicio.elapsed().as_secs_f32();
            let listo = crate::arranque::terminado();
            // Por si algo se queda colgado: como mucho 45 s de logo.
            let fin = listo || t > 45.0;
            st.escena.progreso_arranque(crate::arranque::fraccion_por_tiempo(t, esperado), fin);
            st.ultima_actividad = Instant::now();
            st.despertar();
            if fin {
                if listo {
                    crate::arranque::guardar_duracion(t);
                    info!("Arranque terminado en {t:.1} s");
                    let total = std::fs::read_to_string("/proc/uptime").ok().and_then(|s| s.split_whitespace().next()?.parse::<f32>().ok());
                    let texto = match total {
                        Some(u) => format!("Listo en {u:.1} s desde que pulsaste el botón"),
                        None => format!("Listo en {t:.1} s"),
                    };
                    st.aviso("Arranque completado", &texto, None);
                } else {
                    warn!("Arranque: tope de 45 s alcanzado sin que OpenRC terminara");
                }
                TimeoutAction::Drop
            } else {
                TimeoutAction::ToDuration(Duration::from_millis(100))
            }
        })?;
    }

    // Avisos de otros programas: brisa --notificar "Título" "Texto"
    let _ = std::fs::remove_file(SOCKET_AVISOS);
    match std::os::unix::net::UnixListener::bind(SOCKET_AVISOS) {
        Ok(oyente) => {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(SOCKET_AVISOS, std::fs::Permissions::from_mode(0o600));
            oyente.set_nonblocking(true)?;
            manejador.insert_source(Generic::new(oyente, Interest::READ, Mode::Level), |_, oyente, st| {
                use std::io::Read;
                while let Ok((mut c, _)) = oyente.accept() {
                    let _ = c.set_read_timeout(Some(Duration::from_millis(200)));
                    let mut buf = Vec::new();
                    let _ = c.by_ref().take(4096).read_to_end(&mut buf);
                    let texto = String::from_utf8_lossy(&buf).to_string();
                    let (titulo, cuerpo) = texto.split_once('\x1f').unwrap_or((texto.as_str(), ""));
                    if !titulo.trim().is_empty() {
                        st.aviso(titulo.trim(), cuerpo.trim(), None);
                    }
                }
                Ok(PostAction::Continue)
            })?;
            info!("Avisos: escuchando en {SOCKET_AVISOS}");
        }
        Err(e) => warn!("No se pudo crear {SOCKET_AVISOS}: {e}"),
    }

    estado.pintar();
    info!("Brisa en marcha. Botón de encendido: corto apaga la pantalla, largo abre el menú de apagado.");
    bucle.run(None, &mut estado, |_| {})?;
    Ok(())
}

/// Apagar o reiniciar con doas (el instalador permite solo estos dos comandos
/// sin contraseña). Devuelve false si no se pudo lanzar.
fn ejecutar_accion(accion: AccionSistema) -> bool {
    let orden = match accion {
        AccionSistema::Apagar => "apagar",
        AccionSistema::Reiniciar => "reiniciar",
    };
    let binario = crate::instalar::BINARIO;
    info!("{accion:?}: doas -n {binario} --sistema {orden} (cargador conectado: {})", crate::sistema::cargador_conectado());
    match std::process::Command::new("doas").args(["-n", binario, "--sistema", orden]).status() {
        Ok(s) if s.success() => true,
        Ok(s) => {
            warn!("{orden} terminó con {s}. ¿Falta `doas brisa --instalar`?");
            false
        }
        Err(e) => {
            warn!("No se pudo ejecutar doas: {e}");
            false
        }
    }
}
