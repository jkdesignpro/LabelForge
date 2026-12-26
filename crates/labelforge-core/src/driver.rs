//! Printing through the printer's own driver, without a print dialog.
//!
//! For printers that have no label language LabelForge speaks: office and
//! colour printers, and the Rebo SMS-R1. macOS and Linux send a PDF to the
//! print queue; Windows draws vectors on the driver (GDI), so text, barcodes
//! and cut lines stay sharp.

use crate::printer::Printer;

/// Pages for one print job.
pub struct Job<'a> {
    pub title: &'a str,
    /// One SVG per page.
    pub pages: &'a [String],
    pub width_mm: f64,
    pub height_mm: f64,
    /// Windows: write what the driver would send to the printer to this file.
    pub to_file: &'a str,
    /// Print on both sides. `Off` leaves the choice to the driver's own
    /// settings, as before.
    pub duplex: Duplex,
}

/// Printing on both sides: the edge of the paper that the page turns about.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Duplex {
    #[default]
    Off,
    LongEdge,
    ShortEdge,
}

/// Paper names that drivers know, so sheets do not count as custom sizes.
fn paper(w: f64, h: f64) -> Option<(&'static str, i16)> {
    let is = |a: f64, b: f64| (w - a).abs() < 1.0 && (h - b).abs() < 1.0;
    if is(210.0, 297.0) {
        Some(("A4", 9))
    } else if is(215.9, 279.4) {
        Some(("Letter", 1))
    } else {
        None
    }
}

/// Collapse a job of identical pages to one page and a number of copies.
fn copies<'a>(job: &Job<'a>) -> (&'a [String], usize) {
    let pages = job.pages;
    // Copies of one page would all be fronts.
    if job.duplex == Duplex::Off && pages.len() > 1 && pages.iter().all(|p| *p == pages[0]) { (&pages[..1], pages.len()) } else { (pages, 1) }
}

#[cfg(not(windows))]
pub fn print(p: &Printer, job: &Job) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    if p.model == "sms-r1" {
        return Err("Rebo's SMS-R1 driver is for Windows only. Print from LabelForge on the Windows computer that has the driver.".into());
    }
    let (pages, n) = copies(job);
    let pdf = crate::raster::pdf(pages)?;
    let mut child = Command::new("lp")
        .args(lp_args(p, job, n))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot run lp (CUPS): {e}"))?;
    child.stdin.take().unwrap().write_all(&pdf).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(format!("Printer '{}': {}", p.queue, String::from_utf8_lossy(&out.stderr).trim())) }
}

#[cfg(not(windows))]
fn lp_args(p: &Printer, job: &Job, copies: usize) -> Vec<String> {
    let media = match paper(job.width_mm, job.height_mm) {
        Some((name, _)) => name.to_string(),
        None => format!("Custom.{}x{}mm", crate::render::num(job.width_mm), crate::render::num(job.height_mm)),
    };
    let mut args = ["-d", &p.queue, "-t", job.title, "-n", &copies.to_string(), "-o", &format!("media={media}"), "-o", "print-scaling=none"].map(String::from).to_vec();
    match job.duplex {
        Duplex::Off => {}
        Duplex::LongEdge => args.extend(["-o", "sides=two-sided-long-edge"].map(String::from)),
        Duplex::ShortEdge => args.extend(["-o", "sides=two-sided-short-edge"].map(String::from)),
    }
    args
}

/// Show the driver's own settings window and return the choices, to be kept
/// in [`Printer::driver_settings`]. `None` if cancelled.
#[cfg(not(windows))]
pub fn settings_dialog(_p: &Printer) -> Result<Option<String>, String> {
    Err("Driver settings can only be opened on Windows. On this computer, set the printer's defaults in the system's printer settings.".into())
}

#[cfg(windows)]
pub use win::{print, settings_dialog};

#[cfg(windows)]
mod win {
    use super::*;
    use crate::printer::winspool::*;
    use crate::vector::{self, Drawing, Item, Rgb};
    use resvg::tiny_skia::{FillRule, Path, PathSegment, Point};
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    type Hdc = *mut c_void;

    #[repr(C)]
    struct DocInfo {
        size: i32,
        name: *const u16,
        output: *const u16,
        datatype: *const u16,
        kind: u32,
    }

    #[repr(C)]
    struct Pt {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct XForm {
        m11: f32,
        m12: f32,
        m21: f32,
        m22: f32,
        dx: f32,
        dy: f32,
    }

    #[repr(C)]
    pub struct BitmapHeader {
        pub size: u32,
        pub width: i32,
        pub height: i32,
        pub planes: u16,
        pub bits: u16,
        pub compression: u32,
        pub image_size: u32,
        pub x_ppm: i32,
        pub y_ppm: i32,
        pub used: u32,
        pub important: u32,
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateDCW(driver: *const u16, device: *const u16, port: *const u16, devmode: *const c_void) -> Hdc;
        pub fn DeleteDC(dc: Hdc) -> i32;
        fn GetDeviceCaps(dc: Hdc, index: i32) -> i32;
        fn StartDocW(dc: Hdc, info: *const DocInfo) -> i32;
        fn EndDoc(dc: Hdc) -> i32;
        fn AbortDoc(dc: Hdc) -> i32;
        fn StartPage(dc: Hdc) -> i32;
        fn EndPage(dc: Hdc) -> i32;
        fn SaveDC(dc: Hdc) -> i32;
        fn RestoreDC(dc: Hdc, saved: i32) -> i32;
        fn SetGraphicsMode(dc: Hdc, mode: i32) -> i32;
        fn SetWorldTransform(dc: Hdc, x: *const XForm) -> i32;
        fn SetPolyFillMode(dc: Hdc, mode: i32) -> i32;
        fn BeginPath(dc: Hdc) -> i32;
        fn EndPath(dc: Hdc) -> i32;
        fn CloseFigure(dc: Hdc) -> i32;
        fn FillPath(dc: Hdc) -> i32;
        fn StrokePath(dc: Hdc) -> i32;
        fn SelectClipPath(dc: Hdc, mode: i32) -> i32;
        fn MoveToEx(dc: Hdc, x: i32, y: i32, old: *mut Pt) -> i32;
        fn LineTo(dc: Hdc, x: i32, y: i32) -> i32;
        fn PolyBezierTo(dc: Hdc, pts: *const Pt, n: u32) -> i32;
        fn CreateSolidBrush(color: u32) -> *mut c_void;
        fn CreatePen(style: i32, width: i32, color: u32) -> *mut c_void;
        pub fn SelectObject(dc: Hdc, obj: *mut c_void) -> *mut c_void;
        pub fn DeleteObject(obj: *mut c_void) -> i32;
        fn StretchDIBits(dc: Hdc, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32, bits: *const c_void, info: *const BitmapHeader, usage: u32, rop: u32) -> i32;
    }

    const LOGPIXELSX: i32 = 88;
    const LOGPIXELSY: i32 = 90;
    const PHYSICALOFFSETX: i32 = 112;
    const PHYSICALOFFSETY: i32 = 113;
    const DM_OUT_BUFFER: u32 = 2;
    const DM_IN_PROMPT: u32 = 4;
    const DM_IN_BUFFER: u32 = 8;

    fn last_error(what: &str) -> String {
        format!("{what}: {}", std::io::Error::last_os_error())
    }

    /// An open printer with the driver's settings record (DEVMODE).
    struct Open {
        name: Vec<u16>,
        handle: *mut c_void,
        /// u64 keeps the record aligned.
        devmode: Vec<u64>,
        bytes: usize,
    }

    impl Drop for Open {
        fn drop(&mut self) {
            unsafe { ClosePrinter(self.handle) };
        }
    }

    impl Open {
        fn new(p: &Printer) -> Result<Open, String> {
            let name = wide(&p.queue);
            let mut handle = null_mut();
            unsafe {
                if OpenPrinterW(name.as_ptr(), &mut handle, null()) == 0 {
                    return Err(last_error(&format!("Cannot open printer '{}'", p.queue)));
                }
                let mut o = Open { name, handle, devmode: Vec::new(), bytes: 0 };
                let n = DocumentPropertiesW(null_mut(), handle, o.name.as_ptr(), null_mut(), null(), 0);
                if n < 80 {
                    return Err(last_error(&format!("Printer '{}' gave no settings", p.queue)));
                }
                o.devmode = vec![0u64; (n as usize).div_ceil(8)];
                if o.document_properties(DM_OUT_BUFFER, false) < 0 {
                    return Err(last_error(&format!("Printer '{}' gave no settings", p.queue)));
                }
                o.bytes = o.u16_at(68) as usize + o.u16_at(70) as usize;
                if !p.driver_settings.is_empty() {
                    let saved = unhex(&p.driver_settings).filter(|s| s.len() == o.bytes && s[66..72] == o.raw()[66..72]);
                    let saved = saved.ok_or("The saved driver settings are from another driver version. Open the driver settings again in Printers.")?;
                    o.raw_mut()[..saved.len()].copy_from_slice(&saved);
                    o.document_properties(DM_IN_BUFFER | DM_OUT_BUFFER, true);
                }
                Ok(o)
            }
        }

        fn raw(&self) -> &[u8] {
            unsafe { std::slice::from_raw_parts(self.devmode.as_ptr() as *const u8, self.devmode.len() * 8) }
        }

        fn raw_mut(&mut self) -> &mut [u8] {
            unsafe { std::slice::from_raw_parts_mut(self.devmode.as_mut_ptr() as *mut u8, self.devmode.len() * 8) }
        }

        fn u16_at(&self, at: usize) -> u16 {
            u16::from_le_bytes([self.raw()[at], self.raw()[at + 1]])
        }

        fn set(&mut self, at: usize, v: i16, field: u32) {
            let r = self.raw_mut();
            r[at..at + 2].copy_from_slice(&v.to_le_bytes());
            let f = u32::from_le_bytes(r[72..76].try_into().unwrap()) | field;
            r[72..76].copy_from_slice(&f.to_le_bytes());
        }

        fn document_properties(&mut self, mode: u32, input: bool) -> i32 {
            let out = self.devmode.as_mut_ptr() as *mut u8;
            let inp = if input { out as *const u8 } else { null() };
            unsafe { DocumentPropertiesW(null_mut(), self.handle, self.name.as_ptr(), out, inp, mode) }
        }

        /// Ask for a page size (and copies, if the driver can repeat pages),
        /// and for both sides when the label has a back.
        fn page(&mut self, w_mm: f64, h_mm: f64, copies: usize, duplex: Duplex) -> bool {
            const DUPLEX: u32 = 0x1000;
            const ORIENTATION: u32 = 1;
            const PAPERSIZE: u32 = 2;
            const PAPERLENGTH: u32 = 4;
            const PAPERWIDTH: u32 = 8;
            const COPIES: u32 = 0x100;
            const DC_COPIES: u16 = 18;
            let tenths = |mm: f64| (mm * 10.0).round().clamp(1.0, i16::MAX as f64) as i16;
            self.set(76, 1, ORIENTATION);
            match paper(w_mm, h_mm) {
                Some((_, id)) => self.set(78, id, PAPERSIZE),
                None => {
                    self.set(78, 256, PAPERSIZE);
                    self.set(80, tenths(h_mm), PAPERLENGTH);
                    self.set(82, tenths(w_mm), PAPERWIDTH);
                }
            }
            let max = unsafe { DeviceCapabilitiesW(self.name.as_ptr(), null(), DC_COPIES, null_mut(), null()) };
            let repeat = copies > 1 && max as i64 >= copies as i64;
            self.set(86, if repeat { copies as i16 } else { 1 }, COPIES);
            match duplex {
                Duplex::Off => {}
                // DMDUP_VERTICAL and DMDUP_HORIZONTAL.
                Duplex::LongEdge => self.set(94, 2, DUPLEX),
                Duplex::ShortEdge => self.set(94, 3, DUPLEX),
            }
            self.document_properties(DM_IN_BUFFER | DM_OUT_BUFFER, true);
            repeat
        }
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|v| format!("{v:02x}")).collect()
    }

    fn unhex(s: &str) -> Option<Vec<u8>> {
        (s.len() % 2 == 0 && s.is_ascii()).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect())?
    }

    pub fn settings_dialog(p: &Printer) -> Result<Option<String>, String> {
        // Settings from an older driver are dropped: this is where they are renewed.
        let mut o = Open::new(p).or_else(|_| Open::new(&Printer { driver_settings: String::new(), ..p.clone() }))?;
        const IDOK: i32 = 1;
        match o.document_properties(DM_IN_BUFFER | DM_OUT_BUFFER | DM_IN_PROMPT, true) {
            IDOK => Ok(Some(hex(&o.raw()[..o.bytes]))),
            n if n < 0 => Err(last_error("Driver settings")),
            _ => Ok(None),
        }
    }

    pub fn print(p: &Printer, job: &Job) -> Result<(), String> {
        let sms = p.model == "sms-r1";
        let mut o = Open::new(p)?;
        let (pages, n) = copies(job);
        let repeat = o.page(job.width_mm, job.height_mm, n, job.duplex);
        let pages = if repeat { pages } else { job.pages };
        unsafe {
            let dc = CreateDCW(wide("WINSPOOL").as_ptr(), o.name.as_ptr(), null(), o.devmode.as_ptr() as *const c_void);
            if dc.is_null() {
                return Err(last_error(&format!("Printer '{}'", p.queue)));
            }
            let title = wide(job.title);
            let file = wide(job.to_file);
            let info = DocInfo { size: std::mem::size_of::<DocInfo>() as i32, name: title.as_ptr(), output: if job.to_file.is_empty() { null() } else { file.as_ptr() }, datatype: null(), kind: 0 };
            let mut result = Ok(());
            if StartDocW(dc, &info) <= 0 {
                result = Err(last_error(&format!("Printer '{}'", p.queue)));
            } else {
                let dpi = (GetDeviceCaps(dc, LOGPIXELSX) as f64, GetDeviceCaps(dc, LOGPIXELSY) as f64);
                let origin = (GetDeviceCaps(dc, PHYSICALOFFSETX), GetDeviceCaps(dc, PHYSICALOFFSETY));
                for svg in pages {
                    result = vector::drawing(svg, dpi.0).and_then(|d| {
                        let d = if sms { crate::sms_r1::to_ribbons(d) } else { d };
                        if StartPage(dc) <= 0 {
                            return Err(last_error("Printer page"));
                        }
                        draw(dc, &d, dpi, origin, NUDGE);
                        if EndPage(dc) <= 0 { Err(last_error("Printer page")) } else { Ok(()) }
                    });
                    if result.is_err() {
                        break;
                    }
                }
                if result.is_ok() {
                    if EndDoc(dc) <= 0 {
                        result = Err(last_error("Printer"));
                    }
                } else {
                    AbortDoc(dc);
                }
            }
            DeleteDC(dc);
            result
        }
    }

    /// GDI puts whole coordinates in the middle of a dot, the drawing puts them
    /// on its edge. Measured on Windows: 3.96% of a test label differs without
    /// this shift, 0.98% with it. (Wine has no such offset.)
    const NUDGE: f32 = 0.5;

    /// Steps per device dot, so outlines keep more detail than whole dots.
    const FINE: f64 = 16.0;

    fn colorref(c: Rgb) -> u32 {
        c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16
    }

    pub unsafe fn draw(dc: Hdc, d: &Drawing, dpi: (f64, f64), origin: (i32, i32), nudge: f32) {
        const GM_ADVANCED: i32 = 2;
        const RGN_AND: i32 = 1;
        let k = (dpi.0 / 25.4 * FINE, dpi.1 / 25.4 * FINE);
        let at = |p: Point| Pt { x: (p.x as f64 * k.0).round() as i32, y: (p.y as f64 * k.1).round() as i32 };
        let whole = SaveDC(dc);
        SetGraphicsMode(dc, GM_ADVANCED);
        let fine = |dc| {
            let s = (1.0 / FINE) as f32;
            SetWorldTransform(dc, &XForm { m11: s, m12: 0.0, m21: 0.0, m22: s, dx: -origin.0 as f32 - nudge, dy: -origin.1 as f32 - nudge });
        };
        fine(dc);
        let trace = |path: &Path| {
            BeginPath(dc);
            let mut last = Pt { x: 0, y: 0 };
            let mut last_f = Point::zero();
            for s in path.segments() {
                match s {
                    PathSegment::MoveTo(p) => {
                        last = at(p);
                        last_f = p;
                        MoveToEx(dc, last.x, last.y, null_mut());
                    }
                    PathSegment::LineTo(p) => {
                        last = at(p);
                        last_f = p;
                        LineTo(dc, last.x, last.y);
                    }
                    PathSegment::QuadTo(c, p) => {
                        let third = |a: Point, b: Point| Point::from_xy(a.x + (b.x - a.x) * 2.0 / 3.0, a.y + (b.y - a.y) * 2.0 / 3.0);
                        PolyBezierTo(dc, [at(third(last_f, c)), at(third(p, c)), at(p)].as_ptr(), 3);
                        last_f = p;
                    }
                    PathSegment::CubicTo(a, b, p) => {
                        PolyBezierTo(dc, [at(a), at(b), at(p)].as_ptr(), 3);
                        last_f = p;
                    }
                    PathSegment::Close => {
                        CloseFigure(dc);
                    }
                }
            }
            let _ = last;
            EndPath(dc);
        };
        let fill_mode = |rule: FillRule| {
            SetPolyFillMode(dc, if rule == FillRule::EvenOdd { 1 } else { 2 });
        };
        let mut clips = Vec::new();
        for i in &d.items {
            match i {
                Item::Fill { path, color, rule } => {
                    fill_mode(*rule);
                    trace(path);
                    let brush = CreateSolidBrush(colorref(*color));
                    let old = SelectObject(dc, brush);
                    FillPath(dc);
                    SelectObject(dc, old);
                    DeleteObject(brush);
                }
                Item::Cut { path } => {
                    trace(path);
                    // Width 0 is always one device dot, whatever the scale.
                    let pen = CreatePen(0, 0, colorref(vector::CUT_COLOR));
                    let old = SelectObject(dc, pen);
                    StrokePath(dc);
                    SelectObject(dc, old);
                    DeleteObject(pen);
                }
                Item::Clip { path, rule } => {
                    clips.push(SaveDC(dc));
                    fill_mode(*rule);
                    trace(path);
                    SelectClipPath(dc, RGN_AND);
                }
                Item::Unclip => {
                    if let Some(s) = clips.pop() {
                        RestoreDC(dc, s);
                    }
                }
                Item::Image { x, y, pixels } => {
                    let (w, h) = (pixels.width() as usize, pixels.height() as usize);
                    let row = (w * 3).div_ceil(4) * 4;
                    let mut bits = vec![255u8; row * h];
                    for (n, p) in pixels.pixels().iter().enumerate() {
                        let a = 255 - p.alpha() as u32;
                        let o = n / w * row + n % w * 3;
                        // Blue first; premultiplied, so adding the rest puts it on white.
                        for (j, v) in [p.blue(), p.green(), p.red()].into_iter().enumerate() {
                            bits[o + j] = (v as u32 + a).min(255) as u8;
                        }
                    }
                    let info = BitmapHeader { size: 40, width: w as i32, height: -(h as i32), planes: 1, bits: 24, compression: 0, image_size: 0, x_ppm: 0, y_ppm: 0, used: 0, important: 0 };
                    SetWorldTransform(dc, &XForm { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, dx: 0.0, dy: 0.0 });
                    let sy = dpi.1 / dpi.0;
                    let top = (*y as f64 * sy).round() as i32;
                    const SRCAND: u32 = 0x0088_00C6;
                    // AND keeps what is already under white (empty) parts.
                    StretchDIBits(dc, x - origin.0, top - origin.1, w as i32, (h as f64 * sy).round() as i32, 0, 0, w as i32, h as i32, bits.as_ptr() as *const c_void, &info, 0, SRCAND);
                    fine(dc);
                }
            }
        }
        RestoreDC(dc, whole);
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use resvg::tiny_skia::{Pixmap, PremultipliedColorU8};

        #[link(name = "gdi32")]
        extern "system" {
            fn CreateCompatibleDC(dc: Hdc) -> Hdc;
            fn CreateDIBSection(dc: Hdc, info: *const BitmapHeader, usage: u32, bits: *mut *mut c_void, section: *mut c_void, offset: u32) -> *mut c_void;
        }

        /// Running under Wine, which places dots differently (see [`NUDGE`]).
        fn wine() -> bool {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetModuleHandleA(name: *const u8) -> *mut std::ffi::c_void;
                fn GetProcAddress(module: *mut std::ffi::c_void, name: *const u8) -> *mut std::ffi::c_void;
            }
            unsafe { !GetProcAddress(GetModuleHandleA(c"ntdll.dll".as_ptr().cast()), c"wine_get_version".as_ptr().cast()).is_null() }
        }

        /// Draw on a Windows bitmap and compare with the normal renderer.
        #[test]
        fn gdi_draws_the_same_label() {
            let svg = crate::vector::tests::busy_svg();
            let dpi = 300.0;
            let d = vector::drawing(&svg, dpi).unwrap();
            let want = crate::raster::pixmap(&svg.replace("#ff00ff", "none"), dpi).unwrap();
            let (w, h) = (want.width(), want.height());
            let paint = |nudge: f32| {
                let mut got = Pixmap::new(w, h).unwrap();
                let mut magenta = 0;
                unsafe {
                    let dc = CreateCompatibleDC(null_mut());
                    let info = BitmapHeader { size: 40, width: w as i32, height: -(h as i32), planes: 1, bits: 32, compression: 0, image_size: 0, x_ppm: 0, y_ppm: 0, used: 0, important: 0 };
                    let mut bits = null_mut();
                    let bmp = CreateDIBSection(dc, &info, 0, &mut bits, null_mut(), 0);
                    assert!(!bmp.is_null());
                    let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
                    px.fill(0x00ff_ffff);
                    let old = SelectObject(dc, bmp);
                    draw(dc, &d, (dpi, dpi), (0, 0), nudge);
                    for (out, p) in got.pixels_mut().iter_mut().zip(px.iter()) {
                        let mut c = [(p >> 16) as u8, (p >> 8) as u8, *p as u8];
                        if c == [255, 0, 255] {
                            magenta += 1;
                            c = [255; 3];
                        }
                        *out = PremultipliedColorU8::from_rgba(c[0], c[1], c[2], 255).unwrap();
                    }
                    SelectObject(dc, old);
                    DeleteObject(bmp);
                    DeleteDC(dc);
                }
                (got, magenta)
            };
            // How dark the page is, and where it differs, for each nudge.
            let dark = |p: &Pixmap| p.pixels().iter().map(|x| 255 - x.green() as u64).sum::<u64>() / 255;
            let mut report = format!("normal renderer: {} dark dots\n", dark(&want));
            for n in [0.0, 0.25, 0.5, 0.75] {
                let (g, _) = paint(n);
                report += &format!("nudge {n}: {:.2}% differs, {} dark dots\n", crate::vector::tests::difference(&g, &want) * 100.0, dark(&g));
            }
            let (got, magenta) = paint(if wine() { 0.0 } else { NUDGE });
            // The cut line is one dot wide all round the 98 x 48 mm outline.
            let round = 2.0 * (98.0 + 48.0) / 25.4 * dpi;
            assert!((magenta as f64 / round - 1.0).abs() < 0.05, "{magenta} cut dots, expected about {round}");
            // GDI has no soft edges, so edge pixels differ a little.
            let diff = crate::vector::tests::difference(&got, &want);
            if diff >= 0.02 {
                for y in 0..40 {
                    for x in 0..100 {
                        let cell = |p: &Pixmap| (0..h / 40).flat_map(|j| (0..w / 100).map(move |i| (i, j))).filter(|(i, j)| p.pixel(x * w / 100 + i, y * h / 40 + j).is_some_and(|c| c.green() < 128)).count() as i32;
                        let v = cell(&got) - cell(&want);
                        report.push(if v > 8 { '+' } else if v < -8 { '-' } else { '.' });
                    }
                    report.push('\n');
                }
            }
            assert!(diff < 0.02, "{:.2}% differs\n{report}", diff * 100.0);
            eprintln!("{report}");
        }

        /// Print to a file through a real driver, where Windows has one.
        #[test]
        fn prints_through_a_driver() {
            let queue = "Microsoft Print to PDF";
            if !crate::printer::list_queues().iter().any(|q| q == queue) {
                eprintln!("skipped: '{queue}' is not installed");
                return;
            }
            let p = Printer { language: "driver".into(), connection: "queue".into(), queue: queue.into(), ..Default::default() };
            let pages = [crate::vector::tests::busy_svg(), crate::vector::tests::busy_svg().replace("Part", "Item")];
            // The second time both sides are asked for, which this driver cannot do: it must still print.
            for (n, duplex) in [Duplex::Off, Duplex::LongEdge].into_iter().enumerate() {
                let out = std::env::temp_dir().join(format!("lf-driver-{}-{n}.pdf", std::process::id()));
                let _ = std::fs::remove_file(&out);
                print(&p, &Job { title: "LabelForge test", pages: &pages, width_mm: 100.0, height_mm: 50.0, to_file: &out.display().to_string(), duplex }).unwrap();
                // The spooler writes the file after the job is accepted.
                let start = std::time::Instant::now();
                loop {
                    let b = std::fs::read(&out).unwrap_or_default();
                    if b.starts_with(b"%PDF") && b.windows(5).any(|w| w == b"%%EOF") {
                        break;
                    }
                    assert!(start.elapsed().as_secs() < 60, "no PDF after 60 s ({} bytes)", b.len());
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                let _ = std::fs::remove_file(&out);
            }
        }

        #[test]
        fn settings_text() {
            assert_eq!(unhex(&hex(&[0, 255, 16])), Some(vec![0, 255, 16]));
            assert_eq!(unhex("0"), None);
            assert_eq!(unhex("zz"), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_pages_are_copies() {
        let p = |s: &str| s.to_string();
        let job = |pages, duplex| Job { title: "T", pages, width_mm: 100.0, height_mm: 50.0, to_file: "", duplex };
        let same = [p("a"), p("a"), p("a"), p("a")];
        assert_eq!(copies(&job(&same, Duplex::Off)).1, 4);
        let two = [p("a"), p("b")];
        assert_eq!(copies(&job(&two, Duplex::Off)).0.len(), 2);
        // On both sides every page is sent, or the copies would all be fronts.
        assert_eq!(copies(&job(&same, Duplex::LongEdge)), (&same[..], 1));
        assert_eq!(paper(210.0, 297.0).unwrap().0, "A4");
        assert!(paper(100.0, 50.0).is_none());
    }

    #[cfg(not(windows))]
    #[test]
    fn cups_options() {
        let p = Printer { queue: "Office".into(), language: "driver".into(), ..Default::default() };
        let job = |w, h| Job { title: "T", pages: &[], width_mm: w, height_mm: h, to_file: "", duplex: Duplex::Off };
        assert!(lp_args(&p, &job(100.5, 50.0), 3).join(" ").contains("-n 3 -o media=Custom.100.5x50mm"));
        assert!(!lp_args(&p, &job(100.0, 50.0), 1).join(" ").contains("sides"));
        assert!(lp_args(&p, &Job { duplex: Duplex::ShortEdge, ..job(100.0, 50.0) }, 1).join(" ").ends_with("-o sides=two-sided-short-edge"));
        assert!(lp_args(&p, &job(210.0, 297.0), 1).contains(&"media=A4".to_string()));
        let rebo = Printer { model: "sms-r1".into(), ..p };
        assert!(print(&rebo, &job(100.0, 50.0)).unwrap_err().contains("Windows"));
    }
}
