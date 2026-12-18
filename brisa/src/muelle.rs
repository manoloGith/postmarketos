//! Animaciones con física de muelles (como las de iOS): se pueden interrumpir
//! en cualquier momento y heredan la velocidad del dedo.

#[derive(Clone, Copy, Debug)]
pub struct Muelle {
    pub valor: f32,
    pub velocidad: f32,
    pub objetivo: f32,
    rigidez: f32,
    amortiguacion: f32,
}

impl Muelle {
    /// `rebote` va de 0.0 (sin rebote, críticamente amortiguado) a ~0.5 (rebote visible).
    pub fn new(valor: f32, rigidez: f32, rebote: f32) -> Self {
        let critica = 2.0 * rigidez.sqrt();
        Muelle {
            valor,
            velocidad: 0.0,
            objetivo: valor,
            rigidez,
            amortiguacion: critica * (1.0 - rebote).clamp(0.05, 1.0),
        }
    }

    pub fn ir_a(&mut self, objetivo: f32) {
        self.objetivo = objetivo;
    }

    /// Fija el valor directamente (por ejemplo, mientras el dedo arrastra).
    pub fn fijar(&mut self, valor: f32, velocidad: f32) {
        self.valor = valor;
        self.velocidad = velocidad;
        self.objetivo = valor;
    }

    /// Avanza la simulación `dt` segundos. Devuelve true si sigue en movimiento.
    pub fn avanzar(&mut self, dt: f32) -> bool {
        // Pasos pequeños para que sea estable aunque un fotograma tarde.
        let mut resto = dt.min(0.1);
        while resto > 0.0 {
            let h = resto.min(1.0 / 240.0);
            let fuerza = -self.rigidez * (self.valor - self.objetivo) - self.amortiguacion * self.velocidad;
            self.velocidad += fuerza * h;
            self.valor += self.velocidad * h;
            resto -= h;
        }
        if (self.valor - self.objetivo).abs() < 0.0005 && self.velocidad.abs() < 0.005 {
            self.valor = self.objetivo;
            self.velocidad = 0.0;
            false
        } else {
            true
        }
    }

    pub fn en_reposo(&self) -> bool {
        self.valor == self.objetivo && self.velocidad == 0.0
    }
}

/// Curva de rebote cerrada para entradas escalonadas (aparición de iconos).
pub fn rebote(p: f32) -> f32 {
    if p <= 0.0 {
        0.0
    } else if p >= 1.0 {
        1.0
    } else {
        1.0 - (-6.0 * p).exp() * (9.0 * p).cos()
    }
}
