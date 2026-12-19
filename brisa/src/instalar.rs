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
const DEVICEINFO: &str = "/etc/deviceinfo";
const INITTAB: &str = "/etc/inittab";
const EXTLINUX: &str = "/boot/extlinux/extlinux.conf";
const BOOT_IMG: &str = "/boot/boot.img";
const PARTICION_BOOT: &str = "/dev/disk/by-partlabel/boot";
/// lk2nd ocupa el principio de la partición boot; el boot.img real va a 512 KiB.
const DESPLAZAMIENTO_LK2ND: usize = 512 * 1024;
const REGISTRO: &str = "/run/brisa.log";
/// Sin logo de postmarketOS, sin mensajes y la consola en tty2 (que no se ve).
const CMDLINE_BRISA: &str = "quiet loglevel=1 vt.global_cursor_default=0 console=tty2";
/// Parámetro que marca que el arranque ya es el de Brisa.
const SEÑAL_CMDLINE: &str = "vt.global_cursor_default=0";
/// brisa-logo (dibuja el Gema sin textos) va en lugar de pbsplash.
static BRISA_LOGO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/brisa-logo"));
const PBSPLASH: &str = "/usr/bin/pbsplash";
const PBSPLASH_ORIGINAL: &str = "/usr/bin/pbsplash.pmos";
const MARCA: &str = "#brisa# ";
const PAQUETES: &[&str] = &["libinput", "eudev", "libseat", "mesa-gbm", "mesa-egl", "mesa-gles", "mesa-dri-gallium", "alsa-utils"];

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
command_args="--arranque"
command_user="${{BRISA_USUARIO:-{usuario}}}"
output_log="{REGISTRO}"
error_log="{REGISTRO}"
respawn_delay=2
respawn_max=5
respawn_period=60
supervise_daemon_args="--env LIBSEAT_BACKEND=noop --env BRISA_TEXTO=${{BRISA_TEXTO:-1.2}} --env BRISA_APAGADO=${{BRISA_APAGADO:-30}}"

# Arranca en sysinit, en cuanto hay pantalla: la táctil llega después por udev.
depend() {{
	after devfs sysfs dmesg
}}

start_pre() {{
	checkpath -f -o "$command_user" -m 0644 {REGISTRO}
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
    for g in ["video", "input", "audio"] {
        ejecutar("addgroup", &[&usuario, g]);
    }

    println!("4/6 Permisos para el centro de control (brillo, Wi-Fi, Bluetooth, linterna)");
    escribir(
        UDEV,
        "# Creado por `brisa --instalar`: el grupo video controla brillo, radios y LED\n\
         SUBSYSTEM==\"backlight\", ACTION==\"add\", RUN+=\"/bin/chgrp video /sys%p/brightness /sys%p/bl_power\", RUN+=\"/bin/chmod g+w /sys%p/brightness /sys%p/bl_power\"\n\
         KERNEL==\"rfkill\", SUBSYSTEM==\"misc\", GROUP=\"video\", MODE=\"0664\"\n\
         SUBSYSTEM==\"leds\", ACTION==\"add\", RUN+=\"/bin/chgrp video /sys%p/brightness\", RUN+=\"/bin/chmod g+w /sys%p/brightness\"\n",
        0o644,
    )?;
    if let Some(gid) = gid_de("video") {
        for (clase, ficheros) in [("backlight", &["brightness", "bl_power"][..]), ("leds", &["brightness"][..])] {
            let Ok(dir) = fs::read_dir(format!("/sys/class/{clase}")) else { continue };
            for e in dir.flatten() {
                for f in ficheros {
                    let p = e.path().join(f);
                    if std::os::unix::fs::chown(&p, None, Some(gid)).is_ok() {
                        if let Ok(m) = fs::metadata(&p) {
                            let _ = fs::set_permissions(&p, fs::Permissions::from_mode(m.permissions().mode() | 0o020));
                        }
                    }
                }
            }
        }
        if std::os::unix::fs::chown("/dev/rfkill", None, Some(gid)).is_ok() {
            let _ = fs::set_permissions("/dev/rfkill", fs::Permissions::from_mode(0o664));
        }
        println!("  aplicado ya a /sys/class/backlight, leds y /dev/rfkill");
    }

    println!("5/6 Apagar y reiniciar sin contraseña (solo esas dos órdenes)");
    escribir(
        DOAS,
        &format!(
            "# Creado por `brisa --instalar`: solo apagar y reiniciar\npermit nopass {usuario} as root cmd {BINARIO} args --sistema apagar\npermit nopass {usuario} as root cmd {BINARIO} args --sistema reiniciar\n"
        ),
        0o600,
    )?;

    println!("6/7 Arranque sin logos ni textos de postmarketOS (Gema desde el principio)");
    poner_brisa_logo(true)?;
    arranque_silencioso(true)?;

    println!("7/7 Arranque automático (lo antes posible, con el logo y la barra de carga)");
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
    fs::create_dir_all("/var/lib/brisa")?;
    ejecutar("chown", &[&usuario, "/var/lib/brisa"]);
    for nivel in ["default", "boot"] {
        ejecutar("rc-update", &["del", "brisa", nivel]); // instalaciones anteriores
    }
    ejecutar("rc-update", &["add", "brisa", "sysinit"]);

    println!("\nListo. Brisa arrancará sola al encender el móvil.");
    println!("Reinicia el móvil para ver el arranque nuevo (o ya: doas rc-service brisa restart)");
    println!("Registro:                             {REGISTRO}");
    println!("Para quitarla:                        doas brisa --desinstalar");
    Ok(())
}

pub fn desinstalar() -> Resultado {
    if !soy_root() {
        return Err("hay que ejecutarlo como root: doas brisa --desinstalar".into());
    }
    ejecutar("rc-service", &["brisa", "stop"]);
    ejecutar("rc-update", &["del", "brisa", "default"]);
    for nivel in ["sysinit", "boot", "default"] {
        ejecutar("rc-update", &["del", "brisa", nivel]);
    }
    if let Err(e) = poner_brisa_logo(false) {
        println!("  (aviso) no se pudo restaurar pbsplash: {e}");
    }
    if let Err(e) = arranque_silencioso(false) {
        println!("  (aviso) no se pudo restaurar el arranque: {e}");
    }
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

/// Activa (o deshace) el arranque silencioso:
/// - /etc/deviceinfo: parámetros del kernel (sin pbsplash, sin mensajes)
/// - /etc/inittab: sin login en tty1 (la pantalla queda negra hasta Brisa)
/// - mkinitfs: regenera /boot (extlinux.conf) con los parámetros nuevos
fn arranque_silencioso(activar: bool) -> Resultado {
    let actual = fs::read_to_string(DEVICEINFO).unwrap_or_default();
    escribir(DEVICEINFO, &transformar_deviceinfo(&actual, activar), 0o644)?;


    // inittab: login de tty1 fuera (o de vuelta)
    let inittab = fs::read_to_string(INITTAB)?;
    escribir(INITTAB, &transformar_inittab(&inittab, activar), 0o644)?;

    ejecutar("kill", &["-HUP", "1"]); // busybox init relee inittab

    // Regenerar el arranque y comprobarlo
    if !ejecutar("mkinitfs", &[]) {
        return Err("mkinitfs falló: el arranque no se ha cambiado".into());
    }
    let ext = fs::read_to_string(EXTLINUX).unwrap_or_default();
    let ok = ext.contains(SEÑAL_CMDLINE) == activar;
    println!("  {EXTLINUX}: {}", if ok { "actualizado" } else { "¡NO se ha actualizado!" });
    if !ok {
        return Err("extlinux.conf no recoge los cambios".into());
    }
    actualizar_boot_lk2nd(activar)
}

/// lk2nd arranca el boot.img grabado a 512 KiB en la partición boot, no el de
/// /boot: hay que copiar ahí el que acaba de generar mkinitfs. Solo se hace si
/// todo está donde debe (lk2nd al principio y un boot.img a 512 KiB).
fn actualizar_boot_lk2nd(activar: bool) -> Resultado {
    use std::io::{Read, Seek, SeekFrom, Write};
    let nuevo = fs::read(BOOT_IMG)?;
    if nuevo.len() < 1024 || &nuevo[..8] != b"ANDROID!" {
        return Err(format!("{BOOT_IMG} no es un boot.img válido").into());
    }
    let cmdline = String::from_utf8_lossy(&nuevo[64..64 + 512]).to_string();
    if cmdline.contains(SEÑAL_CMDLINE) != activar {
        return Err(format!("{BOOT_IMG} no lleva los parámetros esperados: {}", cmdline.trim_end_matches('\0')).into());
    }
    let mut part = fs::OpenOptions::new().read(true).write(true).open(PARTICION_BOOT)?;
    let tamaño = part.seek(SeekFrom::End(0))? as usize;
    let mut cabeza = vec![0u8; DESPLAZAMIENTO_LK2ND + 8];
    part.seek(SeekFrom::Start(0))?;
    part.read_exact(&mut cabeza)?;
    let hay_lk2nd = &cabeza[..8] == b"ANDROID!" && cabeza[..DESPLAZAMIENTO_LK2ND].windows(5).any(|w| w == b"lk2nd");
    let hay_boot = &cabeza[DESPLAZAMIENTO_LK2ND..] == b"ANDROID!";
    if !hay_lk2nd || !hay_boot {
        println!("  partición boot: no parece lk2nd + boot.img; no se toca");
        return Ok(());
    }
    if DESPLAZAMIENTO_LK2ND + nuevo.len() > tamaño {
        return Err("el boot.img nuevo no cabe en la partición boot".into());
    }
    part.seek(SeekFrom::Start(DESPLAZAMIENTO_LK2ND as u64))?;
    part.write_all(&nuevo)?;
    part.sync_all()?;
    let mut leido = vec![0u8; nuevo.len()];
    part.seek(SeekFrom::Start(DESPLAZAMIENTO_LK2ND as u64))?;
    part.read_exact(&mut leido)?;
    if leido != nuevo {
        return Err("el boot.img escrito no coincide al leerlo".into());
    }
    println!("  partición boot (detrás de lk2nd): actualizada y comprobada");
    Ok(())
}

fn valor_append(linea: &str) -> String {
    linea
        .split_once('=')
        .map(|(_, v)| v.trim().trim_matches('"').to_string())
        .unwrap_or_default()
}

fn transformar_deviceinfo(actual: &str, activar: bool) -> String {
    // deviceinfo: quitar nuestras líneas y, si se activa, añadir la nuestra
    let mut lineas: Vec<String> = Vec::new();
    let mut previo = String::new();
    for l in actual.lines() {
        if l.ends_with(" # brisa") {
            continue;
        }
        if let Some(original) = l.strip_prefix(MARCA) {
            // Línea del usuario que comentamos al instalar: se recupera
            if activar {
                previo = valor_append(original);
                lineas.push(l.to_string());
            } else {
                lineas.push(original.to_string());
            }
            continue;
        }
        if activar && l.trim_start().starts_with("deviceinfo_kernel_cmdline_append=") {
            previo = valor_append(l);
            lineas.push(format!("{MARCA}{l}"));
            continue;
        }
        lineas.push(l.to_string());
    }
    if activar {
        let mut valor = previo.trim().to_string();
        for p in CMDLINE_BRISA.split_whitespace() {
            if !valor.split_whitespace().any(|v| v == p) {
                valor.push(' ');
                valor.push_str(p);
            }
        }
        lineas.push(format!("deviceinfo_kernel_cmdline_append=\" {}\" # brisa", valor.trim()));
    }
    lineas.join("\n") + "\n"
}

fn transformar_inittab(inittab: &str, activar: bool) -> String {
    let nuevo: Vec<String> = inittab
        .lines()
        .map(|l| {
            if activar && l.starts_with("tty1::") {
                format!("{MARCA}{l}")
            } else if !activar && l.starts_with(MARCA) {
                l.trim_start_matches(MARCA).to_string()
            } else {
                l.to_string()
            }
        })
        .collect();
    nuevo.join("\n") + "\n"
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const DI: &str = "# Override settings\n# deviceinfo_kernel_cmdline_append=\" PMOS_NOSPLASH\"\n";
    const DI_USUARIO: &str = "x=1\ndeviceinfo_kernel_cmdline_append=\" foo=bar\"\n";
    const TAB: &str = "::sysinit:/sbin/openrc sysinit\ntty1::respawn:/sbin/getty 38400 tty1\ntty2::respawn:/sbin/getty 38400 tty2\n";

    #[test]
    fn deviceinfo_ida_y_vuelta() {
        let a = transformar_deviceinfo(DI, true);
        assert!(a.contains(SEÑAL_CMDLINE) && !a.contains("pmos.nosplash") && a.ends_with("# brisa\n"), "{a}");
        assert_eq!(transformar_deviceinfo(&a, true), a, "reinstalar no duplica");
        assert_eq!(transformar_deviceinfo(&a, false), DI);
    }

    #[test]
    fn deviceinfo_respeta_lo_del_usuario() {
        let a = transformar_deviceinfo(DI_USUARIO, true);
        let nuestra = a.lines().find(|l| l.ends_with("# brisa")).unwrap();
        assert!(nuestra.contains("foo=bar") && nuestra.contains("console=tty2"), "{a}");
        assert_eq!(transformar_deviceinfo(&a, true), a);
        assert_eq!(transformar_deviceinfo(&a, false), DI_USUARIO);
    }

    #[test]
    fn inittab_ida_y_vuelta() {
        let a = transformar_inittab(TAB, true);
        assert!(a.contains("#brisa# tty1::") && a.contains("\ntty2::"), "{a}");
        assert_eq!(transformar_inittab(&a, true), a);
        assert_eq!(transformar_inittab(&a, false), TAB);
    }
}

/// Pone brisa-logo en lugar de pbsplash (guardando el original), o lo deshace.
/// postmarketOS lo lanza en el initramfs y al apagar: así solo se ve el Gema.
fn poner_brisa_logo(activar: bool) -> Resultado {
    if activar {
        if BRISA_LOGO.is_empty() {
            println!("  (aviso) esta compilación no incluye brisa-logo; se deja pbsplash");
            return Ok(());
        }
        if !Path::new(PBSPLASH_ORIGINAL).exists() && Path::new(PBSPLASH).exists() {
            fs::rename(PBSPLASH, PBSPLASH_ORIGINAL)?;
            println!("  pbsplash original guardado en {PBSPLASH_ORIGINAL}");
        }
        let temporal = format!("{PBSPLASH}.nuevo");
        fs::write(&temporal, BRISA_LOGO)?;
        fs::set_permissions(&temporal, fs::Permissions::from_mode(0o755))?;
        fs::rename(&temporal, PBSPLASH)?;
        println!("  {PBSPLASH} → brisa-logo (Gema sin textos)");
    } else if Path::new(PBSPLASH_ORIGINAL).exists() {
        fs::rename(PBSPLASH_ORIGINAL, PBSPLASH)?;
        println!("  pbsplash original restaurado");
    }
    Ok(())
}
