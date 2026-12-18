//! Images en un PDF, une page par image dans l'ordre du dépôt, à côté de la première :
//! `photo.png` → `photo.pdf`. La page a la taille de l'image à 96 ppp (une capture d'écran garde
//! sa taille à l'écran) ; la transparence devient du blanc. Le PDF est écrit à la main : il n'a
//! besoin que d'images (RGB compressé en zlib, comme dans un PNG).

use std::io::Write;
use std::path::PathBuf;

use flate2::write::ZlibEncoder;
use flate2::Compression;

use super::{beside, failed, free_path, stem};

pub const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "webp"];
/// Pixels → points (96 ppp).
const POINTS_PER_PIXEL: f64 = 72.0 / 96.0;
/// Côté le plus grand d'une page que les lecteurs acceptent (200 pouces).
const MAX_POINTS: f64 = 14400.0;

/// Une page : l'image en RGB compressé, et sa taille en pixels.
pub struct Page {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

/// Une image, aplatie sur du blanc.
pub fn page(image: &image::RgbaImage) -> Page {
    let (width, height) = image.dimensions();
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for p in image.pixels() {
        let a = p[3] as u32;
        rgb.extend((0..3).map(|c| ((p[c] as u32 * a + 255 * (255 - a) + 127) / 255) as u8));
    }
    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
    // Écrire dans un Vec ne rate pas.
    let _ = z.write_all(&rgb);
    Page { width, height, data: z.finish().unwrap_or_default() }
}

/// Taille d'une page en points, réduite au besoin à ce que les lecteurs acceptent.
fn points(page: &Page) -> (f64, f64) {
    let (w, h) = (page.width as f64 * POINTS_PER_PIXEL, page.height as f64 * POINTS_PER_PIXEL);
    let k = (MAX_POINTS / w.max(h)).min(1.0);
    (w * k, h * k)
}

/// Le document : catalogue (1), pages (2), puis pour chaque image sa page, son contenu et l'image.
pub fn document(pages: &[Page]) -> Vec<u8> {
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let count = 2 + 3 * pages.len();
    let mut offsets = vec![0; count];
    let mut object = |out: &mut Vec<u8>, num: usize, dict: String, stream: Option<&[u8]>| {
        offsets[num - 1] = out.len();
        out.extend_from_slice(format!("{num} 0 obj\n{dict}\n").as_bytes());
        if let Some(stream) = stream {
            out.extend_from_slice(b"stream\n");
            out.extend_from_slice(stream);
            out.extend_from_slice(b"\nendstream\n");
        }
        out.extend_from_slice(b"endobj\n");
    };
    object(&mut out, 1, "<< /Type /Catalog /Pages 2 0 R >>".into(), None);
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", 3 + 3 * i)).collect();
    object(&mut out, 2, format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()), None);
    for (i, page) in pages.iter().enumerate() {
        let (num, (w, h)) = (3 + 3 * i, points(page));
        let resources = format!("<< /XObject << /Im0 {} 0 R >> >>", num + 2);
        object(&mut out, num, format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.2} {h:.2}] /Resources {resources} /Contents {} 0 R >>", num + 1), None);
        let content = format!("q {w:.2} 0 0 {h:.2} 0 0 cm /Im0 Do Q");
        object(&mut out, num + 1, format!("<< /Length {} >>", content.len()), Some(content.as_bytes()));
        let image = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>",
            page.width,
            page.height,
            page.data.len()
        );
        object(&mut out, num + 2, image, Some(&page.data));
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", count + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", count + 1).as_bytes());
    out
}

/// Le PDF des images `paths`, à côté de la première ; renvoie son chemin.
pub fn convert(paths: &[PathBuf]) -> Result<PathBuf, String> {
    let first = paths.first().ok_or("aucune image")?;
    let pages = paths
        .iter()
        .map(|p: &PathBuf| image::open(p).map(|img| page(&img.to_rgba8())).map_err(|e| failed(p, e)))
        .collect::<Result<Vec<_>, _>>()?;
    let out = free_path(&beside(first), &stem(first), "pdf");
    std::fs::write(&out, document(&pages)).map_err(|e| failed(&out, e))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::path::Path;

    /// Une image rouge de `w` × `h`, à gauche transparente, écrite dans `dir`.
    fn write_png(dir: &Path, name: &str, w: u32, h: u32) -> PathBuf {
        let path = dir.join(name);
        image::RgbaImage::from_fn(w, h, |x, _| image::Rgba([255, 0, 0, if x == 0 { 0 } else { 255 }])).save(&path).unwrap();
        path
    }

    #[test]
    fn transparence_sur_du_blanc() {
        let img = image::RgbaImage::from_raw(2, 1, vec![10, 20, 30, 0, 10, 20, 30, 255]).unwrap();
        let mut rgb = Vec::new();
        flate2::read::ZlibDecoder::new(&page(&img).data[..]).read_to_end(&mut rgb).unwrap();
        assert_eq!(rgb, [255, 255, 255, 10, 20, 30]);
    }

    #[test]
    fn document_bien_forme() {
        let dir = std::env::temp_dir().join(format!("pooka-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (write_png(&dir, "a.png", 4, 3), write_png(&dir, "b.png", 10, 20000));
        let out = convert(&[a, b]).unwrap();
        assert_eq!(out, dir.join("a.pdf"));
        let pdf = std::fs::read(&out).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4") && text.ends_with("%%EOF\n"));
        assert!(text.contains("/Count 2"));
        // 4 × 3 pixels → 3 × 2,25 points ; 10 × 20000 → 7,5 × 15000, réduite à 14400 de haut.
        assert!(text.contains("/MediaBox [0 0 3.00 2.25]"));
        assert!(text.contains("/MediaBox [0 0 7.20 14400.00]"));
        // Chaque entrée de la table des objets pointe sur son objet.
        // (« startxref » contient aussi « xref » : la table est celle qui commence une ligne.)
        // Positions en octets : le texte lu plus haut a remplacé les octets compressés.
        let xref = pdf.windows(6).rposition(|w| w == b"\nxref\n").unwrap() + 1;
        let tail = String::from_utf8(pdf[xref..].to_vec()).unwrap();
        let table: Vec<&str> = tail.lines().skip(3).take(8).collect();
        assert_eq!(table.len(), 8);
        for (i, line) in table.iter().enumerate() {
            let offset: usize = line[..10].parse().unwrap();
            assert!(pdf[offset..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "objet {}", i + 1);
        }
        let startxref: usize = text.lines().rev().nth(1).unwrap().parse().unwrap();
        assert_eq!(startxref, xref);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
