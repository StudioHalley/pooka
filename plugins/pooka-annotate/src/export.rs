//! L'image annotée, telle qu'elle s'enregistre ou se copie : les zones floutées pixélisées, puis
//! les formes dans l'ordre (`tiny-skia`), le texte avec la police de la fenêtre (`ab_glyph`), et
//! enfin le recadrage.

use ab_glyph::{point, Font, FontRef, Glyph, PxScale, ScaleFont};
use egui::{vec2, Color32, Pos2, Rect};
use image::{imageops, Rgba, RgbaImage};
use tiny_skia::{FillRule, IntSize, LineCap, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

use crate::doc::{self, arrow_head, font_size, marker_radius, pixel_rect, text_padding, Doc, Kind, Shape};

/// La police des textes, à l'écran comme dans l'image : celle d'egui par défaut.
pub fn font() -> FontRef<'static> {
    FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).expect("police intégrée")
}

/// Remplace la zone par des pavés de `block` pixels, chacun de la couleur moyenne de ce qu'il
/// couvre : ce qui était dessous ne se lit plus.
pub fn pixelate(image: &mut RgbaImage, rect: Rect, block: u32) {
    let (w, h) = image.dimensions();
    let Some((x0, y0, rw, rh)) = pixel_rect(rect, w, h) else { return };
    let block = block.max(1);
    for by in (y0..y0 + rh).step_by(block as usize) {
        for bx in (x0..x0 + rw).step_by(block as usize) {
            let (bw, bh) = ((x0 + rw - bx).min(block), (y0 + rh - by).min(block));
            let mut sum = [0u64; 4];
            for y in by..by + bh {
                for x in bx..bx + bw {
                    for (s, c) in sum.iter_mut().zip(image.get_pixel(x, y).0) {
                        *s += c as u64;
                    }
                }
            }
            let n = (bw * bh) as u64;
            let average = Rgba(sum.map(|s| (s / n) as u8));
            for y in by..by + bh {
                for x in bx..bx + bw {
                    image.put_pixel(x, y, average);
                }
            }
        }
    }
}

/// L'image annotée et recadrée.
pub fn render(image: &RgbaImage, doc: &Doc, font: &FontRef) -> RgbaImage {
    let mut base = image.clone();
    for (rect, block) in doc.blurs() {
        pixelate(&mut base, rect, block);
    }
    let (w, h) = base.dimensions();
    // tiny-skia travaille en couleurs prémultipliées.
    let mut data = base.into_raw();
    for px in data.chunks_exact_mut(4) {
        let a = px[3] as u32;
        for c in &mut px[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    let Some(mut pixmap) = IntSize::from_wh(w, h).and_then(|size| Pixmap::from_vec(data, size)) else { return image.clone() };
    for shape in &doc.shapes {
        draw(&mut pixmap, shape, font);
    }
    let out = RgbaImage::from_raw(w, h, pixmap.take_demultiplied()).expect("même taille");
    match doc.crop.and_then(|c| pixel_rect(c, w, h)) {
        Some((x, y, cw, ch)) => imageops::crop_imm(&out, x, y, cw, ch).to_image(),
        None => out,
    }
}

fn paint(color: Color32, alpha: Option<u8>) -> Paint<'static> {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, alpha.unwrap_or(a));
    paint.anti_alias = true;
    paint
}

fn sk_rect(r: Rect) -> Option<tiny_skia::Rect> {
    tiny_skia::Rect::from_ltrb(r.min.x, r.min.y, r.max.x, r.max.y)
}

/// Rectangle aux coins arrondis (comme le cadre d'un texte à l'écran).
fn rounded_rect(r: Rect, radius: f32) -> Option<Path> {
    let k = radius.min(r.width() / 2.0).min(r.height() / 2.0).max(0.0);
    let (l, t, rr, b) = (r.min.x, r.min.y, r.max.x, r.max.y);
    let mut pb = PathBuilder::new();
    pb.move_to(l + k, t);
    pb.line_to(rr - k, t);
    pb.quad_to(rr, t, rr, t + k);
    pb.line_to(rr, b - k);
    pb.quad_to(rr, b, rr - k, b);
    pb.line_to(l + k, b);
    pb.quad_to(l, b, l, b - k);
    pb.line_to(l, t + k);
    pb.quad_to(l, t, l + k, t);
    pb.close();
    pb.finish()
}

fn draw(pixmap: &mut Pixmap, shape: &Shape, font: &FontRef) {
    let size = shape.size;
    let solid = paint(shape.color, None);
    let fill = |pixmap: &mut Pixmap, path: Option<Path>, paint: &Paint| {
        if let Some(path) = path {
            pixmap.fill_path(&path, paint, FillRule::Winding, Transform::identity(), None);
        }
    };
    match &shape.kind {
        Kind::Arrow { from, to } => {
            let Some((end, [tip, a, b])) = arrow_head(*from, *to, size) else { return };
            let mut pb = PathBuilder::new();
            pb.move_to(from.x, from.y);
            pb.line_to(end.x, end.y);
            if let Some(path) = pb.finish() {
                let stroke = Stroke { width: size, line_cap: LineCap::Round, ..Default::default() };
                pixmap.stroke_path(&path, &solid, &stroke, Transform::identity(), None);
            }
            let mut pb = PathBuilder::new();
            pb.move_to(tip.x, tip.y);
            pb.line_to(a.x, a.y);
            pb.line_to(b.x, b.y);
            pb.close();
            fill(pixmap, pb.finish(), &solid);
        }
        Kind::Rect(r) => {
            if let Some(path) = sk_rect(*r).map(PathBuilder::from_rect) {
                pixmap.stroke_path(&path, &solid, &Stroke { width: size, ..Default::default() }, Transform::identity(), None);
            }
        }
        Kind::Highlight(r) => {
            if let Some(rect) = sk_rect(*r) {
                pixmap.fill_rect(rect, &paint(shape.color, Some(doc::HIGHLIGHT_ALPHA)), Transform::identity(), None);
            }
        }
        // Déjà pixélisée dans l'image de départ.
        Kind::Blur(_) => {}
        Kind::Text { at, text } => {
            let (glyphs, width, height) = layout(font, font_size(size), text);
            let pad = text_padding(size);
            let frame = Rect::from_min_size(*at, vec2(width + 2.0 * pad, height + 2.0 * pad));
            fill(pixmap, rounded_rect(frame, pad * 0.8), &paint(doc::text_background(), None));
            draw_glyphs(pixmap, font, &glyphs, *at + vec2(pad, pad), shape.color);
        }
        Kind::Marker { at, n } => {
            let radius = marker_radius(size);
            fill(pixmap, PathBuilder::from_circle(at.x, at.y, radius), &solid);
            let (glyphs, width, height) = layout(font, radius * 1.15, &n.to_string());
            draw_glyphs(pixmap, font, &glyphs, *at - vec2(width, height) / 2.0, marker_ink(shape.color));
        }
    }
}

/// Couleur du numéro d'une pastille : blanc, ou noir sur une pastille claire.
pub fn marker_ink(color: Color32) -> Color32 {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    let light = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
    if light > 170.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

/// Une ligne de texte de taille `size` (cadratin, pixels) : ses glyphes, placés depuis le coin haut
/// gauche de la ligne (ligne de base à la hauteur de l'ascendante), sa largeur et sa hauteur de
/// ligne, mesurées comme egui les mesure.
pub fn layout(font: &FontRef, size: f32, text: &str) -> (Vec<Glyph>, f32, f32) {
    let scale = font.pt_to_px_scale(size).unwrap_or(PxScale::from(size));
    let scaled = font.as_scaled(scale);
    let (mut x, mut previous) = (0.0, None);
    let mut glyphs = Vec::new();
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        if let Some(p) = previous {
            x += scaled.kern(p, id);
        }
        glyphs.push(id.with_scale_and_position(scale, point(x, scaled.ascent())));
        x += scaled.h_advance(id);
        previous = Some(id);
    }
    (glyphs, x, scaled.ascent() - scaled.descent() + scaled.line_gap())
}

fn draw_glyphs(pixmap: &mut Pixmap, font: &FontRef, glyphs: &[Glyph], origin: Pos2, color: Color32) {
    for glyph in glyphs {
        let mut glyph = glyph.clone();
        glyph.position = point(glyph.position.x + origin.x, glyph.position.y + origin.y);
        if let Some(outline) = font.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|x, y, coverage| blend(pixmap, bounds.min.x as i32 + x as i32, bounds.min.y as i32 + y as i32, color, coverage));
        }
    }
}

/// Pose `color` sur un pixel, couvert à `coverage` (bord adouci d'un glyphe).
fn blend(pixmap: &mut Pixmap, x: i32, y: i32, color: Color32, coverage: f32) {
    let (w, h) = (pixmap.width() as i32, pixmap.height() as i32);
    if x < 0 || y < 0 || x >= w || y >= h {
        return;
    }
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let alpha = coverage.clamp(0.0, 1.0) * a as f32 / 255.0;
    let i = ((y * w + x) * 4) as usize;
    let data = pixmap.data_mut();
    for (k, c) in [r, g, b, 255].into_iter().enumerate() {
        data[i + k] = (c as f32 * alpha + data[i + k] as f32 * (1.0 - alpha)).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn white(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]))
    }

    fn shape(kind: Kind, color: Color32) -> Shape {
        Shape { kind, color, size: 4.0 }
    }

    #[test]
    fn flou_en_paves_de_la_couleur_moyenne() {
        let mut image = white(4, 2);
        image.put_pixel(0, 0, Rgba([0, 0, 0, 255]));
        pixelate(&mut image, Rect::from_min_max(pos2(0.0, 0.0), pos2(2.0, 2.0)), 2);
        // Un pixel noir sur quatre : le pavé est gris clair ; le reste de l'image ne bouge pas.
        assert_eq!(image.get_pixel(1, 1).0, [191, 191, 191, 255]);
        assert_eq!(image.get_pixel(3, 1).0, [255, 255, 255, 255]);
    }

    #[test]
    fn fleche_texte_pastille_puis_recadrage() {
        let font = font();
        let mut doc = Doc::default();
        doc.shapes.push(shape(Kind::Arrow { from: pos2(10.0, 50.0), to: pos2(150.0, 50.0) }, Color32::RED));
        doc.shapes.push(shape(Kind::Text { at: pos2(10.0, 100.0), text: "Ici".into() }, Color32::BLUE));
        doc.shapes.push(shape(Kind::Marker { at: pos2(170.0, 150.0), n: 7 }, Color32::RED));
        let out = render(&white(200, 200), &doc, &font);
        assert_eq!(out.dimensions(), (200, 200));
        // Le trait et la pointe de la flèche sont rouges.
        assert_eq!(out.get_pixel(60, 50).0, [255, 0, 0, 255]);
        assert_eq!(out.get_pixel(140, 50).0, [255, 0, 0, 255]);
        // Le texte a des pixels bleus, posés sur son fond clair.
        let (_, width, height) = layout(&font, font_size(4.0), "Ici");
        let pad = text_padding(4.0);
        let blue = (10..(10.0 + width + 2.0 * pad) as u32)
            .flat_map(|x| (100..(100.0 + height + 2.0 * pad) as u32).map(move |y| (x, y)))
            .filter(|&(x, y)| { let p = out.get_pixel(x, y).0; p[2] > 200 && p[0] < 80 })
            .count();
        assert!(blue > 20, "{blue} pixels bleus");
        // Pastille rouge, numéro blanc au centre.
        assert_eq!(out.get_pixel(170 - 15, 150).0, [255, 0, 0, 255]);
        doc.crop = Some(Rect::from_min_max(pos2(20.0, 30.0), pos2(120.0, 80.0)));
        assert_eq!(render(&white(200, 200), &doc, &font).dimensions(), (100, 50));
    }

    #[test]
    fn numero_lisible_sur_toute_pastille() {
        assert_eq!(marker_ink(Color32::RED), Color32::WHITE);
        assert_eq!(marker_ink(Color32::from_rgb(255, 212, 0)), Color32::BLACK);
        assert_eq!(marker_ink(Color32::WHITE), Color32::BLACK);
    }
}
