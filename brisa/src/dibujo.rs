//! Dibujo en CPU (solo al arrancar, cada minuto o al abrir una app).
//! Todo lo que se dibuja aquí se sube a la GPU como textura y el búfer de
//! CPU se libera enseguida, para no ocupar RAM.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, RadialGradient,
    Rect, SpreadMode, Transform,
};

static INTER_MEDIUM: &[u8] = include_bytes!("../recursos/Inter-Medium.otf");
static INTER_SEMIBOLD: &[u8] = include_bytes!("../recursos/Inter-SemiBold.otf");
static INTER_LIGHT: &[u8] = include_bytes!("../recursos/Inter-Light.otf");

#[derive(Clone, Copy)]
pub enum Peso {
    Ligera,
    Media,
    Seminegrita,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Alineacion {
    Izquierda,
    Centro,
    Derecha,
}

/// Fuentes leídas directamente del binario (sin copiar ni preprocesar glifos).
pub struct Fuentes {
    ligera: FontRef<'static>,
    media: FontRef<'static>,
    seminegrita: FontRef<'static>,
}

impl Fuentes {
    pub fn new() -> Self {
        Fuentes {
            ligera: FontRef::try_from_slice(INTER_LIGHT).expect("Inter Light"),
            media: FontRef::try_from_slice(INTER_MEDIUM).expect("Inter Medium"),
            seminegrita: FontRef::try_from_slice(INTER_SEMIBOLD).expect("Inter SemiBold"),
        }
    }

    fn fuente(&self, p: Peso) -> &FontRef<'static> {
        match p {
            Peso::Ligera => &self.ligera,
            Peso::Media => &self.media,
            Peso::Seminegrita => &self.seminegrita,
        }
    }

    pub fn medir(&self, texto: &str, tam: f32, peso: Peso) -> f32 {
        let f = self.fuente(peso).as_scaled(PxScale::from(tam));
        let mut x = 0.0;
        let mut anterior = None;
        for c in texto.chars() {
            let id = f.glyph_id(c);
            if let Some(a) = anterior {
                x += f.kern(a, id);
            }
            x += f.h_advance(id);
            anterior = Some(id);
        }
        x
    }

    /// Escribe texto con la línea base en `y`. `color` en RGBA 0-255.
    #[allow(clippy::too_many_arguments)]
    pub fn escribir(
        &self,
        lienzo: &mut Pixmap,
        texto: &str,
        x: f32,
        y: f32,
        tam: f32,
        peso: Peso,
        color: [u8; 4],
        alin: Alineacion,
    ) {
        let ancho = self.medir(texto, tam, peso);
        let mut cx = match alin {
            Alineacion::Izquierda => x,
            Alineacion::Centro => x - ancho / 2.0,
            Alineacion::Derecha => x - ancho,
        };
        let fuente = self.fuente(peso);
        let f = fuente.as_scaled(PxScale::from(tam));
        let (lw, lh) = (lienzo.width() as i32, lienzo.height() as i32);
        let datos = lienzo.data_mut();
        let mut anterior = None;
        for c in texto.chars() {
            let id = f.glyph_id(c);
            if let Some(a) = anterior {
                cx += f.kern(a, id);
            }
            let glifo = id.with_scale_and_position(PxScale::from(tam), ab_glyph::point(cx, y));
            if let Some(contorno) = fuente.outline_glyph(glifo) {
                let caja = contorno.px_bounds();
                contorno.draw(|gx, gy, cobertura| {
                    let px = caja.min.x as i32 + gx as i32;
                    let py = caja.min.y as i32 + gy as i32;
                    if px < 0 || py < 0 || px >= lw || py >= lh {
                        return;
                    }
                    mezclar(datos, ((py * lw + px) * 4) as usize, color, cobertura);
                });
            }
            cx += f.h_advance(id);
            anterior = Some(id);
        }
    }
}

/// Mezcla un color (no premultiplicado) con cobertura sobre un píxel premultiplicado.
#[inline]
fn mezclar(datos: &mut [u8], i: usize, color: [u8; 4], cobertura: f32) {
    let a = (color[3] as f32 / 255.0) * cobertura.clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    for k in 0..3 {
        let src = color[k] as f32 * a;
        datos[i + k] = (src + datos[i + k] as f32 * (1.0 - a)).round().min(255.0) as u8;
    }
    datos[i + 3] = (a * 255.0 + datos[i + 3] as f32 * (1.0 - a)).round().min(255.0) as u8;
}

pub fn rect_redondeado(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = 0.5523 * r; // aproximación de arco con curvas de Bézier
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn color(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

pub fn rellenar_redondeado(l: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
    if let Some(p) = rect_redondeado(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(c);
        paint.anti_alias = true;
        l.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// Borde de 1-2 px alrededor de un rectángulo redondeado (efecto cristal).
pub fn borde_redondeado(l: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, grosor: f32, c: Color) {
    if let Some(p) = rect_redondeado(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(c);
        paint.anti_alias = true;
        let trazo = tiny_skia::Stroke { width: grosor, ..Default::default() };
        l.stroke_path(&p, &paint, &trazo, Transform::identity(), None);
    }
}

/// Fondo de pantalla a baja resolución: son degradados suaves, así que la GPU
/// lo escala sin que se note y ocupa 16 veces menos memoria.
pub fn fondo(ancho: u32, alto: u32) -> Pixmap {
    let mut l = Pixmap::new(ancho, alto).unwrap();
    let (w, h) = (ancho as f32, alto as f32);
    let base = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(w * 0.6, h),
        vec![
            GradientStop::new(0.0, color(0x2a, 0x1b, 0x5e, 255)),
            GradientStop::new(0.6, color(0x0d, 0x2a, 0x4a, 255)),
            GradientStop::new(1.0, color(0x08, 0x22, 0x33, 255)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    let mut paint = Paint { shader: base, ..Default::default() };
    let todo = Rect::from_xywh(0.0, 0.0, w, h).unwrap();
    l.fill_rect(todo, &paint, Transform::identity(), None);
    // Manchas de color (como en la maqueta).
    for (cx, cy, rad, c) in [
        (0.17, 0.20, 0.72, (0xff, 0x8a, 0x5c)),
        (0.89, 0.41, 0.83, (0x7a, 0x5c, 0xff)),
        (0.36, 0.86, 0.97, (0x1f, 0xb6, 0xc9)),
    ] {
        let centro = Point::from_xy(cx * w, cy * h);
        if let Some(s) = RadialGradient::new(
            centro,
            centro,
            rad * w,
            vec![
                GradientStop::new(0.0, color(c.0, c.1, c.2, 230)),
                GradientStop::new(1.0, color(c.0, c.1, c.2, 0)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            paint.shader = s;
            l.fill_rect(todo, &paint, Transform::identity(), None);
        }
    }
    l
}

/// Renderiza un SVG (iconos) a un tamaño dado.
pub fn svg(fuente_svg: &str, ancho: u32, alto: u32) -> Pixmap {
    let mut l = Pixmap::new(ancho, alto).unwrap();
    let opciones = resvg::usvg::Options::default();
    if let Ok(arbol) = resvg::usvg::Tree::from_str(fuente_svg, &opciones) {
        let t = arbol.size();
        let s = (ancho as f32 / t.width()).min(alto as f32 / t.height());
        resvg::render(&arbol, Transform::from_scale(s, s), &mut l.as_mut());
    }
    l
}

/// Recorta las esquinas en redondo (para la tarjeta de una app).
pub fn redondear_esquinas(l: &mut Pixmap, r: f32) {
    let (w, h) = (l.width() as i32, l.height() as i32);
    let ri = r.ceil() as i32;
    let datos = l.data_mut();
    for (cx, cy) in [(r, r), (w as f32 - r, r), (r, h as f32 - r), (w as f32 - r, h as f32 - r)] {
        let x0 = if cx < w as f32 / 2.0 { 0 } else { w - ri };
        let y0 = if cy < h as f32 / 2.0 { 0 } else { h - ri };
        for y in y0..(y0 + ri).min(h) {
            for x in x0..(x0 + ri).min(w) {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let fuera = (dx * dx + dy * dy).sqrt() - r; // >0 fuera del arco
                let lado_x = if cx < w as f32 / 2.0 { (x as f32) < cx } else { (x as f32) > cx };
                let lado_y = if cy < h as f32 / 2.0 { (y as f32) < cy } else { (y as f32) > cy };
                if lado_x && lado_y && fuera > -1.0 {
                    let k = (0.5 - fuera).clamp(0.0, 1.0); // antialias
                    let i = ((y * w + x) * 4) as usize;
                    for c in 0..4 {
                        datos[i + c] = (datos[i + c] as f32 * k) as u8;
                    }
                }
            }
        }
    }
}
