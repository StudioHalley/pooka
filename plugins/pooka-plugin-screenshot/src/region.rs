//! Sélection d'une zone à la souris, comme l'outil Capture de Windows ou Greenshot. Les écrans,
//! figés au moment du choix, sont montrés assombris en plein écran, une fenêtre par écran ; on
//! encadre la zone en glissant, et elle reprend ses couleurs. Le bouton lâché, la zone est prise
//! dans l'image figée. Échap ou clic droit : abandon.
//!
//! Fenêtres dessinées à la main (crates `winit` et `softbuffer`), dans le fil principal (exigé
//! sous macOS) : Windows, macOS, Linux X11.

use std::num::NonZeroU32;
use std::rc::Rc;

use pooka_i18n::t;

use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Fullscreen, Window, WindowId, WindowLevel};
use xcap::image::{imageops, RgbaImage};

/// Assombrissement de l'écran hors de la zone (sur 256).
const DIM: u32 = 110;
/// Cadre de la zone et réticule (0RGB) : le cyan de pooka.
const BORDER: u32 = 0x3EC0F0;
const CROSSHAIR: u32 = 0x8FD8FF;
/// En dessous, un clic n'est pas une zone : on attend la suivante.
const MIN_SIZE: usize = 4;

/// Un écran figé : sa position sur le bureau (pixels physiques) et son image.
pub struct Frozen {
    pub x: i32,
    pub y: i32,
    pub image: RgbaImage,
}

/// Un rectangle du bureau, en pixels physiques.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Ce qu'on fera de la zone.
#[derive(Clone, Copy, PartialEq)]
pub enum Purpose {
    Capture,
    #[cfg_attr(not(windows), allow(dead_code))]
    Record,
}

/// Demande de sélection, envoyée au fil principal.
pub struct Select(pub Vec<Frozen>, pub Purpose);

/// La zone choisie : son image figée, et sa place sur le bureau.
pub struct Zone {
    pub image: RgbaImage,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub area: Area,
    pub purpose: Purpose,
}

/// Fin de la sélection : la zone, ou `None` si elle est abandonnée.
pub type Done = Box<dyn FnMut(Option<Zone>)>;

struct Screen {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    image: RgbaImage,
    /// Coin de l'écran sur le bureau.
    origin: (i32, i32),
    /// L'image aux dimensions de la fenêtre (`size`), en couleurs et assombrie (0RGB).
    bright: Vec<u32>,
    dim: Vec<u32>,
    size: (u32, u32),
    cursor: Option<(i32, i32)>,
}

/// Glissement en cours sur un écran : point de départ et point courant (pixels de la fenêtre).
struct Drag {
    screen: usize,
    from: (i32, i32),
    to: (i32, i32),
}

pub struct Overlay {
    screens: Vec<Screen>,
    drag: Option<Drag>,
    purpose: Purpose,
    done: Done,
}

impl Overlay {
    pub fn new(done: Done) -> Self {
        Overlay { screens: Vec::new(), drag: None, purpose: Purpose::Capture, done }
    }

    fn open(&mut self, el: &ActiveEventLoop, frozen: Vec<Frozen>) -> Result<(), String> {
        let monitors: Vec<_> = el.available_monitors().collect();
        for f in frozen {
            let Some(monitor) = monitors.iter().find(|m| m.position() == PhysicalPosition::new(f.x, f.y)).cloned() else { continue };
            #[allow(unused_mut)]
            let mut attrs = Window::default_attributes()
                .with_title(t!("region-title"))
                .with_decorations(false)
                .with_resizable(false)
                .with_window_level(WindowLevel::AlwaysOnTop)
                .with_position(monitor.position())
                .with_inner_size(monitor.size())
                .with_fullscreen(Some(Fullscreen::Borderless(Some(monitor))))
                .with_visible(false);
            #[cfg(windows)]
            {
                use winit::platform::windows::WindowAttributesExtWindows;
                attrs = attrs.with_skip_taskbar(true);
            }
            let window = Rc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
            window.set_cursor(CursorIcon::Crosshair);
            let context = softbuffer::Context::new(window.clone()).map_err(|e| e.to_string())?;
            let surface = softbuffer::Surface::new(&context, window.clone()).map_err(|e| e.to_string())?;
            self.screens.push(Screen { window, surface, image: f.image, origin: (f.x, f.y), bright: Vec::new(), dim: Vec::new(), size: (0, 0), cursor: None });
        }
        if self.screens.is_empty() {
            return Err("écrans introuvables".into());
        }
        for s in &self.screens {
            s.window.set_visible(true);
            s.window.request_redraw();
        }
        // Le principal (le premier) prend le clavier, pour Échap.
        self.screens[0].window.focus_window();
        Ok(())
    }

    /// Ferme les fenêtres et rend la zone choisie (ou rien).
    fn finish(&mut self, zone: Option<Zone>) {
        self.screens.clear();
        self.drag = None;
        (self.done)(zone);
    }

    /// Zone du glissement en cours sur l'écran `i`, bornée à sa fenêtre : (x0, y0, x1, y1).
    fn zone(&self, i: usize) -> Option<(usize, usize, usize, usize)> {
        let d = self.drag.as_ref().filter(|d| d.screen == i)?;
        let (w, h) = self.screens[i].size;
        let clamp = |v: i32, max: u32| v.clamp(0, max as i32) as usize;
        let (x0, x1) = (clamp(d.from.0.min(d.to.0), w), clamp(d.from.0.max(d.to.0), w));
        let (y0, y1) = (clamp(d.from.1.min(d.to.1), h), clamp(d.from.1.max(d.to.1), h));
        Some((x0, y0, x1, y1))
    }

    /// La zone choisie, prise dans l'image figée (la fenêtre peut ne pas avoir sa taille).
    fn crop(&self, i: usize, (x0, y0, x1, y1): (usize, usize, usize, usize)) -> Zone {
        let s = &self.screens[i];
        let (sx, sy) = (s.image.width() as f64 / s.size.0 as f64, s.image.height() as f64 / s.size.1 as f64);
        let x = (x0 as f64 * sx).round() as u32;
        let y = (y0 as f64 * sy).round() as u32;
        let w = (((x1 - x0) as f64 * sx).round() as u32).min(s.image.width() - x).max(1);
        let h = (((y1 - y0) as f64 * sy).round() as u32).min(s.image.height() - y).max(1);
        Zone {
            image: imageops::crop_imm(&s.image, x, y, w, h).to_image(),
            area: Area { x: s.origin.0 + x as i32, y: s.origin.1 + y as i32, width: w, height: h },
            purpose: self.purpose,
        }
    }

    fn draw(&mut self, i: usize) {
        let size = self.screens[i].window.inner_size();
        let (Some(nw), Some(nh)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        let s = &mut self.screens[i];
        if s.size != (size.width, size.height) {
            (s.bright, s.dim) = fit(&s.image, size.width, size.height);
            s.size = (size.width, size.height);
        }
        let zone = self.zone(i);
        let s = &mut self.screens[i];
        if s.surface.resize(nw, nh).is_err() {
            return;
        }
        let Ok(mut buf) = s.surface.buffer_mut() else { return };
        buf.copy_from_slice(&s.dim);
        let (w, h) = (size.width as usize, size.height as usize);
        if let Some((x0, y0, x1, y1)) = zone {
            for y in y0..y1 {
                buf[y * w + x0..y * w + x1].copy_from_slice(&s.bright[y * w + x0..y * w + x1]);
            }
            for t in 0..2.min((x1 - x0) / 2).min((y1 - y0) / 2) {
                buf[(y0 + t) * w + x0..(y0 + t) * w + x1].fill(BORDER);
                buf[(y1 - 1 - t) * w + x0..(y1 - 1 - t) * w + x1].fill(BORDER);
                for y in y0..y1 {
                    buf[y * w + x0 + t] = BORDER;
                    buf[y * w + x1 - 1 - t] = BORDER;
                }
            }
        } else if let Some((cx, cy)) = s.cursor.filter(|&(x, y)| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h) {
            let (cx, cy) = (cx as usize, cy as usize);
            buf[cy * w..cy * w + w].fill(CROSSHAIR);
            for y in 0..h {
                buf[y * w + cx] = CROSSHAIR;
            }
        }
        let _ = buf.present();
    }
}

/// L'image aux dimensions `w`×`h` (au plus proche), en couleurs et assombrie, en 0RGB.
fn fit(image: &RgbaImage, w: u32, h: u32) -> (Vec<u32>, Vec<u32>) {
    let (iw, ih) = image.dimensions();
    let n = w as usize * h as usize;
    let (mut bright, mut dim) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for y in 0..h {
        let sy = (y as u64 * ih as u64 / h as u64) as u32;
        for x in 0..w {
            let sx = (x as u64 * iw as u64 / w as u64) as u32;
            let [r, g, b, _] = image.get_pixel(sx, sy).0.map(u32::from);
            bright.push(r << 16 | g << 8 | b);
            dim.push((r * DIM >> 8) << 16 | (g * DIM >> 8) << 8 | b * DIM >> 8);
        }
    }
    (bright, dim)
}

impl ApplicationHandler<Select> for Overlay {
    fn resumed(&mut self, _: &ActiveEventLoop) {}

    fn user_event(&mut self, el: &ActiveEventLoop, Select(frozen, purpose): Select) {
        // Une sélection à la fois : la nouvelle demande remplace celle en cours.
        if !self.screens.is_empty() {
            self.finish(None);
        }
        self.purpose = purpose;
        if let Err(e) = self.open(el, frozen) {
            eprintln!("sélection d'une zone : {e}");
            self.finish(None);
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(i) = self.screens.iter().position(|s| s.window.id() == id) else { return };
        match event {
            WindowEvent::RedrawRequested => self.draw(i),
            WindowEvent::Resized(_) => self.screens[i].window.request_redraw(),
            WindowEvent::CursorMoved { position, .. } => {
                let at = (position.x as i32, position.y as i32);
                self.screens[i].cursor = Some(at);
                if let Some(d) = self.drag.as_mut().filter(|d| d.screen == i) {
                    d.to = at;
                }
                self.screens[i].window.request_redraw();
            }
            WindowEvent::CursorLeft { .. } => {
                self.screens[i].cursor = None;
                self.screens[i].window.request_redraw();
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                if let Some(at) = self.screens[i].cursor {
                    self.drag = Some(Drag { screen: i, from: at, to: at });
                }
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                let Some(screen) = self.drag.as_ref().map(|d| d.screen) else { return };
                match self.zone(screen).filter(|&(x0, y0, x1, y1)| x1 - x0 >= MIN_SIZE && y1 - y0 >= MIN_SIZE) {
                    Some(zone) => {
                        let zone = self.crop(screen, zone);
                        self.finish(Some(zone));
                    }
                    None => {
                        self.drag = None;
                        self.screens[screen].window.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } | WindowEvent::CloseRequested => self.finish(None),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && event.logical_key == Key::Named(NamedKey::Escape) => {
                self.finish(None)
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xcap::image::Rgba;

    #[test]
    fn image_mise_a_la_taille_de_la_fenetre_et_assombrie() {
        let mut image = RgbaImage::new(2, 1);
        image.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        image.put_pixel(1, 0, Rgba([0, 128, 255, 255]));
        let (bright, dim) = fit(&image, 2, 1);
        assert_eq!(bright, [0xFF0000, 0x0080FF]);
        assert_eq!(dim, [(255 * DIM >> 8) << 16, (128 * DIM >> 8) << 8 | 255 * DIM >> 8]);
        // Fenêtre deux fois plus grande : chaque pixel est doublé.
        let (bright, _) = fit(&image, 4, 2);
        assert_eq!(bright, [0xFF0000, 0xFF0000, 0x0080FF, 0x0080FF, 0xFF0000, 0xFF0000, 0x0080FF, 0x0080FF]);
    }
}
