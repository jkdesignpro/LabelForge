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

## What works in 0.13

- **Labels**: any size, corner radius, printer dpi; roll sizes and A4/Letter
  sheet stock (several labels per page, skip used positions); 20 templates to
  start from, plus your own.
- **Label makers** for pipe markers (ASME A13.1, DIN 2403, BS 1710), chemical
  labels (GHS/CLP, 24 languages), safety signs, lockout tags, wire and cable
  labels and terminal strips; see [docs/MAKERS.md](docs/MAKERS.md).
- **Objects**: text (wrap, shrink-to-fit, rich text, alignment, inverse,
  curved round a circle, bullet and numbered lists), tables, rectangle,
  ellipse, line, 17 ready-made shapes, any outline from an SVG file, pictures
  (embedded, a page of a PDF, or a file path with variables),
  and 56 barcode types including QR, Data Matrix, GS1-128, GS1 DataBar,
  PDF417, Aztec and postal codes. Bars are snapped to whole printer dots.
- **Symbols**: 90 built-in (GHS diamonds, safety, protective equipment, handling, shop,
  machine controls, drawing and geometric tolerance symbols), a searchable
  offline library of 7,000+ icons, and your own folders of SVG, PNG or JPEG
  files, on this computer or the network. SVG artwork can be recoloured.
- **Designer**: drag, resize from any side, turn, grid, line-up guides,
  multi-select (align, space out, or change size, font and colour of all),
  group, lock, right-click menu, layers, copy and paste between
  labels (and pictures or text from other programs), print conditions,
  anchoring, rulers, zoom, undo/redo, checks for text that does not fit and
  unsaved work kept after a crash.
- **Variables**, used as `{name}`: fixed, asked when printing (with input
  rules, pick lists and remembered answers), serial patterns, global counters
  shared by several computers (with a daily to yearly restart), date/time with
  offsets, formulas, and data source columns.
- **Serial patterns** with prefix and suffix, e.g. `LF-{YY}{MM}-{SEQ:0000}-A`
  gives `LF-2611-0042-A`. Number, base-36 and letter counters, date tokens, and
  GS1 mod 10, Luhn and mod 43 check digits.
- **Data**: CSV, Excel/ODS, SQLite, PostgreSQL, MySQL/MariaDB, SQL Server,
  ODBC/Access (Windows), Odoo, or a list typed in the label. Filter records, take the label count from a
  column, tick which records print. Passwords stay in the system keychain.
- **Printing**: direct to Zebra (ZPL), Godex (EZPL), TSC (TSPL) and SATO
  (SBPL) printers over the network or USB, with status check (not SATO);
  Honeywell printers through their ZSim2 setting; see
  [docs/PRINTERS.md](docs/PRINTERS.md). Or to any other installed printer
  with one click, or through the system print dialog. Print part of a run,
  and reprint any earlier run with the same numbers from the print history.
- **When a printer cannot print**: a backup printer prints instead, or the
  job waits and prints when the printer works again, and an email tells you;
  see [docs/QUEUE.md](docs/QUEUE.md).
- **Batches and both sides**: a header label before and an end label after
  each batch, batches by number of labels or by a changing value, "3 of 10"
  on every label, and a back with its own design; see
  [docs/BATCHES.md](docs/BATCHES.md).
- **Rebo SMS-R1** print and cut: ribbon and tape colours, cut lines and
  checks; see [docs/SMS-R1.md](docs/SMS-R1.md).
- **Odoo**: a *Print label* button in Odoo 20 on products, lots, transfers,
  locations, contacts and manufacturing orders, printing by itself when a
  transfer or order is done, and printed serial numbers written back. Without
  the app in Odoo, rules in LabelForge print by themselves from any Odoo 14 to
  20, also Odoo Online on the Custom plan; see [docs/ODOO.md](docs/ODOO.md).
- **Print station**: a big, simple screen for the people who print. Pick a
  label, scan a record, print. Labels cannot be changed there.
- **Forms**: build your own print screen for the print station, with fields,
  pick lists, big buttons, tick boxes, dates and weights, that prints one or
  more labels with the answers; see [docs/FORMS.md](docs/FORMS.md).
- **Phone or browser**: a page served by LabelForge prints the labels and
  forms from a phone, a tablet or another computer on the same network, with
  nothing to install. A label with a data source finds its record by a scan
  or by typing; see [docs/PHONE.md](docs/PHONE.md).
- **Scales**: a weight from a scale on the network or a serial port goes
  onto the label, with a Weigh button or by itself when the label prints;
  see [docs/SCALES.md](docs/SCALES.md).
- **Users, versions and approval**: users with passwords and roles; every
  save of a label in the labels folder kept as a version, with what changed;
  production prints only what an approver approved; see
  [docs/USERS.md](docs/USERS.md).
- **Sharing and automation**: use the printers of another computer, print from
  your own software over HTTP, or by dropping a CSV or JSON file in a folder;
  see [docs/AUTOMATION.md](docs/AUTOMATION.md).
- **Export**: PNG, PDF (whole run) and SVG. Label files are `.lfl` (JSON).

**NOT PROVEN** on real hardware or servers yet: the Rebo SMS-R1, EZPL, TSPL,
SATO (SBPL), Honeywell through ZSim2,
cutter/peel modes, RFID, Godex printers through ZPL emulation, printing both
sides through a printer driver, asking a printer if it is ready before a job,
email alerts against a real mail server, weighing scales, the page for phones on a real phone, SQL Server and Access. Odoo is tested with a real Odoo 20 test database, not yet in daily use. See the [roadmap](docs/PLAN.md#releases).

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

1. Start LabelForge and click **New…** to pick a template (such as the
   machine-shop part tag) or a blank label. Set the label size on the left.
2. Add objects from the **Add** list. Drag them on the label; use the handles
   to resize and turn. Double-click text to edit it. Edit everything else in
   **Properties** on the right. **Checks** below it says what needs attention.
3. Add **Variables** and use them in text or barcode data as `{name}`.
   A serial variable with pattern `{part}-{SEQ:0000}` and start 1 gives
   `10098101-0001`, `10098101-0002`, ... when `part` is `10098101`.
4. To print from a list, click **Data → Set up…**, choose CSV, Excel, a
   database or Odoo, and click **Load**. Add a variable of type *Data source
   column*, or use any column directly as `{column}`. Step through records with
   ◀ ▶ to preview them.
5. Click **Print…**, choose a printer, fill in the questions, set the quantity
   (or copies per record), check the first and last label previews, and print.
   Set each label printer up once under **Printers…** and print a test label.
   *System print dialog* works with any printer: set the paper size to your
   label size.
6. For the people who only print: choose the **labels folder** in
   **Settings…**, save labels there, and open **Print station**. With
   **Forms…** you make a print screen of your own for it.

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
| Ctrl/⌘ N, Ctrl/⌘ O | New (templates), open |
| Ctrl/⌘ P | Print |
| Ctrl/⌘ Z, Ctrl/⌘ Shift Z | Undo, redo |
| Ctrl/⌘ C, X, V, D | Copy, cut, paste (also between labels), duplicate |
| Ctrl/⌘ A | Select all |
| Ctrl/⌘ G, Ctrl/⌘ Shift G | Group, ungroup |
| Ctrl/⌘ R, Ctrl/⌘ Shift R | Rotate 90° right, left |
| Shift-click, drag on empty space | Add to selection, box select |
| Delete | Delete selected |
| Arrows, Shift+arrows, Alt+arrows | Nudge 0.5 mm, 5 mm, 0.1 mm |
| Alt while dragging | No snapping |
| Shift while dragging a corner | Keep the proportions (pictures: let go of them) |
| Ctrl/⌘ mouse wheel | Zoom |
| Right-click | Menu for the object or the selection |

## Project layout

| Path | What |
|---|---|
| `crates/labelforge-core` | Rust engine: label model, barcodes (Zint), patterns, formulas, counters, text layout, rendering, PNG/PDF, printer languages and drivers, printer sharing. No UI. |
| `crates/labelforge-data` | Data sources, the watched folder, and every command the interface can ask for. |
| `src-tauri` | Desktop app (Tauri 2): windows, file dialogs, keychain. |
| `ui` | Designer interface (plain HTML/CSS/JavaScript, no build step). |
| `crates/labelforge-dev` | Small local server to run the UI in a browser for testing. Not shipped. |
| `tools` | Barcode and interface tests, icon library builder. |
| `odoo` | The two Odoo apps: labels, and labels for manufacturing. |
| `examples` | Example labels. |
| `docs` | Plan/roadmap, makers, Odoo, SMS-R1, scales, forms, phone printing, automation and testing notes. |

## Testing

```sh
cargo test -p labelforge-core -p labelforge-data
cargo build -p labelforge-dev && node tools/ui-test.cjs   # the interface, needs Playwright
```

Barcode output is also checked by decoding rendered images with an independent
decoder; see [docs/TESTING.md](docs/TESTING.md).

## Other people's work

The icon library is [Material Design Icons](https://pictogrammers.com/library/mdi/)
7.4.47 by the Pictogrammers (Apache License 2.0, see
[ui/icons-LICENSE.txt](ui/icons-LICENSE.txt)), without its company logos.
Barcodes are made by [Zint](https://zint.org.uk) (BSD licence). PDF pages are
read by [hayro](https://github.com/LaurenzV/hayro) (Apache 2.0 or MIT). Serial ports
are opened by [serialport](https://github.com/serialport/serialport-rs) (MPL 2.0). The hazard
statements are © European Union, CC BY 4.0 (see
[ui/hp/LICENSE.txt](ui/hp/LICENSE.txt)), and the GHS diamonds are artwork of
the UNECE. The other safety pictures are general pictograms, not certified ISO
7010 signs: put official artwork in your own symbol folder.

## Changes

Every change is logged in [CHANGELOG.md](CHANGELOG.md) and released under a new
version number.
