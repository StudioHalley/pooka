//! La fenêtre de l'éditeur (egui) : la barre d'outils, la capture à la taille de la fenêtre, et
//! les annotations qu'on y trace. Les formes sont gardées en pixels de l'image (`doc`) : la vue
//! les met à l'échelle, l'image enregistrée (`export`) les reprend telles quelles.
//!
//! - Outils qui se tracent en glissant : recadrer, flèche, cadre, surligneur, flou. Le texte et
//!   la pastille se posent d'un clic. « Choisir » prend une annotation (clic), la déplace
//!   (glisser) et l'efface (Suppr).
//! - Couleur et épaisseur : celles du prochain tracé, et de l'annotation choisie.
//! - La barre d'outils est en icônes dessinées au trait (`Icon`), leur nom et leur raccourci en
//!   infobulle : en texte, elle débordait d'une fenêtre étroite, et Copier n'y avait plus sa place.
//! - Ctrl+Z annule, Ctrl+Y (ou Ctrl+Maj+Z) rétablit, Ctrl+C copie, Ctrl+S enregistre sous ; une
//!   lettre choisit un outil (`Tool::key`).
//! - Fermer avec des annotations ni enregistrées ni copiées demande confirmation.

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ab_glyph::FontRef;
use egui::{
    pos2, vec2, Align, Color32, ColorImage, CornerRadius, FontId, Id, Key, Layout, Modifiers, Order, Pos2, Rect, Sense, Shape as Paint, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, ViewportCommand,
};
use image::RgbaImage;
use pooka_i18n::t;

use crate::doc::{self, arrow_head, font_size, hit, marker_radius, rect_of, rough_bounds, stroke_width, text_padding, Doc, Kind, Shape, Tool};
use crate::export;

/// Couleurs proposées : rouge (par défaut), jaune (celle du surligneur), vert, bleu, noir, blanc.
const COLORS: [Color32; 6] = [
    Color32::from_rgb(229, 57, 53),
    Color32::from_rgb(255, 212, 0),
    Color32::from_rgb(46, 160, 67),
    Color32::from_rgb(30, 136, 229),
    Color32::from_rgb(25, 25, 25),
    Color32::WHITE,
];
/// Couleur de la sélection et des tracés en cours (le cyan de Pooka).
const ACCENT: Color32 = Color32::from_rgb(62, 192, 240);
/// Distance, en pixels de l'écran, à laquelle un clic prend une annotation.
const GRAB: f32 = 6.0;
/// Durée d'un message dans la barre du bas.
const STATUS: Duration = Duration::from_secs(4);
/// Changements gardés pour « Annuler ».
const HISTORY: usize = 200;

/// Passage des pixels de l'image aux points de l'écran.
#[derive(Clone, Copy)]
struct View {
    origin: Pos2,
    scale: f32,
}

impl View {
    fn screen(&self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.scale
    }

    fn screen_rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.screen(r.min), self.screen(r.max))
    }

    fn image(&self, p: Pos2) -> Pos2 {
        pos2((p.x - self.origin.x) / self.scale, (p.y - self.origin.y) / self.scale)
    }

    fn image_rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.image(r.min), self.image(r.max))
    }
}

/// Copier ou enregistrer, demandé par un bouton ou un raccourci, et fait en fin d'image : la boîte
/// « Enregistrer sous » a besoin de la fenêtre (`eframe::Frame`) pour s'y rattacher.
enum Request {
    Copy,
    Save { then_close: bool },
}

/// Glisser en cours : un tracé (de `from` à `to`), ou une annotation qu'on déplace.
enum Drag {
    Create { from: Pos2, to: Pos2 },
    Move { index: usize, last: Pos2 },
}

pub struct Editor {
    /// La capture annotée, et son image d'origine.
    path: PathBuf,
    image: RgbaImage,
    /// L'image affichée : la capture, avec les zones floutées (`shown_blurs`).
    texture: TextureHandle,
    shown_blurs: Vec<(Rect, u32)>,
    font: FontRef<'static>,
    doc: Doc,
    undo: Vec<Doc>,
    redo: Vec<Doc>,
    tool: Tool,
    /// Couleur retenue par outil (le surligneur est jaune, le reste rouge, au départ).
    colors: HashMap<Tool, Color32>,
    level: usize,
    drag: Option<Drag>,
    selected: Option<usize>,
    /// Texte en cours de saisie, et s'il doit prendre le clavier à la prochaine image.
    editing: Option<usize>,
    focus_text: bool,
    /// Cadre de chaque annotation, mesuré à l'affichage (pixels de l'image).
    bounds: Vec<Rect>,
    status: Option<(String, Instant)>,
    /// Des annotations ni enregistrées ni copiées.
    dirty: bool,
    confirm_close: bool,
    closing: bool,
    request: Option<Request>,
    first_frame: bool,
    clipboard: Option<arboard::Clipboard>,
}

fn color_image(image: &RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw())
}

impl Editor {
    pub fn new(cc: &eframe::CreationContext<'_>, path: PathBuf, image: RgbaImage) -> Self {
        let texture = cc.egui_ctx.load_texture("capture", color_image(&image), TextureOptions::LINEAR);
        let colors = HashMap::from([(Tool::Highlight, COLORS[1])]);
        Editor {
            path,
            image,
            texture,
            shown_blurs: Vec::new(),
            font: export::font(),
            doc: Doc::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            tool: Tool::Arrow,
            colors,
            level: 1,
            drag: None,
            selected: None,
            editing: None,
            focus_text: false,
            bounds: Vec::new(),
            status: None,
            dirty: false,
            confirm_close: false,
            closing: false,
            request: None,
            first_frame: true,
            clipboard: arboard::Clipboard::new().ok(),
        }
    }

    fn color(&self) -> Color32 {
        self.colors.get(&self.tool).copied().unwrap_or(COLORS[0])
    }

    fn side(&self) -> u32 {
        self.image.width().max(self.image.height())
    }

    fn size(&self) -> f32 {
        stroke_width(self.level, self.side())
    }

    /// Avant chaque changement : l'état actuel va dans l'historique.
    fn change(&mut self) {
        self.undo.push(self.doc.clone());
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    fn undo(&mut self) {
        self.finish_text();
        if let Some(doc) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.doc, doc));
            self.after_history();
        }
    }

    fn redo(&mut self) {
        self.finish_text();
        if let Some(doc) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.doc, doc));
            self.after_history();
        }
    }

    fn after_history(&mut self) {
        self.selected = None;
        self.drag = None;
        self.dirty = true;
    }

    fn say(&mut self, text: String) {
        self.status = Some((text, Instant::now()));
    }

    /// L'image affichée suit les zones floutées.
    fn refresh_texture(&mut self) {
        let blurs = self.doc.blurs();
        if blurs == self.shown_blurs {
            return;
        }
        let mut image = self.image.clone();
        for (rect, block) in &blurs {
            export::pixelate(&mut image, *rect, *block);
        }
        self.texture.set(color_image(&image), TextureOptions::LINEAR);
        self.shown_blurs = blurs;
    }

    /// L'annotation la plus haute sous le point.
    fn hit_at(&self, p: Pos2, view: &View) -> Option<usize> {
        let tolerance = GRAB / view.scale;
        (0..self.doc.shapes.len()).rev().find(|&i| {
            let bounds = self.bounds.get(i).copied().unwrap_or_else(|| rough_bounds(&self.doc.shapes[i]));
            hit(&self.doc.shapes[i], bounds, p, tolerance)
        })
    }

    fn set_tool(&mut self, tool: Tool) {
        self.finish_text();
        self.tool = tool;
        self.drag = None;
        if tool != Tool::Select {
            self.selected = None;
        }
    }

    fn set_color(&mut self, color: Color32) {
        if let Some(i) = self.selected {
            self.change();
            self.doc.shapes[i].color = color;
        }
        if self.tool != Tool::Select {
            self.colors.insert(self.tool, color);
        }
    }

    fn set_level(&mut self, level: usize) {
        self.level = level;
        if let Some(i) = self.selected {
            self.change();
            self.doc.shapes[i].size = stroke_width(level, self.side());
        }
    }

    fn add(&mut self, kind: Kind) -> usize {
        self.change();
        self.doc.shapes.push(Shape { kind, color: self.color(), size: self.size() });
        self.doc.shapes.len() - 1
    }

    fn delete_selected(&mut self) {
        if let Some(i) = self.selected.take() {
            self.change();
            self.doc.shapes.remove(i);
        }
    }

    fn edit_text(&mut self, index: usize) {
        self.editing = Some(index);
        self.focus_text = true;
        self.selected = None;
    }

    /// Fin de la saisie d'un texte : vide, il disparaît.
    fn finish_text(&mut self) {
        let Some(i) = self.editing.take() else { return };
        if let Some(Kind::Text { text, .. }) = self.doc.shapes.get(i).map(|s| &s.kind) {
            if text.trim().is_empty() {
                self.doc.shapes.remove(i);
            } else {
                self.selected = Some(i);
            }
        }
    }

    fn rendered(&mut self) -> RgbaImage {
        self.finish_text();
        export::render(&self.image, &self.doc, &self.font)
    }

    fn copy(&mut self) {
        let image = self.rendered();
        let data = arboard::ImageData { width: image.width() as usize, height: image.height() as usize, bytes: image.into_raw().into() };
        let result = match self.clipboard.as_mut() {
            Some(clipboard) => clipboard.set_image(data).map_err(|e| e.to_string()),
            None => arboard::Clipboard::new().and_then(|mut c| c.set_image(data)).map_err(|e| e.to_string()),
        };
        match result {
            Ok(()) => {
                self.dirty = false;
                self.say(t!("copied"));
            }
            Err(e) => self.say(t!("failed", error = e)),
        }
    }

    /// Nom proposé : `<capture>_annotee.png` à côté de la capture, sans écraser un fichier.
    fn suggested(&self) -> PathBuf {
        let dir = self.path.parent().map(PathBuf::from).unwrap_or_default();
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let base = t!("default-name", stem = stem.as_ref());
        let mut path = dir.join(format!("{base}.png"));
        let mut n = 2;
        while path.exists() {
            path = dir.join(format!("{base}-{n}.png"));
            n += 1;
        }
        path
    }

    /// Enregistre sous un nom choisi, dans la boîte de dialogue du système rattachée à `window` ;
    /// renvoie vrai si c'est fait. Le chemin est écrit sur la sortie standard : le plugin de capture
    /// le montre sur sa carte.
    fn save_as(&mut self, window: &eframe::Frame) -> bool {
        let suggested = self.suggested();
        let mut dialog = rfd::FileDialog::new().set_parent(window).set_title(t!("save-as")).add_filter(t!("png-filter"), &["png"]);
        if let Some(dir) = suggested.parent() {
            dialog = dialog.set_directory(dir);
        }
        if let Some(name) = suggested.file_name() {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
        let Some(mut path) = dialog.save_file() else { return false };
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
            path.set_extension("png");
        }
        match self.rendered().save(&path) {
            Ok(()) => {
                self.dirty = false;
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                self.say(t!("saved", name = name));
                let mut out = std::io::stdout();
                let _ = writeln!(out, "{}", path.display()).and_then(|_| out.flush());
                true
            }
            Err(e) => {
                self.say(t!("failed", error = e.to_string()));
                false
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        // Pendant une saisie, les touches vont au texte.
        if self.editing.is_some() || ctx.egui_wants_keyboard_input() {
            return;
        }
        let command = Modifiers::COMMAND;
        let pressed = |modifiers: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        if pressed(command | Modifiers::SHIFT, Key::Z) || pressed(command, Key::Y) {
            self.redo();
        } else if pressed(command, Key::Z) {
            self.undo();
        }
        // egui-winit change Ctrl+C en événement « copier », sans touche C.
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            self.request = Some(Request::Copy);
        }
        if pressed(command, Key::S) {
            self.request = Some(Request::Save { then_close: false });
        }
        if pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::NONE, Key::Backspace) {
            self.delete_selected();
        }
        if pressed(Modifiers::NONE, Key::Escape) {
            self.drag = None;
            self.selected = None;
        }
        // Après Ctrl+C et Ctrl+S, déjà pris : C seul choisit le recadrage.
        for tool in Tool::ALL {
            if pressed(Modifiers::NONE, tool.key()) {
                self.set_tool(tool);
            }
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            // Serrée : toute la barre tient dans la fenêtre la plus étroite (`min_inner_size`).
            ui.spacing_mut().item_spacing.x = 4.0;
            for tool in Tool::ALL {
                let tip = format!("{} ({})\n{}", t!(&format!("tool-{}", tool.id())), tool.key().name(), t!(&format!("hint-{}", tool.id())));
                if icon_button(ui, Icon::Tool(tool), self.tool == tool, true, &tip).clicked() {
                    self.set_tool(tool);
                }
            }
            ui.separator();
            let current = self.selected.map(|i| self.doc.shapes[i].color).unwrap_or_else(|| self.color());
            for color in COLORS {
                let (rect, response) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                let painter = ui.painter();
                painter.rect_filled(rect.shrink(2.0), CornerRadius::same(4), color);
                painter.rect_stroke(rect.shrink(2.0), CornerRadius::same(4), Stroke::new(1.0, Color32::GRAY), StrokeKind::Inside);
                if color == current {
                    painter.rect_stroke(rect, CornerRadius::same(5), Stroke::new(2.0, ACCENT), StrokeKind::Inside);
                }
                if response.clicked() {
                    self.set_color(color);
                }
            }
            ui.separator();
            for (level, id) in ["size-thin", "size-medium", "size-thick"].into_iter().enumerate() {
                if icon_button(ui, Icon::Size(level), self.level == level, true, &t!(id)).clicked() {
                    self.set_level(level);
                }
            }
            ui.separator();
            if icon_button(ui, Icon::Undo, false, !self.undo.is_empty(), &format!("{} (Ctrl+Z)", t!("undo"))).clicked() {
                self.undo();
            }
            if icon_button(ui, Icon::Redo, false, !self.redo.is_empty(), &format!("{} (Ctrl+Y)", t!("redo"))).clicked() {
                self.redo();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, Icon::Save, false, true, &format!("{} (Ctrl+S)", t!("save-as"))).clicked() {
                    self.request = Some(Request::Save { then_close: false });
                }
                if icon_button(ui, Icon::Copy, false, true, &format!("{} (Ctrl+C)", t!("copy"))).clicked() {
                    self.request = Some(Request::Copy);
                }
            });
        });
    }

    /// Dessine une annotation ; renvoie son cadre à l'écran.
    fn paint_shape(&self, painter: &egui::Painter, shape: &Shape, view: &View) -> Rect {
        let w = shape.size * view.scale;
        let s = |p: Pos2| view.screen(p);
        match &shape.kind {
            Kind::Arrow { from, to } => {
                if let Some((end, head)) = arrow_head(*from, *to, shape.size) {
                    painter.line_segment([s(*from), s(end)], Stroke::new(w, shape.color));
                    // Bout arrondi, comme dans l'image enregistrée.
                    painter.circle_filled(s(*from), w / 2.0, shape.color);
                    painter.add(Paint::convex_polygon(head.iter().map(|p| s(*p)).collect(), shape.color, Stroke::NONE));
                }
                view.screen_rect(rough_bounds(shape))
            }
            Kind::Rect(r) => {
                painter.rect_stroke(view.screen_rect(*r), CornerRadius::ZERO, Stroke::new(w, shape.color), StrokeKind::Middle);
                view.screen_rect(rough_bounds(shape))
            }
            Kind::Highlight(r) => {
                let [red, green, blue, _] = shape.color.to_srgba_unmultiplied();
                let fill = Color32::from_rgba_unmultiplied(red, green, blue, doc::HIGHLIGHT_ALPHA);
                painter.rect_filled(view.screen_rect(*r), CornerRadius::ZERO, fill);
                view.screen_rect(*r)
            }
            // L'image affichée est déjà pixélisée.
            Kind::Blur(r) => view.screen_rect(*r),
            Kind::Text { at, text } => {
                let galley = painter.layout_no_wrap(text.clone(), FontId::proportional(font_size(shape.size) * view.scale), shape.color);
                let pad = text_padding(shape.size) * view.scale;
                let frame = Rect::from_min_size(s(*at), galley.size() + vec2(2.0 * pad, 2.0 * pad));
                painter.rect_filled(frame, CornerRadius::same((pad * 0.8).round().min(255.0) as u8), doc::text_background());
                painter.galley(s(*at) + vec2(pad, pad), galley, shape.color);
                frame
            }
            Kind::Marker { at, n } => {
                let radius = marker_radius(shape.size);
                painter.circle_filled(s(*at), radius * view.scale, shape.color);
                let ink = export::marker_ink(shape.color);
                let galley = painter.layout_no_wrap(n.to_string(), FontId::proportional(radius * 1.15 * view.scale), ink);
                painter.galley(s(*at) - galley.size() / 2.0, galley, ink);
                view.screen_rect(rough_bounds(shape))
            }
        }
    }

    fn dashed(painter: &egui::Painter, rect: Rect, color: Color32) {
        let points = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
        painter.extend(Paint::dashed_line(&points, Stroke::new(1.5, color), 6.0, 4.0));
    }

    fn canvas(&mut self, ui: &mut Ui) {
        let area = ui.available_rect_before_wrap();
        let (iw, ih) = (self.image.width() as f32, self.image.height() as f32);
        // À la taille de la fenêtre ; une petite zone est agrandie au plus deux fois.
        let scale = (area.width() / iw).min(area.height() / ih).min(2.0);
        let image_rect = Rect::from_center_size(area.center(), vec2(iw, ih) * scale);
        let view = View { origin: image_rect.min, scale };
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        self.handle(ui.ctx(), &response, &view);

        let painter = ui.painter_at(area);
        painter.image(self.texture.id(), image_rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let mut bounds = Vec::with_capacity(self.doc.shapes.len());
        for (i, shape) in self.doc.shapes.iter().enumerate() {
            let on_screen = if self.editing == Some(i) { view.screen_rect(rough_bounds(shape)) } else { self.paint_shape(&painter, shape, &view) };
            bounds.push(view.image_rect(on_screen));
        }
        self.bounds = bounds;
        // Tracé en cours.
        if let Some(Drag::Create { from, to }) = &self.drag {
            match self.tool {
                Tool::Crop | Tool::Blur => Self::dashed(&painter, view.screen_rect(rect_of(*from, *to)), ACCENT),
                tool => {
                    let kind = match tool {
                        Tool::Arrow => Kind::Arrow { from: *from, to: *to },
                        Tool::Rect => Kind::Rect(rect_of(*from, *to)),
                        _ => Kind::Highlight(rect_of(*from, *to)),
                    };
                    self.paint_shape(&painter, &Shape { kind, color: self.color(), size: self.size() }, &view);
                }
            }
        }
        // Hors du recadrage : assombri.
        if let Some(crop) = self.doc.crop {
            let c = view.screen_rect(crop).intersect(image_rect);
            let dim = Color32::from_black_alpha(150);
            let r = image_rect;
            for part in [
                Rect::from_min_max(r.min, pos2(r.max.x, c.min.y)),
                Rect::from_min_max(pos2(r.min.x, c.max.y), r.max),
                Rect::from_min_max(pos2(r.min.x, c.min.y), pos2(c.min.x, c.max.y)),
                Rect::from_min_max(pos2(c.max.x, c.min.y), pos2(r.max.x, c.max.y)),
            ] {
                if part.is_positive() {
                    painter.rect_filled(part, CornerRadius::ZERO, dim);
                }
            }
            Self::dashed(&painter, c, Color32::WHITE);
        }
        if let Some(i) = self.selected.filter(|&i| i < self.bounds.len()) {
            Self::dashed(&painter, view.screen_rect(self.bounds[i]).expand(4.0), ACCENT);
        }
        self.text_input(ui.ctx(), &view);
    }

    /// Souris sur la capture.
    fn handle(&mut self, ctx: &egui::Context, response: &egui::Response, view: &View) {
        let (w, h) = (self.image.width() as f32, self.image.height() as f32);
        let inside = |p: Pos2| pos2(p.x.clamp(0.0, w), p.y.clamp(0.0, h));
        let pointer = response.interact_pointer_pos().map(|p| inside(view.image(p)));
        if response.drag_started() {
            let origin = ctx.input(|i| i.pointer.press_origin()).map(|p| inside(view.image(p)));
            if let Some(origin) = origin {
                self.finish_text();
                if self.tool == Tool::Select {
                    self.selected = self.hit_at(origin, view);
                    if let Some(index) = self.selected {
                        self.change();
                        self.drag = Some(Drag::Move { index, last: origin });
                    }
                } else if self.tool.drags() {
                    self.drag = Some(Drag::Create { from: origin, to: origin });
                }
            }
        }
        if let (Some(p), Some(drag)) = (pointer, self.drag.as_mut()) {
            match drag {
                Drag::Create { to, .. } => *to = p,
                Drag::Move { index, last } => {
                    let d = p - *last;
                    self.doc.shapes[*index].kind.translate(d);
                    *last = p;
                }
            }
        }
        if response.drag_stopped() {
            if let Some(Drag::Create { from, to }) = self.drag.take() {
                self.create(from, to, view);
            }
            self.drag = None;
        }
        if response.clicked() {
            if let Some(p) = pointer {
                self.click(p, view);
            }
        }
        if response.double_clicked() && self.tool == Tool::Select {
            if let Some(i) = pointer.and_then(|p| self.hit_at(p, view)) {
                if matches!(self.doc.shapes[i].kind, Kind::Text { .. }) {
                    self.change();
                    self.edit_text(i);
                }
            }
        }
    }

    /// Fin d'un tracé : trop petit, il ne compte pas.
    fn create(&mut self, from: Pos2, to: Pos2, view: &View) {
        let small = 4.0 / view.scale;
        let r = rect_of(from, to);
        let big = r.width() >= small && r.height() >= small;
        let index = match self.tool {
            Tool::Arrow if from.distance(to) >= small => Some(self.add(Kind::Arrow { from, to })),
            Tool::Rect if big => Some(self.add(Kind::Rect(r))),
            Tool::Highlight if big => Some(self.add(Kind::Highlight(r))),
            Tool::Blur if big => Some(self.add(Kind::Blur(r))),
            Tool::Crop if big => {
                self.change();
                self.doc.crop = Some(r);
                None
            }
            _ => None,
        };
        self.selected = index;
    }

    fn click(&mut self, p: Pos2, view: &View) {
        self.finish_text();
        match self.tool {
            Tool::Select => self.selected = self.hit_at(p, view),
            Tool::Text => match self.hit_at(p, view).filter(|&i| matches!(self.doc.shapes[i].kind, Kind::Text { .. })) {
                Some(i) => {
                    self.change();
                    self.edit_text(i);
                }
                None => {
                    let i = self.add(Kind::Text { at: p, text: String::new() });
                    self.edit_text(i);
                }
            },
            Tool::Marker => {
                let n = self.doc.next_marker();
                self.selected = Some(self.add(Kind::Marker { at: p, n }));
            }
            // Un clic sans glisser : toute l'image.
            Tool::Crop if self.doc.crop.is_some() => {
                self.change();
                self.doc.crop = None;
            }
            _ => {}
        }
    }

    /// Le texte en cours de saisie, à sa place sur la capture.
    fn text_input(&mut self, ctx: &egui::Context, view: &View) {
        let Some(i) = self.editing else { return };
        let Some(shape) = self.doc.shapes.get_mut(i) else {
            self.editing = None;
            return;
        };
        let (size, color) = (shape.size, shape.color);
        let Kind::Text { at, text } = &mut shape.kind else { return };
        let pad = text_padding(size) * view.scale;
        let font = FontId::proportional(font_size(size) * view.scale);
        let width = ctx.fonts_mut(|f| f.layout_no_wrap(format!("{text}W"), font.clone(), color).size().x);
        let edit = egui::Area::new(Id::unique("annotation-text"))
            .fixed_pos(view.screen(*at))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(doc::text_background())
                    .corner_radius(CornerRadius::same((pad * 0.8).round().min(255.0) as u8))
                    .inner_margin(pad)
                    .show(ui, |ui| ui.add(egui::TextEdit::singleline(text).font(font).text_color(color).frame(egui::Frame::NONE).desired_width(width)))
                    .inner
            })
            .inner;
        if self.focus_text {
            edit.request_focus();
            self.focus_text = false;
        } else if edit.lost_focus() {
            self.finish_text();
        }
    }

    fn close_dialog(&mut self, ctx: &egui::Context) {
        let modal = egui::Modal::new(Id::unique("unsaved")).show(ctx, |ui| {
            ui.heading(t!("unsaved-title"));
            ui.label(t!("unsaved-body"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(t!("save-as")).clicked() {
                    self.request = Some(Request::Save { then_close: true });
                }
                if ui.button(t!("close-anyway")).clicked() {
                    self.close(ctx);
                }
                if ui.button(t!("keep-editing")).clicked() {
                    self.confirm_close = false;
                }
            });
        });
        if modal.should_close() {
            self.confirm_close = false;
        }
    }

    fn close(&mut self, ctx: &egui::Context) {
        self.closing = true;
        self.confirm_close = false;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
}

impl eframe::App for Editor {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.first_frame {
            // Lancée par le plugin, la fenêtre vient au premier plan.
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            self.first_frame = false;
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty && !self.closing {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm_close = true;
        }
        self.refresh_texture();
        self.shortcuts(&ctx);
        egui::Panel::top("tools").show(ui, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(2.0);
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            let message = self.status.as_ref().filter(|(_, at)| at.elapsed() < STATUS).map(|(m, _)| m.clone());
            match message {
                Some(message) => {
                    ui.label(message);
                    ctx.request_repaint_after(STATUS);
                }
                None => {
                    ui.weak(t!(&format!("hint-{}", self.tool.id())));
                }
            }
        });
        egui::CentralPanel::default().show(ui, |ui| self.canvas(ui));
        if self.confirm_close {
            self.close_dialog(&ctx);
        }
        match self.request.take() {
            Some(Request::Copy) => self.copy(),
            Some(Request::Save { then_close }) => {
                if self.save_as(frame) && then_close {
                    self.close(&ctx);
                }
            }
            None => {}
        }
    }
}

/// Icône d'un bouton de la barre d'outils.
#[derive(Clone, Copy)]
enum Icon {
    Tool(Tool),
    /// Épaisseur : 0 fin, 1 moyen, 2 épais.
    Size(usize),
    Undo,
    Redo,
    Copy,
    Save,
}

/// Bouton à icône : enfoncé s'il est `on`, grisé sans `enabled` ; `tip` en infobulle.
fn icon_button(ui: &mut Ui, icon: Icon, on: bool, enabled: bool, tip: &str) -> egui::Response {
    let button = egui::Button::selectable(on, "").min_size(vec2(28.0, 28.0));
    let response = ui.add_enabled(enabled, button).on_hover_text(tip).on_disabled_hover_text(tip);
    let color = if enabled { ui.style().interact_selectable(&response, on).fg_stroke.color } else { ui.visuals().weak_text_color() };
    paint_icon(ui.painter(), Rect::from_center_size(response.rect.center(), vec2(16.0, 16.0)), icon, color);
    response
}

/// Dessine `icon` au trait dans `r` (16 × 16 points, comme les icônes des cartes de Pooka).
fn paint_icon(painter: &egui::Painter, r: Rect, icon: Icon, color: Color32) {
    let p = |x: f32, y: f32| r.min + vec2(x, y) * (r.width() / 16.0);
    let pen = Stroke::new(1.5, color);
    let line = |points: &[(f32, f32)]| Paint::line(points.iter().map(|&(x, y)| p(x, y)).collect(), pen);
    let closed = |points: &[(f32, f32)]| Paint::closed_line(points.iter().map(|&(x, y)| p(x, y)).collect(), pen);
    let shapes = match icon {
        Icon::Tool(Tool::Select) => vec![closed(&[(4.0, 2.0), (4.0, 13.5), (7.0, 10.5), (9.5, 15.0), (11.2, 14.2), (8.8, 9.6), (12.8, 9.4)])],
        Icon::Tool(Tool::Crop) => vec![line(&[(4.0, 1.0), (4.0, 12.0), (15.0, 12.0)]), line(&[(1.0, 4.0), (12.0, 4.0), (12.0, 15.0)])],
        Icon::Tool(Tool::Arrow) => vec![line(&[(2.5, 13.5), (13.5, 2.5)]), line(&[(7.0, 2.5), (13.5, 2.5), (13.5, 9.0)])],
        Icon::Tool(Tool::Rect) => vec![closed(&[(2.0, 3.5), (14.0, 3.5), (14.0, 12.5), (2.0, 12.5)])],
        Icon::Tool(Tool::Highlight) => vec![
            Paint::rect_filled(Rect::from_min_max(p(1.5, 6.0), p(14.5, 11.0)), CornerRadius::same(1), Color32::from_rgba_unmultiplied(255, 212, 0, 150)),
            line(&[(1.5, 13.5), (14.5, 13.5)]),
        ],
        Icon::Tool(Tool::Text) => vec![line(&[(2.5, 3.0), (13.5, 3.0)]), line(&[(8.0, 3.0), (8.0, 14.0)]), line(&[(5.5, 14.0), (10.5, 14.0)])],
        Icon::Tool(Tool::Blur) => (0..9)
            .map(|i| {
                let (x, y) = ((i % 3) as f32 * 4.5 + 1.5, (i / 3) as f32 * 4.5 + 1.5);
                let alpha = [0.9, 0.35, 0.65, 0.35, 0.75, 0.25, 0.6, 0.3, 0.85][i];
                Paint::rect_filled(Rect::from_min_max(p(x, y), p(x + 4.0, y + 4.0)), CornerRadius::ZERO, color.gamma_multiply(alpha))
            })
            .collect(),
        Icon::Tool(Tool::Marker) => vec![
            Paint::circle_stroke(p(8.0, 8.0), r.width() * 6.5 / 16.0, pen),
            Paint::line_segment([p(8.5, 4.5), p(8.5, 11.5)], pen),
            Paint::line_segment([p(6.5, 6.0), p(8.5, 4.5)], pen),
        ],
        Icon::Size(level) => vec![Paint::line_segment([p(2.0, 8.0), p(14.0, 8.0)], Stroke::new([1.5, 3.0, 5.0][level.min(2)], color))],
        Icon::Undo => vec![line(&[(13.0, 13.0), (13.0, 9.0), (11.5, 6.8), (9.0, 6.0), (3.5, 6.0)]), line(&[(6.5, 3.0), (3.5, 6.0), (6.5, 9.0)])],
        Icon::Redo => vec![line(&[(3.0, 13.0), (3.0, 9.0), (4.5, 6.8), (7.0, 6.0), (12.5, 6.0)]), line(&[(9.5, 3.0), (12.5, 6.0), (9.5, 9.0)])],
        Icon::Copy => vec![
            closed(&[(5.0, 5.0), (14.0, 5.0), (14.0, 14.0), (5.0, 14.0)]),
            line(&[(11.0, 5.0), (11.0, 2.0), (2.0, 2.0), (2.0, 11.0), (5.0, 11.0)]),
        ],
        Icon::Save => vec![
            closed(&[(2.0, 2.0), (11.5, 2.0), (14.0, 4.5), (14.0, 14.0), (2.0, 14.0)]),
            line(&[(5.0, 2.0), (5.0, 5.5), (10.5, 5.5), (10.5, 2.0)]),
            closed(&[(4.5, 9.0), (11.5, 9.0), (11.5, 14.0), (4.5, 14.0)]),
        ],
    };
    painter.extend(shapes);
}

/// Taille de départ de la fenêtre pour une image : assez pour la montrer, sans déborder d'un
/// écran courant.
pub fn window_size(width: u32, height: u32) -> Vec2 {
    vec2((width as f32 + 32.0).clamp(760.0, 1400.0), (height as f32 + 120.0).clamp(480.0, 920.0))
}
