//! brisa-logo: dibuja el logo Gema de Brisa en la pantalla (/dev/fb0) sin
//! ningún texto. Se instala en lugar de `pbsplash`, así que postmarketOS lo
//! lanza solo al arrancar (initramfs) y al apagar o reiniciar. Las opciones
//! que recibe (-s, -b, -m…) se ignoran a propósito: ni logo ni letras de
//! postmarketOS. El logo queda en el mismo sitio y tamaño que en Brisa, para
//! que el paso de uno a otro sea continuo. Se queda esperando hasta que lo
//! terminan (killall pbsplash); la imagen permanece en pantalla.
//!
//! Prueba sin pantalla: BRISA_LOGO_PRUEBA=salida.ppm brisa-logo [ancho alto]

use std::fs::OpenOptions;
use std::io::Write;
use std::os::fd::AsRawFd;

static LOGO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/logo.rgba"));
const LADO_LOGO: usize = 330; // en 1080 px de ancho

const FBIOGET_VSCREENINFO: libc::c_ulong = 0x4600;
const FBIOGET_FSCREENINFO: libc::c_ulong = 0x4602;
const FBIOPAN_DISPLAY: libc::c_ulong = 0x4606;
const FBIOBLANK: libc::c_ulong = 0x4611;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Campo {
    offset: u32,
    length: u32,
    msb_right: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct VarInfo {
    xres: u32,
    yres: u32,
    xres_virtual: u32,
    yres_virtual: u32,
    xoffset: u32,
    yoffset: u32,
    bits_per_pixel: u32,
    grayscale: u32,
    red: Campo,
    green: Campo,
    blue: Campo,
    transp: Campo,
    nonstd: u32,
    activate: u32,
    height: u32,
    width: u32,
    accel_flags: u32,
    pixclock: u32,
    left_margin: u32,
    right_margin: u32,
    upper_margin: u32,
    lower_margin: u32,
    hsync_len: u32,
    vsync_len: u32,
    sync: u32,
    vmode: u32,
    rotate: u32,
    colorspace: u32,
    reserved: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FixInfo {
    id: [u8; 16],
    smem_start: libc::c_ulong,
    smem_len: u32,
    tipo: u32,
    type_aux: u32,
    visual: u32,
    xpanstep: u16,
    ypanstep: u16,
    ywrapstep: u16,
    line_length: u32,
    mmio_start: libc::c_ulong,
    mmio_len: u32,
    accel: u32,
    capabilities: u16,
    reserved: [u16; 2],
}

/// Color del logo (premultiplicado, ya «sobre negro») en el punto (x, y) de
/// una pantalla de `ancho`×`alto`; negro fuera del logo.
fn color(x: usize, y: usize, ancho: usize, alto: usize) -> (u8, u8, u8) {
    let lado = LADO_LOGO * ancho / 1080;
    let cy = (0.44 * alto as f32).round() as usize;
    let (x0, y0) = ((ancho - lado) / 2, cy.saturating_sub(lado / 2));
    if x < x0 || y < y0 || x >= x0 + lado || y >= y0 + lado {
        return (0, 0, 0);
    }
    // Escalado al vecino más próximo si la pantalla no es de 1080 px.
    let (lx, ly) = ((x - x0) * LADO_LOGO / lado, (y - y0) * LADO_LOGO / lado);
    let i = (ly * LADO_LOGO + lx) * 4;
    (LOGO[i], LOGO[i + 1], LOGO[i + 2])
}

fn canal(v: u8, c: &Campo) -> u32 {
    if c.length == 0 {
        return 0;
    }
    ((v as u32) >> (8 - c.length.min(8))) << c.offset
}

fn prueba(ruta: &str, ancho: usize, alto: usize) -> std::io::Result<()> {
    let mut f = std::fs::File::create(ruta)?;
    write!(f, "P6\n{ancho} {alto}\n255\n")?;
    let mut fila = Vec::with_capacity(ancho * 3);
    for y in 0..alto {
        fila.clear();
        for x in 0..ancho {
            let (r, g, b) = color(x, y, ancho, alto);
            fila.extend([r, g, b]);
        }
        f.write_all(&fila)?;
    }
    Ok(())
}

fn dibujar() -> Result<(), String> {
    let fb = OpenOptions::new().read(true).write(true).open("/dev/fb0").map_err(|e| format!("/dev/fb0: {e}"))?;
    let fd = fb.as_raw_fd();
    let mut var = VarInfo::default();
    let mut fix: FixInfo = unsafe { std::mem::zeroed() };
    unsafe {
        if libc::ioctl(fd, FBIOGET_VSCREENINFO as _, &mut var) != 0 || libc::ioctl(fd, FBIOGET_FSCREENINFO as _, &mut fix) != 0 {
            return Err("no se pudo leer la información de la pantalla".into());
        }
        libc::ioctl(fd, FBIOBLANK as _, 0); // encender (FB_BLANK_UNBLANK)
    }
    let bpp = var.bits_per_pixel as usize;
    if bpp != 32 && bpp != 16 && bpp != 24 {
        return Err(format!("{bpp} bits por píxel no soportados"));
    }
    let (ancho, alto, linea) = (var.xres as usize, var.yres as usize, fix.line_length as usize);
    let tam = fix.smem_len as usize;
    let mem = unsafe { libc::mmap(std::ptr::null_mut(), tam, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd, 0) };
    if mem == libc::MAP_FAILED {
        return Err("no se pudo mapear la pantalla".into());
    }
    let pantalla = unsafe { std::slice::from_raw_parts_mut(mem as *mut u8, tam) };
    let bytes = bpp / 8;
    let mut fila = vec![0u8; ancho * bytes];
    for y in 0..alto {
        for x in 0..ancho {
            let (r, g, b) = color(x, y, ancho, alto);
            let mut v = canal(r, &var.red) | canal(g, &var.green) | canal(b, &var.blue);
            if var.transp.length > 0 {
                v |= ((1u32 << var.transp.length) - 1) << var.transp.offset;
            }
            fila[x * bytes..x * bytes + bytes].copy_from_slice(&v.to_le_bytes()[..bytes]);
        }
        let inicio = (var.yoffset as usize + y) * linea + var.xoffset as usize * bytes;
        if inicio + fila.len() <= pantalla.len() {
            pantalla[inicio..inicio + fila.len()].copy_from_slice(&fila);
        }
    }
    unsafe {
        libc::msync(mem, tam, libc::MS_SYNC);
        libc::ioctl(fd, FBIOPAN_DISPLAY as _, &var); // algunos drivers solo refrescan al «panear»
    }
    Ok(())
}

fn main() {
    if let Ok(ruta) = std::env::var("BRISA_LOGO_PRUEBA") {
        let a: Vec<usize> = std::env::args().skip(1).filter_map(|s| s.parse().ok()).collect();
        let (w, h) = (a.first().copied().unwrap_or(1080), a.get(1).copied().unwrap_or(1920));
        if let Err(e) = prueba(&ruta, w, h) {
            eprintln!("brisa-logo: {e}");
            std::process::exit(1);
        }
        return;
    }
    if let Err(e) = dibujar() {
        eprintln!("brisa-logo: {e}");
        std::process::exit(1);
    }
    // Como pbsplash: seguir vivo hasta que nos terminen (la imagen se queda).
    loop {
        unsafe { libc::pause() };
    }
}
