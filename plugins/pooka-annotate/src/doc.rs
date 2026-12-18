//! Les annotations d'une capture : une liste de formes en coordonnées de l'image (pixels), et le
//! recadrage. La fenêtre (`editor`) et l'image enregistrée (`export`) tirent leur géométrie d'ici :
//! ce qu'on voit est ce qui s'enregistre.

use egui::{pos2, Color32, Pos2, Rect, Vec2};

/// Outil choisi dans la barre.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Tool {
    Select,
    Crop,
    Arrow,
    Rect,
    Highlight,
    Text,
    Blur,
    Marker,
}

impl Tool {
    pub const ALL: [Tool; 8] = [Tool::Select, Tool::Crop, Tool::Arrow, Tool::Rect, Tool::Highlight, Tool::Text, Tool::Blur, Tool::Marker];

    /// Nom du message de l'outil (`tool-…`) et de son aide (`hint-…`).
    pub fn id(self) -> &'static str {
        match self {
            Tool::Select => "select",
            Tool::Crop => "crop",
            Tool::Arrow => "arrow",
            Tool::Rect => "rect",
            Tool::Highlight => "highlight",
            Tool::Text => "text",
            Tool::Blur => "blur",
            Tool::Marker => "marker",
        }
    }

    /// Touche de l'outil, la même dans toutes les langues (comme dans Greenshot) : V, C, A, R, H,
    /// T, B, N.
    pub fn key(self) -> egui::Key {
        use egui::Key;
        match self {
            Tool::Select => Key::V,
            Tool::Crop => Key::C,
            Tool::Arrow => Key::A,
            Tool::Rect => Key::R,
            Tool::Highlight => Key::H,
            Tool::Text => Key::T,
            Tool::Blur => Key::B,
            Tool::Marker => Key::N,
        }
    }

    /// L'outil se trace en glissant (un rectangle ou un segment).
    pub fn drags(self) -> bool {
        matches!(self, Tool::Crop | Tool::Arrow | Tool::Rect | Tool::Highlight | Tool::Blur)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Arrow { from: Pos2, to: Pos2 },
    Rect(Rect),
    Highlight(Rect),
    /// Zone pixélisée, pour cacher ce qu'il y a dessous.
    Blur(Rect),
    /// `at` : coin haut gauche du cadre du texte.
    Text { at: Pos2, text: String },
    /// Pastille numérotée, centrée sur `at`.
    Marker { at: Pos2, n: u32 },
}

/// Une annotation : sa forme, sa couleur et son épaisseur de trait (pixels de l'image), dont
/// dépendent aussi la pointe d'une flèche, la taille d'un texte, d'une pastille et des pavés du
/// flou.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub kind: Kind,
    pub color: Color32,
    pub size: f32,
}

/// Épaisseurs proposées (fin, moyen, épais), en fraction du plus grand côté de l'image : une
/// petite zone et un écran entier ont des traits à leur mesure.
pub const LEVELS: [f32; 3] = [0.0018, 0.0032, 0.0055];

/// Épaisseur de trait du niveau `level` pour une image dont le plus grand côté fait `side`.
pub fn stroke_width(level: usize, side: u32) -> f32 {
    (LEVELS[level.min(LEVELS.len() - 1)] * side as f32).max(2.0)
}

/// Opacité du surligneur.
pub const HIGHLIGHT_ALPHA: u8 = 100;

/// Fond d'un texte : presque blanc, pour qu'il se lise sur n'importe quelle capture.
pub fn text_background() -> Color32 {
    Color32::from_rgba_unmultiplied(250, 250, 250, 230)
}

/// Taille du texte (cadratin, pixels de l'image) pour une épaisseur de trait.
pub fn font_size(size: f32) -> f32 {
    size * 5.0 + 10.0
}

/// Marge autour d'un texte, dans son cadre.
pub fn text_padding(size: f32) -> f32 {
    font_size(size) * 0.25
}

pub fn marker_radius(size: f32) -> f32 {
    size * 3.2 + 9.0
}

/// Côté des pavés du flou.
pub fn blur_block(size: f32) -> u32 {
    (size * 3.0).max(8.0).round() as u32
}

/// Pointe d'une flèche : là où le trait s'arrête, et le triangle de la pointe. `None` si la
/// flèche est trop courte pour en avoir une.
pub fn arrow_head(from: Pos2, to: Pos2, size: f32) -> Option<(Pos2, [Pos2; 3])> {
    let v = to - from;
    let len = v.length();
    if len < 1.0 {
        return None;
    }
    let dir = v / len;
    let head = (size * 4.5).max(12.0).min(len);
    let half = (size * 2.4).max(6.0);
    let base = to - dir * head;
    let side = dir.rot90() * half;
    // Le trait s'arrête dans la pointe : son bout ne dépasse pas sur les côtés du triangle.
    Some((to - dir * head * 0.6, [to, base + side, base - side]))
}

/// Rectangle de deux coins quelconques.
pub fn rect_of(a: Pos2, b: Pos2) -> Rect {
    Rect::from_two_pos(a, b)
}

impl Kind {
    pub fn translate(&mut self, d: Vec2) {
        match self {
            Kind::Arrow { from, to } => {
                *from += d;
                *to += d;
            }
            Kind::Rect(r) | Kind::Highlight(r) | Kind::Blur(r) => *r = r.translate(d),
            Kind::Text { at, .. } | Kind::Marker { at, .. } => *at += d,
        }
    }
}

/// Distance d'un point à un segment.
fn segment_distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}

/// La forme est sous le point `p`, à `tolerance` près. `bounds` : son cadre, mesuré à l'affichage
/// (celui d'un texte dépend de la police).
pub fn hit(shape: &Shape, bounds: Rect, p: Pos2, tolerance: f32) -> bool {
    match &shape.kind {
        Kind::Arrow { from, to } => segment_distance(p, *from, *to) <= shape.size / 2.0 + tolerance,
        // Un cadre se prend par son trait : on peut cliquer à travers pour choisir ce qu'il entoure.
        Kind::Rect(r) => {
            let outer = r.expand(shape.size / 2.0 + tolerance);
            let inner = r.shrink(shape.size / 2.0 + tolerance);
            outer.contains(p) && !(inner.is_positive() && inner.contains(p))
        }
        Kind::Marker { at, .. } => at.distance(p) <= marker_radius(shape.size) + tolerance,
        _ => bounds.expand(tolerance).contains(p),
    }
}

/// Cadre approché d'une forme, quand l'affichage ne l'a pas encore mesuré.
pub fn rough_bounds(shape: &Shape) -> Rect {
    match &shape.kind {
        Kind::Arrow { from, to } => rect_of(*from, *to).expand(shape.size * 2.4),
        Kind::Rect(r) => r.expand(shape.size / 2.0),
        Kind::Highlight(r) | Kind::Blur(r) => *r,
        Kind::Text { at, text } => {
            let f = font_size(shape.size);
            Rect::from_min_size(*at, egui::vec2(text.chars().count() as f32 * f * 0.55 + 2.0 * text_padding(shape.size), f * 1.4))
        }
        Kind::Marker { at, .. } => Rect::from_center_size(*at, Vec2::splat(2.0 * marker_radius(shape.size))),
    }
}

/// Les annotations et le recadrage : ce que l'historique garde à chaque changement.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doc {
    pub shapes: Vec<Shape>,
    /// Partie de l'image à garder ; `None` : toute l'image.
    pub crop: Option<Rect>,
}

impl Doc {
    /// Numéro de la prochaine pastille : un de plus que la plus grande.
    pub fn next_marker(&self) -> u32 {
        self.shapes.iter().filter_map(|s| if let Kind::Marker { n, .. } = s.kind { Some(n) } else { None }).max().unwrap_or(0) + 1
    }

    /// Les zones floutées, telles que l'image affichée doit les montrer.
    pub fn blurs(&self) -> Vec<(Rect, u32)> {
        self.shapes.iter().filter_map(|s| if let Kind::Blur(r) = s.kind { Some((r, blur_block(s.size))) } else { None }).collect()
    }
}

/// Rectangle borné à l'image (`w` × `h`), en pixels entiers : (x, y, largeur, hauteur), ou `None`
/// s'il ne contient aucun pixel.
pub fn pixel_rect(r: Rect, w: u32, h: u32) -> Option<(u32, u32, u32, u32)> {
    let r = r.intersect(Rect::from_min_max(pos2(0.0, 0.0), pos2(w as f32, h as f32)));
    let (x0, y0) = (r.min.x.round().max(0.0) as u32, r.min.y.round().max(0.0) as u32);
    let (x1, y1) = (r.max.x.round().min(w as f32) as u32, r.max.y.round().min(h as f32) as u32);
    (x1 > x0 && y1 > y0).then(|| (x0, y0, x1 - x0, y1 - y0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(kind: Kind) -> Shape {
        Shape { kind, color: Color32::RED, size: 4.0 }
    }

    #[test]
    fn pointe_de_fleche() {
        let (end, [tip, a, b]) = arrow_head(pos2(0.0, 0.0), pos2(100.0, 0.0), 4.0).unwrap();
        assert_eq!(tip, pos2(100.0, 0.0));
        // Pointe de 18 de long, 9,6 de large de chaque côté ; le trait s'arrête dedans.
        assert_eq!((a.x, b.x), (82.0, 82.0));
        assert!((a.y.abs() - 9.6).abs() < 1e-4 && (a.y + b.y).abs() < 1e-4);
        assert!(end.x > 82.0 && end.x < 100.0);
        assert!(arrow_head(pos2(1.0, 1.0), pos2(1.0, 1.0), 4.0).is_none());
    }

    #[test]
    fn formes_sous_le_point() {
        let arrow = shape(Kind::Arrow { from: pos2(0.0, 0.0), to: pos2(100.0, 0.0) });
        assert!(hit(&arrow, rough_bounds(&arrow), pos2(50.0, 3.0), 2.0));
        assert!(!hit(&arrow, rough_bounds(&arrow), pos2(50.0, 10.0), 2.0));
        let frame = shape(Kind::Rect(Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0))));
        assert!(hit(&frame, rough_bounds(&frame), pos2(0.0, 50.0), 2.0));
        assert!(!hit(&frame, rough_bounds(&frame), pos2(50.0, 50.0), 2.0), "le milieu d'un cadre laisse passer le clic");
        let marker = shape(Kind::Marker { at: pos2(50.0, 50.0), n: 1 });
        assert!(hit(&marker, rough_bounds(&marker), pos2(60.0, 50.0), 0.0));
    }

    #[test]
    fn pastilles_numerotees_et_rectangles_en_pixels() {
        let mut doc = Doc::default();
        assert_eq!(doc.next_marker(), 1);
        doc.shapes.push(shape(Kind::Marker { at: pos2(0.0, 0.0), n: 1 }));
        doc.shapes.push(shape(Kind::Marker { at: pos2(0.0, 0.0), n: 3 }));
        assert_eq!(doc.next_marker(), 4);
        assert_eq!(pixel_rect(rect_of(pos2(-5.0, 10.0), pos2(30.4, 20.6)), 100, 100), Some((0, 10, 30, 11)));
        assert_eq!(pixel_rect(rect_of(pos2(120.0, 0.0), pos2(130.0, 10.0)), 100, 100), None);
    }
}
