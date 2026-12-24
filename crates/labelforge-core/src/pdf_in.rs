//! PDF pages as pictures: a page becomes an SVG drawing, so it stays sharp
//! at any size and prints at the printer's own resolution.

use hayro_svg::hayro_interpret::InterpreterSettings;
use hayro_svg::hayro_syntax::Pdf;
use hayro_svg::{convert, RenderCache, SvgRenderSettings};
use serde::Serialize;

/// The largest PDF file to read.
pub const MAX_BYTES: usize = 30 * 1024 * 1024;

#[derive(Serialize, Debug)]
pub struct Page {
    /// The page as `data:image/svg+xml;base64,...`.
    pub data_uri: String,
    pub width_mm: f64,
    pub height_mm: f64,
    /// Pages in the file.
    pub pages: usize,
}

/// Page `number` (from 1) of a PDF file as a picture.
pub fn page(data: Vec<u8>, number: usize) -> Result<Page, String> {
    if data.len() > MAX_BYTES {
        return Err("This PDF is larger than 30 MB".into());
    }
    let pdf = Pdf::new(data).map_err(|e| match e {
        hayro_svg::hayro_syntax::LoadPdfError::Decryption(_) => "This PDF is locked with a password. Save a copy without one first.".to_string(),
        _ => "This is not a PDF file, or it is damaged".to_string(),
    })?;
    let pages = pdf.pages();
    let count = pages.len();
    let page = pages.get(number.max(1) - 1).ok_or(format!("The PDF has {count} page{}, there is no page {number}", if count == 1 { "" } else { "s" }))?;
    let (w, h) = page.render_dimensions();
    let svg = convert(page, &RenderCache::new(), &InterpreterSettings::default(), &SvgRenderSettings::default());
    // What cannot be drawn here must not end up on a label.
    let opt = resvg::usvg::Options { fontdb: crate::text::fonts(), ..Default::default() };
    resvg::usvg::Tree::from_str(&svg, &opt).map_err(|e| format!("This PDF page cannot be turned into a picture: {e}"))?;
    const PT: f64 = 25.4 / 72.0;
    Ok(Page { data_uri: format!("data:image/svg+xml;base64,{}", crate::render::base64(svg.as_bytes())), width_mm: w as f64 * PT, height_mm: h as f64 * PT, pages: count })
}

/// Decode standard base64 (the reverse of [`crate::render::base64`]).
pub fn unbase64(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return Err("The file did not arrive whole".into()),
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Label, Object, Shape, Text};
    use std::collections::HashMap;

    #[test]
    fn a_page_becomes_a_picture() {
        // A PDF of our own making: a label with text and a filled box, twice.
        let label = Label {
            width_mm: 60.0,
            height_mm: 30.0,
            objects: vec![
                Object { id: "t".into(), x_mm: 3.0, y_mm: 3.0, w_mm: 50.0, h_mm: 10.0, kind: Kind::Text(Text { text: "PDF {part}".into(), size_pt: 20.0, ..Default::default() }), ..Default::default() },
                Object { id: "r".into(), x_mm: 3.0, y_mm: 16.0, w_mm: 20.0, h_mm: 10.0, kind: Kind::Rect(Shape { fill: "#000000".into(), ..Default::default() }), ..Default::default() },
            ],
            ..Default::default()
        };
        let run = crate::api::RunRequest { label, quantity: 2, inputs: HashMap::from([("part".to_string(), "X-1".to_string())]), ..Default::default() };
        let file = crate::api::pdf(&run).unwrap();
        assert_eq!(unbase64(&crate::render::base64(&file)).unwrap(), file);

        let p = page(file.clone(), 2).unwrap();
        assert_eq!((p.pages, p.width_mm.round(), p.height_mm.round()), (2, 60.0, 30.0));
        assert!(p.data_uri.starts_with("data:image/svg+xml;base64,"));
        // Drawn again, the box is where it was: black inside, white beside it.
        let svg = String::from_utf8(unbase64(&p.data_uri[26..]).unwrap()).unwrap();
        let opt = resvg::usvg::Options { fontdb: crate::text::fonts(), ..Default::default() };
        let tree = resvg::usvg::Tree::from_str(&svg, &opt).unwrap();
        let mut pix = resvg::tiny_skia::Pixmap::new(600, 300).unwrap();
        pix.fill(resvg::tiny_skia::Color::WHITE);
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(600.0 / tree.size().width(), 300.0 / tree.size().height()), &mut pix.as_mut());
        let dark = |x: u32, y: u32| pix.pixel(x, y).unwrap().red() < 128;
        assert!(dark(130, 210) && !dark(330, 210) && !dark(590, 10), "the box is drawn where it was");
        assert!((40..560).any(|x| (30..130).any(|y| dark(x, y))), "the text is drawn");

        assert!(page(file.clone(), 3).unwrap_err().contains("has 2 pages"));
        assert!(page(b"not a pdf".to_vec(), 1).unwrap_err().contains("not a PDF"));
        assert!(unbase64("a$b").is_err());
    }
}
