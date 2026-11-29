# LabelForge

Free, open-source label designer and printing software for machine shops and
general use. Design labels with text, barcodes, QR and Data Matrix codes,
shapes and images, fill them from variables and serial patterns, and print to
any printer. Native desktop app for **macOS** (Apple Silicon and Intel),
**Windows** and **Linux**.

LabelForge aims for feature parity with commercial label software such as
NiceLabel 10. That software is a feature reference only: LabelForge has its own
code, design and file format. See [docs/PLAN.md](docs/PLAN.md) for the full
feature list and roadmap.

Licence: [GNU AGPL v3 or later](LICENSE).

## What works in 0.2

- **Labels**: any size, corner radius, printer dpi; roll sizes and A4/Letter
  sheet stock (several labels per page, skip used positions).
- **Objects**: text (wrap, shrink-to-fit, rich text, alignment, inverse),
  rectangle, ellipse, line, images (embedded or a picture file path with
  variables), 30 built-in symbols, and 56 barcode types including QR, Data
  Matrix, GS1-128, GS1 DataBar, PDF417, Aztec and postal codes. Bars are
  snapped to whole printer dots.
- **Designer**: drag, resize, free rotation, multi-select (Shift-click or drag
  a box), align and distribute, group, lock, show-if conditions, anchoring to
  other objects, mm rulers, snap, zoom, undo/redo.
- **Variables**, used as `{name}`: fixed, asked when printing (with input
  rules and pick lists), serial patterns, global counters shared by several
  computers, date/time with offsets, formulas, and data source columns.
- **Serial patterns** with prefix and suffix, e.g. `LF-{YY}{MM}-{SEQ:0000}-A`
  gives `LF-2611-0042-A`. Number, base-36 and letter counters, date tokens, and
  GS1 mod 10, Luhn and mod 43 check digits.
- **Data**: CSV, Excel/ODS, SQLite, PostgreSQL, MySQL/MariaDB, SQL Server,
  ODBC/Access (Windows) and Odoo. Filter records, take the label count from a
  column, tick which records print. Passwords stay in the system keychain.
- **Printing**: the system print dialog (any printer with a driver, sheets,
  colour), or direct ZPL/TSPL to label printers over the network or USB, with
  darkness, speed, offsets, tear/peel/cut and RFID. Every run is logged in the
  print history.
- **Export**: PNG, PDF (whole run) and SVG. Label files are `.lfl` (JSON).

Not yet proven on real hardware: TSPL, cutter/peel modes, RFID, Godex printers
through ZPL emulation, SQL Server, Access and a live Odoo. See the
[roadmap](docs/PLAN.md#releases).

## Install

Download the installer for your system from
[Releases](https://github.com/jkdesignpro/labelforge/releases), or build it yourself.

## Build from source

Needs [Rust](https://rustup.rs) (1.90 or newer) and [Node.js](https://nodejs.org) 20+
(only to run the Tauri build tool).

```sh
git clone https://github.com/jkdesignpro/labelforge
cd labelforge
npm install
npm run build                 # app for this computer
npm run build:mac-universal   # macOS: one app for Apple Silicon + Intel
                              # (first: rustup target add aarch64-apple-darwin x86_64-apple-darwin)
```

The app is written to `target/release/bundle/` (`.app`/`.dmg` on macOS,
`.msi`/`.exe` on Windows, `.deb`/`.AppImage`/`.rpm` on Linux).

Linux needs the WebKitGTK development packages first, e.g. on Ubuntu:
`sudo apt install libwebkit2gtk-4.1-dev librsvg2-dev patchelf libdbus-1-dev`.

Run in development mode with `npm run dev`.

## Usage

1. Start LabelForge and click **Example** to load a machine-shop part tag, or
   **New** for a blank label. Set the label size on the left.
2. Add objects from the **Add** list. Drag them on the label; use the corner grip to
   resize. Edit everything in **Properties** on the right.
3. Add **Variables** and use them in text or barcode data as `{name}`.
   A serial variable with pattern `{part}-{SEQ:0000}` and start 1 gives
   `10098101-0001`, `10098101-0002`, ... when `part` is `10098101`.
4. To print from a list, click **Data → Set up…**, choose CSV, Excel, a
   database or Odoo, and click **Load**. Add a variable of type *Data source
   column*, or use any column directly as `{column}`. Step through records with
   ◀ ▶ to preview them.
5. Click **Print…**, choose a printer, fill in the questions, set the quantity
   (or copies per record), check the first and last label previews, and print.
   *System print dialog* works with any printer: set the paper size to your
   label size. For direct printing, set the printer up once under **Printers…**
   and print a test label.

Sheet labels: pick the stock with the **…** button next to *Stock* on the left.
Always print one test sheet on plain paper and hold it against the labels.

### Example: part tag

[examples/part-tag.lfl](examples/part-tag.lfl) is a 100 × 50 mm tag (and [examples/parts.csv](examples/parts.csv) a small parts list to try data printing with) with a part
number and material asked at print time, today's date, a Code 128 serial
`LF-YYMM-0001`, and a QR code holding `part;serial`.

### Keyboard

| Keys | Action |
|---|---|
| Ctrl/⌘ S, Ctrl/⌘ Shift S | Save, Save as |
| Ctrl/⌘ O | Open |
| Ctrl/⌘ P | Print |
| Ctrl/⌘ Z, Ctrl/⌘ Shift Z | Undo, redo |
| Ctrl/⌘ D | Duplicate |
| Ctrl/⌘ A | Select all |
| Ctrl/⌘ G, Ctrl/⌘ Shift G | Group, ungroup |
| Ctrl/⌘ R, Ctrl/⌘ Shift R | Rotate 90° right, left |
| Shift-click, drag on empty space | Add to selection, box select |
| Delete | Delete selected |
| Arrows, Shift+arrows | Nudge 0.5 mm, 5 mm |

## Project layout

| Path | What |
|---|---|
| `crates/labelforge-core` | Rust engine: label model, barcodes (Zint), patterns, formulas, counters, text layout, rendering, PNG/PDF, printer languages. No UI. |
| `crates/labelforge-data` | Data sources: CSV, spreadsheets, SQL databases, ODBC, Odoo. |
| `src-tauri` | Desktop app (Tauri 2): file dialogs, printing, wiring to the core. |
| `ui` | Designer interface (plain HTML/CSS/JavaScript, no build step). |
| `crates/labelforge-dev` | Small local server to run the UI in a browser for testing. Not shipped. |
| `tools` | Barcode verification scripts. |
| `examples` | Example labels. |
| `docs` | Plan/roadmap and testing notes. |

## Testing

```sh
cargo test -p labelforge-core -p labelforge-data
```

Barcode output is also checked by decoding rendered images with an independent
decoder; see [docs/TESTING.md](docs/TESTING.md).

## Changes

Every change is logged in [CHANGELOG.md](CHANGELOG.md) and released under a new
version number.
