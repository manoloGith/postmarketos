//! Mete dentro de Brisa el binario de brisa-logo (si se indica con
//! BRISA_LOGO_BIN), para que `brisa --instalar` lo ponga en lugar de pbsplash.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-env-changed=BRISA_LOGO_BIN");
    let destino = Path::new(&env::var("OUT_DIR").unwrap()).join("brisa-logo");
    match env::var("BRISA_LOGO_BIN") {
        Ok(ruta) => {
            println!("cargo:rerun-if-changed={ruta}");
            fs::copy(&ruta, &destino).expect("BRISA_LOGO_BIN no se puede leer");
        }
        Err(_) => fs::write(&destino, b"").unwrap(), // compilación local: sin él
    }
}
