//! `doas ./brisa --instalar` deja Brisa lista para arrancar sola al encender:
//!
//! - copia el binario a /usr/local/bin/brisa
//! - instala las librerías necesarias (libinput, Mesa…)
//! - crea el servicio de OpenRC /etc/init.d/brisa (+ /etc/conf.d/brisa)
//! - da permiso al grupo `video` para cambiar el brillo (apagar la pantalla)
//! - permite al usuario apagar y reiniciar sin contraseña (solo esas dos órdenes)
//!
//! `doas brisa --desinstalar` lo deshace todo.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;


pub const BINARIO: &str = "/usr/local/bin/brisa";
const SERVICIO: &str = "/etc/init.d/brisa";
const CONFIG: &str = "/etc/conf.d/brisa";
const DOAS: &str = "/etc/doas.d/brisa.conf";
const UDEV: &str = "/etc/udev/rules.d/90-brisa-brillo.rules";
const PAQUETES: &[&str] = &["libinput", "eudev", "libseat", "mesa-gbm", "mesa-egl", "mesa-gles", "mesa-dri-gallium"];

type Resultado = Result<(), Box<dyn std::error::Error>>;

fn soy_root() -> bool {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("Uid:")).map(|l| l.split_whitespace().nth(2) == Some("0")))
        .unwrap_or(false)
}

/// Usuario que lanzó doas (o sudo); si no, «user», el de Nura por defecto.
fn usuario() -> String {
    std::env::var("DOAS_USER")
        .or_else(|_| std::env::var("SUDO_USER"))
        .ok()
        .filter(|u| !u.is_empty() && u != "root")
        .unwrap_or_else(|| "user".into())
}

fn gid_de(grupo: &str) -> Option<u32> {
    fs::read_to_string("/etc/group").ok()?.lines().find_map(|l| {
        let c: Vec<&str> = l.split(':').collect();
        (c.first() == Some(&grupo)).then(|| c.get(2)?.parse().ok()).flatten()
    })
}

fn escribir(ruta: &str, contenido: &str, modo: u32) -> Resultado {
    if let Some(dir) = Path::new(ruta).parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(ruta, contenido)?;
    fs::set_permissions(ruta, fs::Permissions::from_mode(modo))?;
    println!("  escrito {ruta}");
    Ok(())
}

fn ejecutar(orden: &str, args: &[&str]) -> bool {
    println!("  $ {orden} {}", args.join(" "));
    Command::new(orden).args(args).status().map(|s| s.success()).unwrap_or(false)
}

fn servicio(usuario: &str) -> String {
    format!(
        r#"#!/sbin/openrc-run
# Creado por `brisa --instalar`. Configuración en /etc/conf.d/brisa
name="Brisa"
description="Interfaz táctil Brisa"
supervisor=supervise-daemon
command="{BINARIO}"
command_user="${{BRISA_USUARIO:-{usuario}}}"
output_log="/var/log/brisa.log"
error_log="/var/log/brisa.log"
respawn_delay=2
respawn_max=5
respawn_period=60
supervise_daemon_args="--env LIBSEAT_BACKEND=noop --env BRISA_TEXTO=${{BRISA_TEXTO:-1.2}} --env BRISA_APAGADO=${{BRISA_APAGADO:-30}}"

depend() {{
	need localmount
	after udev eudev seatd networkmanager local
}}

start_pre() {{
	checkpath -f -o "$command_user" -m 0644 /var/log/brisa.log
}}
"#
    )
}

pub fn instalar() -> Resultado {
    if !soy_root() {
        return Err("hay que ejecutarlo como root: doas ./brisa --instalar".into());
    }
    let usuario = usuario();
    println!("Instalando Brisa para el usuario «{usuario}»…\n");

    println!("1/6 Librerías");
    if !ejecutar("apk", &[&["add", "--quiet"][..], PAQUETES].concat()) {
        println!("  (aviso) apk no pudo instalar algo; si ya estaban instaladas, no pasa nada");
    }

    println!("2/6 Binario");
    let actual = std::env::current_exe()?;
    if actual != Path::new(BINARIO) {
        fs::create_dir_all("/usr/local/bin")?;
        let temporal = format!("{BINARIO}.nuevo");
        fs::copy(&actual, &temporal)?;
        fs::set_permissions(&temporal, fs::Permissions::from_mode(0o755))?;
        fs::rename(&temporal, BINARIO)?; // sustituye aunque esté en uso
        println!("  copiado a {BINARIO}");
    }

    println!("3/6 Grupos video e input");
    for g in ["video", "input"] {
        ejecutar("addgroup", &[&usuario, g]);
    }

    println!("4/6 Permiso para apagar la pantalla (brillo)");
    escribir(
        UDEV,
        "# Creado por `brisa --instalar`: el grupo video puede cambiar el brillo\n\
         SUBSYSTEM==\"backlight\", ACTION==\"add\", RUN+=\"/bin/chgrp video /sys%p/brightness /sys%p/bl_power\", RUN+=\"/bin/chmod g+w /sys%p/brightness /sys%p/bl_power\"\n",
        0o644,
    )?;
    if let (Some(gid), Ok(dir)) = (gid_de("video"), fs::read_dir("/sys/class/backlight")) {
        for e in dir.flatten() {
            for f in ["brightness", "bl_power"] {
                let p = e.path().join(f);
                if std::os::unix::fs::chown(&p, None, Some(gid)).is_ok() {
                    if let Ok(m) = fs::metadata(&p) {
                        let _ = fs::set_permissions(&p, fs::Permissions::from_mode(m.permissions().mode() | 0o020));
                    }
                }
            }
        }
        println!("  aplicado ya a /sys/class/backlight");
    }

    println!("5/6 Apagar y reiniciar sin contraseña (solo esas dos órdenes)");
    escribir(
        DOAS,
        &format!(
            "# Creado por `brisa --instalar`: solo apagar y reiniciar\npermit nopass {usuario} as root cmd {BINARIO} args --sistema apagar\npermit nopass {usuario} as root cmd {BINARIO} args --sistema reiniciar\n"
        ),
        0o600,
    )?;

    println!("6/6 Arranque automático");
    if !Path::new(CONFIG).exists() {
        escribir(
            CONFIG,
            &format!(
                "# Configuración de Brisa\n# Usuario que ejecuta la interfaz\nBRISA_USUARIO=\"{usuario}\"\n# Tamaño del texto (0.7 a 2.0)\nBRISA_TEXTO=\"1.2\"\n# Segundos sin uso antes de apagar la pantalla\nBRISA_APAGADO=\"30\"\n"
            ),
            0o644,
        )?;
    } else {
        println!("  {CONFIG} ya existe: se conserva");
    }
    escribir(SERVICIO, &servicio(&usuario), 0o755)?;
    ejecutar("rc-update", &["add", "brisa", "default"]);

    println!("\nListo. Brisa arrancará sola al encender el móvil.");
    println!("Para arrancarla ahora sin reiniciar:  doas rc-service brisa start");
    println!("Registro:                             /var/log/brisa.log");
    println!("Para quitarla:                        doas brisa --desinstalar");
    Ok(())
}

pub fn desinstalar() -> Resultado {
    if !soy_root() {
        return Err("hay que ejecutarlo como root: doas brisa --desinstalar".into());
    }
    ejecutar("rc-service", &["brisa", "stop"]);
    ejecutar("rc-update", &["del", "brisa", "default"]);
    for f in [SERVICIO, DOAS, UDEV, CONFIG, BINARIO] {
        if fs::remove_file(f).is_ok() {
            println!("  borrado {f}");
        }
    }
    println!("Brisa desinstalada. Al reiniciar verás la consola de siempre.");
    Ok(())
}

/// `doas brisa --sistema apagar|reiniciar`: apaga o reinicia pidiéndoselo al
/// init que esté en marcha (openrc-init o el init de busybox).
pub fn sistema(accion: &str) -> Resultado {
    if !soy_root() {
        return Err("hay que ejecutarlo como root".into());
    }
    let apagar = match accion {
        "apagar" => true,
        "reiniciar" => false,
        _ => return Err("uso: brisa --sistema apagar|reiniciar".into()),
    };
    let init = fs::read_link("/proc/1/exe").map(|p| p.display().to_string()).unwrap_or_default();
    println!("init: {init}; acción: {accion}");
    // Guardar en disco todo lo pendiente antes de nada.
    let _ = Command::new("sync").status();
    let ok = if init.contains("openrc-init") && Path::new("/sbin/openrc-shutdown").exists() {
        let modo = if apagar { "-p" } else { "-r" };
        ejecutar("/sbin/openrc-shutdown", &[modo, "now"])
    } else if apagar {
        ejecutar("/sbin/poweroff", &[])
    } else {
        ejecutar("/sbin/reboot", &[])
    };
    if ok { Ok(()) } else { Err("el sistema no aceptó la orden".into()) }
}
