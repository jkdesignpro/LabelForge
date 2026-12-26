//! The label document model. Saved to disk as JSON (`.lfl` files).
//!
//! All positions and sizes are in millimetres. Conversion to printer dots
//! happens only at print time, so one label prints the same at any dpi.

use serde::{Deserialize, Serialize};

/// Newest `.lfl` schema this version reads. Bump when the format changes
/// and add a migration in [`Label::from_json`]. Format 2 = labels with a back
/// side or batch labels (an older LabelForge would print those parts on top
/// of the front); all other labels stay format 1.
pub const SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Label {
    pub schema: u32,
    pub name: String,
    pub width_mm: f64,
    pub height_mm: f64,
    /// Corner radius of the physical label, for the on-screen outline only.
    pub corner_radius_mm: f64,
    /// Printer resolution the label is designed for (used for previews).
    pub dpi: u32,
    pub objects: Vec<Object>,
    pub variables: Vec<Variable>,
    /// Named layers; an object names the one it is on. Drawing order stays
    /// the order of `objects`.
    pub layers: Vec<Layer>,
    /// Where `Field` variables get their values when printing a batch.
    pub data_source: Option<DataSource>,
    /// Sheet stock (several labels per page, e.g. A4 sheets for office
    /// printers). `None` = one label per page (roll printers).
    pub sheet: Option<Sheet>,
    /// RFID labels: the EPC to write, as hex digits; may use variables, e.g.
    /// `{epc}`. Empty = not an RFID label. ZPL printers only, NOT PROVEN.
    pub rfid_epc: String,
    /// Machine with its own rules that the label is made for: `sms-r1` (Rebo
    /// print-and-cut) or empty.
    pub model: String,
    /// SMS-R1: name of the tape the label is printed on (preview colour).
    pub tape: String,
    /// Print on both sides: objects of part `back` go on the other side.
    pub two_sided: bool,
    /// How the sheet is turned over: empty = like a book page (long edge),
    /// `short` = like a notepad (short edge).
    pub flip: String,
    /// Batches in a print run, with a header and an end label.
    pub batch: Batch,
}

/// A print run as one or more batches. A batch can start with a header label
/// (the objects of part `header`) and end with an end label (part `tail`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Batch {
    pub header: bool,
    pub tail: bool,
    /// When a new batch starts: empty = the whole run is one batch, `count`
    /// = after every `count` labels, `change` = when the value called
    /// `field` is not the same as on the label before.
    pub split: String,
    pub count: u32,
    pub field: String,
}

impl Batch {
    /// The label asks for something other than one plain run.
    pub fn active(&self) -> bool {
        self.header || self.tail || !self.split.is_empty()
    }
}

/// A page of labels: `columns` x `rows` labels of the label's size, the first
/// at (`left_mm`, `top_mm`), the next `pitch_x_mm` to the right and
/// `pitch_y_mm` down (pitch = label size + gap).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Sheet {
    /// Stock name, e.g. `Avery L7160`, for the user's reference.
    pub name: String,
    pub page_width_mm: f64,
    pub page_height_mm: f64,
    pub columns: u32,
    pub rows: u32,
    pub left_mm: f64,
    pub top_mm: f64,
    pub pitch_x_mm: f64,
    pub pitch_y_mm: f64,
    /// Fill down each column first instead of across each row.
    pub down_first: bool,
}

impl Sheet {
    pub fn per_page(&self) -> u32 {
        self.columns.max(1) * self.rows.max(1)
    }

    /// Top-left corner of label position `i` (0-based) on a page.
    pub fn position(&self, i: u32) -> (f64, f64) {
        let (c, r) = if self.down_first { (i / self.rows.max(1), i % self.rows.max(1)) } else { (i % self.columns.max(1), i / self.columns.max(1)) };
        (self.left_mm + c as f64 * self.pitch_x_mm, self.top_mm + r as f64 * self.pitch_y_mm)
    }
}

/// A table of records to print from. Passwords and API keys are never stored
/// in the label: database and Odoo sources name a saved connection, whose
/// secret lives in the operating system's keychain.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct DataSource {
    /// `csv`, `excel` (xlsx/xlsm/xls/ods), `sqlite`, `postgres`, `mysql`,
    /// `sqlserver`, `odbc` (Windows: Access, other ODBC drivers) or `odoo`.
    pub kind: String,
    /// File sources: the file. SQLite: the database file.
    pub path: String,
    /// Excel: sheet name (empty = first sheet).
    pub sheet: String,
    /// CSV: delimiter, empty = detect (`,` `;` tab).
    pub delimiter: String,
    /// Databases: saved connection name (see app settings).
    pub connection: String,
    /// Databases: table or view to read (or use `query`).
    pub table: String,
    /// Databases: a SELECT query (overrides `table`).
    pub query: String,
    /// Odoo: model, e.g. `product.product`, `stock.lot`.
    pub model: String,
    /// Odoo: fields to read (empty = sensible defaults for the model).
    pub fields: Vec<String>,
    /// Odoo: search domain as JSON, e.g. `[["default_code","ilike","ABC"]]`.
    pub domain: String,
    /// Only print records where this formula is true (empty = all).
    pub filter: String,
    /// Column holding how many labels to print per record (empty = 1 each).
    pub quantity_column: String,
    /// Maximum records to read (0 = 10 000).
    pub limit: u32,
}

/// A named set of objects that is shown, printed or locked together.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Layer {
    pub name: String,
    /// Shown in the designer.
    pub visible: bool,
    /// Included in prints and exports.
    pub print: bool,
    pub locked: bool,
    /// Print the layer only when this formula is true (empty = always).
    pub condition: String,
}

impl Default for Layer {
    fn default() -> Self {
        Layer { name: String::new(), visible: true, print: true, locked: false, condition: String::new() }
    }
}

impl Default for Label {
    fn default() -> Self {
        Label {
            schema: 1,
            name: "Untitled".into(),
            width_mm: 100.0,
            height_mm: 50.0,
            corner_radius_mm: 2.0,
            dpi: 600,
            objects: Vec::new(),
            variables: Vec::new(),
            layers: Vec::new(),
            data_source: None,
            sheet: None,
            rfid_epc: String::new(),
            model: String::new(),
            tape: String::new(),
            two_sided: false,
            flip: String::new(),
            batch: Batch::default(),
        }
    }
}

impl Label {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("label serialises")
    }

    pub fn from_json(s: &str) -> Result<Label, String> {
        let label: Label = serde_json::from_str(s).map_err(|e| format!("Not a valid LabelForge file: {e}"))?;
        if label.schema > SCHEMA_VERSION {
            return Err(format!(
                "This label was made with a newer LabelForge (format {}). Please update.",
                label.schema
            ));
        }
        Ok(label)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Object {
    pub id: String,
    /// The user's own name for the object (empty = described by its content).
    pub name: String,
    /// Layer the object is on (empty = none).
    pub layer: String,
    /// Shown in the designer only, e.g. a picture of pre-printed stock.
    pub no_print: bool,
    pub x_mm: f64,
    pub y_mm: f64,
    pub w_mm: f64,
    pub h_mm: f64,
    /// Rotation in degrees, clockwise, about the object's centre.
    pub rotation: f64,
    pub locked: bool,
    /// Print this object only when the formula is true (empty = always),
    /// e.g. `material = "303"` or `NOT EMPTY(lot)`.
    pub condition: String,
    /// Position relative to another object instead of fixed X/Y.
    pub anchor: Option<Anchor>,
    /// Objects with the same group name are selected and moved together.
    pub group: String,
    /// Which part of the label the object is on: empty = the front, `back`,
    /// `header` (batch header label) or `tail` (batch end label).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub part: String,
    pub kind: Kind,
}

/// Relative positioning. The anchored object's X/Y are then offsets from the
/// target. If the target is hidden by its condition, the anchored object
/// takes the target's place (so the layout closes up).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Anchor {
    pub to: String,
    /// `right` (place to the right of the target), `left` (align left
    /// edges) or `none` (keep own X).
    pub horizontal: String,
    /// `below`, `top` (align top edges) or `none`.
    pub vertical: String,
}

impl Default for Anchor {
    fn default() -> Self {
        Anchor { to: String::new(), horizontal: "none".into(), vertical: "below".into() }
    }
}

impl Default for Object {
    fn default() -> Self {
        Object {
            id: String::new(),
            name: String::new(),
            layer: String::new(),
            no_print: false,
            x_mm: 5.0,
            y_mm: 5.0,
            w_mm: 30.0,
            h_mm: 10.0,
            rotation: 0.0,
            locked: false,
            condition: String::new(),
            anchor: None,
            group: String::new(),
            part: String::new(),
            kind: Kind::Text(Text::default()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind {
    Text(Text),
    Rect(Shape),
    Ellipse(Shape),
    /// A line from the object's top-left corner to its bottom-right corner.
    Line(Shape),
    /// A shape of its own: outline `d` drawn in a 100 x 100 square that is
    /// stretched over the object's box.
    Path {
        /// SVG path data with absolute M, L, H, V, C, Q and Z only.
        d: String,
        #[serde(flatten)]
        shape: Shape,
    },
    Barcode(Barcode),
    /// An image. `data_uri` is embedded in the label file. `path` (optional)
    /// is a file path that may use variables, e.g. `P:\photos\{part}.png`:
    /// the picture is read from disk for each label (variable picture), and
    /// `data_uri` is only a placeholder for the designer.
    Image {
        data_uri: String,
        #[serde(default)]
        path: String,
    },
    Table(Table),
}

/// A grid of text cells that fills the object's box. Rows are as tall as
/// their text needs; what is left over is shared between them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Table {
    /// The text of each cell, row by row. `{name}` works as in a text.
    pub rows: Vec<Vec<String>>,
    /// Width of each column as a share of the whole, e.g. `[2, 1, 1]`.
    /// Columns without a number get 1.
    pub col_widths: Vec<f64>,
    /// `left`, `center` or `right` for each column; left when not given.
    pub aligns: Vec<Align>,
    pub font: String,
    pub size_pt: f64,
    pub color: String,
    /// The first row is a heading, in bold.
    pub header: bool,
    /// Fill of the heading row; its text is then white. Empty = none.
    pub header_fill: String,
    /// Lines to draw: `all`, `rows` (between rows, and the frame), `outer`
    /// (the frame only) or `none`.
    pub grid: String,
    pub line_mm: f64,
    /// Space between the lines and the text.
    pub pad_mm: f64,
    /// Break the text of a cell into lines to fit its column.
    pub wrap: bool,
    /// Make the text of a cell smaller until it fits its column.
    pub shrink: bool,
}

impl Default for Table {
    fn default() -> Self {
        Table {
            rows: vec![vec!["Item".into(), "Qty".into()], vec!["".into(), "".into()], vec!["".into(), "".into()]],
            col_widths: vec![],
            aligns: vec![],
            font: "Helvetica".into(),
            size_pt: 8.0,
            color: "#000000".into(),
            header: true,
            header_fill: String::new(),
            grid: "all".into(),
            line_mm: 0.25,
            pad_mm: 0.8,
            wrap: true,
            shrink: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Text {
    /// The text. `{name}` is replaced by the value of variable `name`.
    pub text: String,
    pub font: String,
    pub size_pt: f64,
    pub bold: bool,
    pub italic: bool,
    pub align: Align,
    pub color: String,
    /// White text on a filled box.
    pub inverse: bool,
    /// Break lines at word boundaries to fit the box width.
    pub wrap: bool,
    /// Make the font smaller (down to 3 pt) until the text fits the box.
    pub shrink: bool,
    /// Allow `<b>bold</b>`, `<i>italic</i>` and `<u>underline</u>` in the text.
    pub rich: bool,
    /// Line height as a multiple of the font size.
    pub line_spacing: f64,
    pub valign: VAlign,
    /// Text on a circle that fills the object's box: `top` (reads clockwise
    /// over the top), `bottom` (reads left to right along the bottom) or
    /// empty for straight text. For round labels and valve tags.
    pub curve: String,
    /// Each line is an item of a list: `bullet`, `dash` or `number`
    /// (1. 2. 3.). Lines that wrap are indented. Empty = plain text.
    pub list: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum VAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

impl Default for Text {
    fn default() -> Self {
        Text {
            text: "Text".into(),
            font: "Helvetica".into(),
            size_pt: 12.0,
            bold: false,
            italic: false,
            align: Align::Left,
            color: "#000000".into(),
            inverse: false,
            wrap: false,
            shrink: false,
            rich: false,
            line_spacing: 1.2,
            valign: VAlign::Top,
            curve: String::new(),
            list: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Shape {
    pub stroke_mm: f64,
    pub stroke: String,
    /// Fill colour, or empty for no fill.
    pub fill: String,
    /// Corner radius (rectangles only).
    pub radius_mm: f64,
    /// A cut line for print-and-cut machines: never printed, sent as the
    /// machine's cut contour. Not for lines, which are not closed.
    pub cut: bool,
}

impl Default for Shape {
    fn default() -> Self {
        Shape { stroke_mm: 0.3, stroke: "#000000".into(), fill: String::new(), radius_mm: 0.0, cut: false }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Barcode {
    /// Symbology key, e.g. `code128`, `qr`, `gs1_datamatrix`. The full list
    /// with names and example data is [`crate::barcode::SYMBOLOGIES`].
    pub symbology: String,
    /// Data to encode. `{name}` is replaced by the value of variable `name`.
    /// GS1 types take Application Identifiers in brackets, e.g.
    /// `(01)09501101530003(17)261231(10)LOT42`.
    pub data: String,
    /// Print the human-readable text (1D codes).
    pub show_text: bool,
    /// Kept for files from 0.1; the text size now follows the barcode standard.
    pub text_size_pt: f64,
    /// Error correction: QR/Micro QR `L` `M` `Q` `H`; Aztec `1`-`4`;
    /// PDF417 security level `0`-`8`. Empty = automatic.
    pub qr_ecc: String,
    /// PDF417/MicroPDF417 data columns, 0 = automatic.
    pub columns: i32,
    /// MaxiCode mode 2-6 (0 = automatic, mode 4).
    pub maxi_mode: i32,
    /// MaxiCode modes 2/3: postcode, country and service class, e.g. `152382802840001`.
    pub maxi_primary: String,
    /// Include the standard quiet zones inside the object box.
    pub quiet_zone: bool,
    pub color: String,
}

impl Default for Barcode {
    fn default() -> Self {
        Barcode {
            symbology: "code128".into(),
            data: "LF-0001".into(),
            show_text: true,
            text_size_pt: 8.0,
            qr_ecc: "M".into(),
            columns: 0,
            maxi_mode: 0,
            maxi_primary: String::new(),
            quiet_zone: false,
            color: "#000000".into(),
        }
    }
}

/// A named value used in text and barcode data as `{name}`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Variable {
    pub name: String,
    #[serde(flatten)]
    pub source: VarSource,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum VarSource {
    /// A fixed value.
    Fixed { value: String },
    /// Asked for when printing, checked against `rules`.
    Prompt {
        #[serde(default)]
        prompt: String,
        #[serde(default)]
        default: String,
        #[serde(default)]
        rules: InputRules,
    },
    /// Generated from a pattern; see [`crate::pattern`].
    Serial {
        pattern: String,
        #[serde(default = "one")]
        start: i64,
        #[serde(default = "one")]
        step: i64,
    },
    /// A counter shared by every label and computer that uses the same
    /// counter folder, so numbers never repeat. `{SEQ}` in the pattern is
    /// the counter value.
    Global {
        counter: String,
        #[serde(default = "seq_pattern")]
        pattern: String,
        #[serde(default = "one")]
        step: i64,
        /// Start again at 1 every `day`, `week` (ISO), `month` or `year`;
        /// empty = never.
        #[serde(default)]
        reset: String,
    },
    /// Current date/time from a pattern such as `{DD}/{MM}/{YYYY}`,
    /// optionally shifted (e.g. expiry = today + 30 days).
    Date {
        pattern: String,
        #[serde(default)]
        offset_days: i64,
        #[serde(default)]
        offset_months: i64,
    },
    /// Computed with a formula; see [`crate::expr`].
    Formula { expr: String },
    /// A column of the label's data source (CSV, Excel, database, Odoo).
    Field {
        column: String,
        #[serde(default)]
        default: String,
    },
}

/// Checks applied to a prompted value before printing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct InputRules {
    pub required: bool,
    pub min_len: u32,
    /// 0 = no limit.
    pub max_len: u32,
    /// `any`, `digits`, `letters`, `alnum` or `custom` (use `allowed_chars`).
    pub allowed: String,
    pub allowed_chars: String,
    /// Numeric range; both empty = not numeric.
    pub min: String,
    pub max: String,
    /// Pick list: the value must be one of these (shown as a drop-down).
    pub options: Vec<String>,
    pub uppercase: bool,
    /// Offer the last printed value as the default next time (kept per
    /// computer by the app; the core does not use it).
    pub remember: bool,
    /// Take the value from a weighing scale instead of asking: the name of
    /// the scale in the app's settings, or `*` for the first one. The app
    /// reads the scale when the label is printed (see [`crate::scale`]); the
    /// default value is then only a sample for the designer.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scale: String,
    /// Turn the weight into this unit (`g`, `kg`, `lb`, …). Empty = as the
    /// scale sends it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scale_unit: String,
    /// Digits after the decimal point. `None` = as the scale sends it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_decimals: Option<u32>,
}

impl InputRules {
    /// Normalise (upper-case) and check a value. Returns the value to use.
    pub fn check(&self, name: &str, value: &str) -> Result<String, String> {
        let v = if self.uppercase { value.to_uppercase() } else { value.to_string() };
        let len = v.chars().count() as u32;
        if v.trim().is_empty() {
            return if self.required { Err(format!("{name} is required")) } else { Ok(v) };
        }
        if len < self.min_len {
            return Err(format!("{name} needs at least {} characters", self.min_len));
        }
        if self.max_len > 0 && len > self.max_len {
            return Err(format!("{name} allows at most {} characters", self.max_len));
        }
        let ok = |f: &dyn Fn(char) -> bool| v.chars().all(f);
        let good = match self.allowed.as_str() {
            "digits" => ok(&|c| c.is_ascii_digit()),
            "letters" => ok(&|c| c.is_alphabetic()),
            "alnum" => ok(&|c| c.is_alphanumeric()),
            "custom" => ok(&|c| self.allowed_chars.contains(c)),
            _ => true,
        };
        if !good {
            let what = match self.allowed.as_str() {
                "digits" => "digits only".to_string(),
                "letters" => "letters only".to_string(),
                "alnum" => "letters and digits only".to_string(),
                _ => format!("only these characters: {}", self.allowed_chars),
            };
            return Err(format!("{name}: {what}"));
        }
        if !self.min.is_empty() || !self.max.is_empty() {
            let n: f64 = v.trim().parse().map_err(|_| format!("{name} must be a number"))?;
            if let Ok(m) = self.min.parse::<f64>() {
                if n < m {
                    return Err(format!("{name} must be at least {}", self.min));
                }
            }
            if let Ok(m) = self.max.parse::<f64>() {
                if n > m {
                    return Err(format!("{name} must be at most {}", self.max));
                }
            }
        }
        if !self.options.is_empty() && !self.options.iter().any(|o| o == &v) {
            return Err(format!("{name} must be one of: {}", self.options.join(", ")));
        }
        Ok(v)
    }
}

fn seq_pattern() -> String {
    "{SEQ}".into()
}

fn one() -> i64 {
    1
}
