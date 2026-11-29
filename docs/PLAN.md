# LabelForge plan and roadmap

LabelForge is a free, open-source (AGPLv3) label designer and print manager for
machine shops and general use. It aims for feature parity with commercial label
packages such as NiceLabel 10, which is used as a **feature reference only**.
LabelForge has its own code, user interface, file format and artwork.

## Goals

1. Design any label: text, barcodes, 2D codes, shapes, images and symbols.
2. Fill labels from data: typed prompts, CSV/Excel, databases and Odoo.
3. Generate serials and codes from patterns (prefix, counter, suffix, dates, check digits).
4. Print to many printers, local (USB) and remote (network), on Mac, Windows and Linux.
5. Native desktop apps, no browser or localhost server needed.

## Platform and technology

| Part | Choice | Why |
|---|---|---|
| App shell | [Tauri 2](https://tauri.app) | Native app bundles for macOS (Apple Silicon and Intel), Windows and Linux from one code base. Small downloads (a few MB), uses the system web view. |
| Core engine | Rust (`labelforge-core` crate) | Label model, layout maths, barcode encoding, pattern engine, printer drivers. Testable without the UI. |
| Designer UI | Plain JavaScript + HTML/SVG, no build step | Drag-and-drop editing, rulers, snapping, zoom. |
| Label file | `.lfl` (JSON, versioned schema) | Human-readable, diffable, easy to back up. |

All measurements are stored in **millimetres** (0.01 mm resolution) and converted
to dots only when printing, so one label prints correctly at 203, 300 or 600 dpi.

## Printing

Two paths, so almost any printer works:

1. **System driver (raster)**: the label is rendered to a bitmap at the printer's
   dpi and sent through the operating system print system (CUPS on macOS/Linux,
   the Windows spooler). Works with every printer that has a driver, including
   colour printers.
2. **Direct printer language**: LabelForge writes the printer's own command
   language and sends it raw, over USB (via the OS queue in raw mode) or the
   network (TCP port 9100). The label is sent as one bitmap at the printer's
   resolution, so it matches the designer exactly. Languages:
   - ZPL II (Zebra and many emulations) ✅ 0.2
   - TSPL (TSC and many low-cost printers) ✅ 0.2, not yet proven on a printer
   - EZPL (Godex) native: later; Godex models with ZPL emulation (such as the RT863i) can use ZPL now
   - DPL (Datamax/Honeywell), later
   - SBPL (SATO), later

Jacob's printers right now:

| Printer | Plan |
|---|---|
| Godex RT863i (600 dpi, 105.6 mm print width, USB and Ethernet) | Its datasheet lists EZPL, GEPL, GZPL and GDPL with automatic switching, so LabelForge's direct ZPL should work as is (set the printer to ZPL, 600 dpi). Not yet tested on the printer. Native EZPL later if ZPL has problems. |
| Rebo Systems SMS-R1 (colour print and cut) | Driver path for colour printing first. Contour cutting needs research into how the SMS-R1 receives cut paths (likely its own software or a cut-line spot colour in PDF). |

## Feature list (parity target)

Status: ✅ done, 🔜 planned, 💭 later.

### Designer
- ✅ Label size, corner radius, dpi, roll sizes, A4/Letter sheet stock with columns, margins and pitch, skip used positions.
- ✅ Objects: text (wrap, shrink-to-fit, rich text), barcode, 2D code, line, rectangle, ellipse, image, picture file from a variable path, symbols.
- ✅ Select, multi-select, box select, move, resize, free rotation, lock, front/back, align, distribute, group.
- ✅ Snapping, rulers, zoom/fit, undo/redo, duplicate, show-if conditions, anchoring.
- 🔜 Visible grid, copy/paste between labels, layers, printer-resident fonts.
- 💭 Curved text, templates gallery.

### Symbol libraries
- ✅ Built-in library v1: 30 own pictograms (safety, handling, electrical, arrows, general, shop).
- 🔜 More machine-shop symbols (material, heat treat, thread, tolerance, surface finish), user libraries (import SVG/PNG folders).

### Barcodes and 2D codes
- ✅ 56 types through Zint, including GS1-128, GS1 DataBar, UPC, ITF-14, Codabar, QR, Micro QR, Data Matrix, GS1 Data Matrix, PDF417, Aztec, MaxiCode, HIBC and postal codes.
- ✅ Human-readable text, check digits, quiet zones, modules snapped to whole printer dots, decode-checked with an independent decoder.

### Variable data
- ✅ Variables: prompts with input rules, fixed, serial patterns, global counters, date/time with offsets, formulas, data columns.
- ✅ Counter memory between runs and computers (shared counter folder).
- ✅ Data sources: CSV, Excel, ODS, SQLite, PostgreSQL, MySQL/MariaDB, SQL Server, ODBC/Access.
- ✅ Record filter, record selection, quantity per record, copies.
- 🔜 Counter reset rules (daily/monthly/yearly), printer-side counting.

### Odoo integration
- ✅ Connect with URL, database, login and API key (JSON-2 API, JSON-RPC fallback). Read products, lots, locations, manufacturing orders, deliveries or any model, with a domain filter.
- 🔜 Print from an Odoo selection (a button in Odoo).
- 💭 Write back printed serials/lots to Odoo.

### Printing
- ✅ System driver printing with sheets; direct ZPL/TSPL over network and USB queues; printer setup (dpi, darkness, speed, media, offsets, tear/peel/cut), test label, RFID EPC (ZPL).
- ✅ Print preview (first/last), quantity, start position, batch from data, print history with CSV export.
- 🔜 Native EZPL, printer-side counters, store artwork in the printer, header/trailer labels.
- 💭 Print queue and remote print server for the shop floor, print-only operator app, forms, automation.

## Releases

| Version | Content |
|---|---|
| 0.1 ✅ | App on 3 platforms, label setup, text/shapes/image, 8 barcode types, variables and serial patterns, save/open `.lfl`, print through system driver, SVG export. |
| 0.2 ✅ | 56 barcode types, PNG/PDF export, formulas, global counters, conditions, data sources and Odoo, designer tools, stock and sheets, symbols, direct ZPL/TSPL, print history. |
| 0.3 | Tested on Jacob's Godex and Rebo printers, native EZPL, fixes from real use. |
| 0.4 | Forms and print-only operator app, Odoo print button, counter reset rules. |
| 1.0 | NiceLabel 10 feature parity review, documentation, signed installers. |

Every change goes in [CHANGELOG.md](../CHANGELOG.md) and ships with a version number.
