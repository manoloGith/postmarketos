//! Renderiza el logo Gema al compilar (330 px, el tamaño en una pantalla de
//! 1080 px de ancho): el binario no necesita resvg ni librerías en el initramfs.
use std::{env, fs, path::Path};

fn main() {
    let svg_ruta = Path::new(env!("CARGO_MANIFEST_DIR")).join("../brisa/recursos/logo-gema.svg");
    println!("cargo:rerun-if-changed={}", svg_ruta.display());
    let svg = fs::read_to_string(&svg_ruta).expect("logo-gema.svg");
    let lado = 330u32;
    let mut l = tiny_skia::Pixmap::new(lado, lado).unwrap();
    let arbol = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).expect("SVG");
    let s = lado as f32 / arbol.size().width();
    resvg::render(&arbol, tiny_skia::Transform::from_scale(s, s), &mut l.as_mut());
    // RGBA premultiplicado = el color ya «sobre negro»
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("logo.rgba"), l.data()).unwrap();
}
