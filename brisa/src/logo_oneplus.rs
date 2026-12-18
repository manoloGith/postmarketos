//! Logo del bootloader del OnePlus One (partición LOGO, formato «SPLASH!!»).
//!
//! Formato (analizado a partir de la partición original):
//! - Cada imagen: cabecera de 512 bytes + datos. Cabecera: "SPLASH!!", y en
//!   0x20 ancho, 0x24 alto, 0x28 tamaño de los datos, 0x2c tipo (1 = RLE)
//!   (u32 little endian). La primera («1-logo.png», 1080×1919) lleva en 0x30
//!   la tabla de posiciones de todas (0x30 = ella misma, 0x34 = la 2.ª…);
//!   las demás imágenes no se tocan.
//! - Datos: los bytes R,G,B de la imagen, comprimidos en pares (valor, veces).
//!   Solo se agrupan bytes iguales seguidos, así que un color cuesta 6 bytes
//!   por píxel: por eso el logo del bootloader es el Gema en gris (R=G=B).
//!
//! `doas brisa --logo-oneplus` lo instala (guardando antes una copia) y
//! `doas brisa --logo-oneplus-restaurar` devuelve el original.

use std::fs;
use std::io::{Seek, SeekFrom, Write};

const PARTICION: &str = "/dev/disk/by-partlabel/LOGO";
const COPIA: &str = "/var/lib/brisa/logo-original.bin";
const CABECERA: usize = 512;
/// Mismo sitio y tamaño que el logo de la pantalla de carga de Brisa (1080×1920).
const LADO: u32 = 330;

type Resultado<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn u32_en(d: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]])
}

fn comprimir(rgb: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgb.len() / 50);
    let mut i = 0;
    while i < rgb.len() {
        let v = rgb[i];
        let mut n = 1;
        while i + n < rgb.len() && rgb[i + n] == v && n < 255 {
            n += 1;
        }
        out.push(v);
        out.push(n as u8);
        i += n;
    }
    out
}

fn descomprimir(datos: &[u8], tam: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(tam);
    for par in datos.chunks_exact(2) {
        out.extend(std::iter::repeat(par[0]).take(par[1] as usize));
    }
    out.truncate(tam);
    out
}

/// Imagen RGB del logo: el Gema en gris sobre negro.
fn imagen(ancho: u32, alto: u32) -> Vec<u8> {
    let logo = crate::dibujo::svg(crate::escena::LOGO_SVG, LADO, LADO);
    let mut rgb = vec![0u8; (ancho * alto * 3) as usize];
    let cy = (0.44 * 1920.0f32).round() as i32;
    let (x0, y0) = (((ancho - LADO) / 2) as i32, cy - LADO as i32 / 2);
    let px = logo.data(); // RGBA premultiplicado = ya «sobre negro»
    for y in 0..LADO as i32 {
        for x in 0..LADO as i32 {
            let (dx, dy) = (x0 + x, y0 + y);
            if dx < 0 || dy < 0 || dx >= ancho as i32 || dy >= alto as i32 {
                continue;
            }
            let s = ((y * LADO as i32 + x) * 4) as usize;
            let g = (0.30 * px[s] as f32 + 0.59 * px[s + 1] as f32 + 0.11 * px[s + 2] as f32).round() as u8;
            let d = ((dy * ancho as i32 + dx) * 3) as usize;
            rgb[d] = g;
            rgb[d + 1] = g;
            rgb[d + 2] = g;
        }
    }
    rgb
}

/// A partir de la partición original, devuelve la nueva con el logo cambiado.
pub fn generar(original: &[u8]) -> Resultado<Vec<u8>> {
    if original.len() < CABECERA || &original[..8] != b"SPLASH!!" {
        return Err("la partición no tiene el formato SPLASH!! esperado".into());
    }
    let nombre = &original[0xa0..0xaa];
    let (ancho, alto, tipo) = (u32_en(original, 0x20), u32_en(original, 0x24), u32_en(original, 0x2c));
    if nombre != b"1-logo.png" || tipo != 1 || ancho != 1080 || alto != 1919 {
        return Err(format!("primera imagen inesperada ({ancho}×{alto}, tipo {tipo})").into());
    }
    let siguiente = u32_en(original, 0x34) as usize; // posición de la 2.ª imagen
    if siguiente <= CABECERA || siguiente > original.len() || &original[siguiente..siguiente + 8] != b"SPLASH!!" {
        return Err("no encuentro la segunda imagen donde dice la tabla".into());
    }
    let datos = comprimir(&imagen(ancho, alto));
    let hueco = siguiente - CABECERA;
    if datos.len() > hueco {
        return Err(format!("el logo ocupa {} bytes y solo caben {hueco}", datos.len()).into());
    }
    let mut nueva = original.to_vec();
    nueva[0x28..0x2c].copy_from_slice(&(datos.len() as u32).to_le_bytes());
    nueva[CABECERA..CABECERA + datos.len()].copy_from_slice(&datos);
    nueva[CABECERA + datos.len()..siguiente].fill(0);

    // Comprobación: se descomprime y debe salir exactamente la imagen.
    let tam = (ancho * alto * 3) as usize;
    if descomprimir(&nueva[CABECERA..CABECERA + datos.len()], tam) != imagen(ancho, alto) {
        return Err("la comprobación del logo comprimido ha fallado".into());
    }
    if nueva[siguiente..] != original[siguiente..] {
        return Err("se habría tocado otra imagen".into());
    }
    println!("Logo Gema: {} de {hueco} bytes; el resto de la partición queda igual.", datos.len());
    Ok(nueva)
}

fn soy_root() -> bool {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("Uid:")).map(|l| l.split_whitespace().nth(2) == Some("0")))
        .unwrap_or(false)
}

fn escribir_particion(datos: &[u8], hasta: usize) -> Resultado {
    let mut f = fs::OpenOptions::new().write(true).open(PARTICION)?;
    f.seek(SeekFrom::Start(0))?;
    f.write_all(&datos[..hasta])?;
    f.sync_all()?;
    let leido = fs::read(PARTICION)?;
    if leido[..hasta] != datos[..hasta] {
        return Err("lo escrito no coincide al leerlo de nuevo".into());
    }
    Ok(())
}

pub fn instalar() -> Resultado {
    if !soy_root() {
        return Err("hay que ejecutarlo como root: doas brisa --logo-oneplus".into());
    }
    let actual = fs::read(PARTICION)?;
    fs::create_dir_all("/var/lib/brisa")?;
    let original = match fs::read(COPIA) {
        Ok(c) => c, // ya había copia: se parte siempre del original
        Err(_) => {
            fs::write(COPIA, &actual)?;
            println!("Copia de seguridad del logo original: {COPIA}");
            actual
        }
    };
    let nueva = generar(&original)?;
    let siguiente = u32_en(&original, 0x34) as usize;
    escribir_particion(&nueva, siguiente)?;
    println!("Listo: al encender verás el Gema en gris en lugar del logo de OnePlus.");
    println!("Para volver al original: doas brisa --logo-oneplus-restaurar");
    Ok(())
}

pub fn restaurar() -> Resultado {
    if !soy_root() {
        return Err("hay que ejecutarlo como root: doas brisa --logo-oneplus-restaurar".into());
    }
    let original = fs::read(COPIA).map_err(|_| format!("no hay copia en {COPIA}"))?;
    if &original[..8] != b"SPLASH!!" {
        return Err("la copia no parece una partición de logo".into());
    }
    let siguiente = u32_en(&original, 0x34) as usize;
    escribir_particion(&original, siguiente)?;
    println!("Logo original de OnePlus restaurado.");
    Ok(())
}

/// Prueba sin el móvil: `brisa --logo-oneplus-prueba original.bin nueva.bin`
pub fn prueba(entrada: &str, salida: &str) -> Resultado {
    let nueva = generar(&fs::read(entrada)?)?;
    fs::write(salida, nueva)?;
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn comprimir_y_descomprimir() {
        let datos: Vec<u8> = (0..2000u32).map(|i| if i % 700 < 300 { 0 } else { (i % 7) as u8 }).collect();
        assert_eq!(descomprimir(&comprimir(&datos), datos.len()), datos);
        assert!(comprimir(&[5u8; 600]).len() == 6); // 255 + 255 + 90
    }
}
