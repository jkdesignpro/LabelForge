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

1. **System driver**: the label is sent as shapes (not a picture) through the
   printer's own driver (CUPS on macOS/Linux, the Windows print system), either
   with one click or from the system print dialog. Works with every printer
   that has a driver, including colour printers and the SMS-R1.
2. **Direct printer language**: LabelForge writes the printer's own command
   language and sends it raw, over USB (via the OS queue in raw mode) or the
   network (TCP port 9100). The label is sent as one bitmap at the printer's
   resolution, so it matches the designer exactly. Languages:
   - ZPL II (Zebra and many emulations) ✅ 0.2
   - TSPL (TSC and many low-cost printers) ✅ 0.2, not yet proven on a printer
   - EZPL (Godex) ✅ 0.3, not yet proven on a printer; Godex models with ZPL emulation can also use ZPL
   - DPL (Datamax/Honeywell), later
   - SBPL (SATO), later

Jacob's printers right now:

| Printer | Plan |
|---|---|
| Godex RT863i (600 dpi, 105.6 mm print width, USB and Ethernet) | Its datasheet lists EZPL, GEPL, GZPL and GDPL with automatic switching, so either the native *Godex (EZPL)* type or ZPL should work (600 dpi). Not yet tested on the printer. |
| Rebo Systems SMS-R1 (colour print and cut) | Through Rebo's Windows driver, over Ethernet or USB: all 15 ribbons, 30 tapes and cut lines, shared to Mac and Linux. See [SMS-R1.md](SMS-R1.md). Not yet tested on the machine; printing without the driver waits for captured sample jobs. |

## Feature list (parity target)

Status: ✅ done, 🔜 planned, 💭 later.

### Designer
- ✅ Label size, corner radius, dpi, roll sizes, A4/Letter sheet stock with columns, margins and pitch, skip used positions.
- ✅ Objects: text (wrap, shrink-to-fit, rich text), barcode, 2D code, line, rectangle, ellipse, image, picture file from a variable path, symbols.
- ✅ Select, multi-select, box select, move, resize, free rotation, lock, front/back, align, distribute, group.
- ✅ Snapping, rulers, zoom/fit, undo/redo, duplicate, show-if conditions, anchoring.
- ✅ Grid, line-up guides, copy/paste between labels, layers, curved text, shapes and SVG outlines, cut lines, templates, crash recovery (0.3).
- ✅ Tables, bullet and numbered lists, PDF pages as pictures (0.7).
- ✅ Label versions with what changed, and approval before production prints (0.7).
- 💭 Table rows filled from the records of a data source.
- ✅ Double-sided labels: a back with its own design (0.8).
- 💭 Printer-resident fonts.

### Symbol libraries
- ✅ 81 own symbols, including geometric tolerances, surface finish, projection, protective equipment and handling (0.3).
- ✅ 7,000+ icon library (Material Design Icons), searchable and offline (0.3).
- ✅ Own folders of SVG, PNG and JPEG files, local or on the network; recolouring (0.3).
- ✅ GHS diamonds (0.5).
- 💭 Welding symbols; official ISO 7010 set (the licences differ per picture, so for now add them to your own folder).

### Label makers
- ✅ Pipe markers, chemical labels (GHS/CLP), safety signs, lockout tags, wire and cable labels, terminal strips (0.5).
- 💭 Arc flash, tanks and ducts, floor marking.

### Barcodes and 2D codes
- ✅ 56 types through Zint, including GS1-128, GS1 DataBar, UPC, ITF-14, Codabar, QR, Micro QR, Data Matrix, GS1 Data Matrix, PDF417, Aztec, MaxiCode, HIBC and postal codes.
- ✅ Human-readable text, check digits, quiet zones, modules snapped to whole printer dots, decode-checked with an independent decoder.

### Variable data
- ✅ Variables: prompts with input rules, fixed, serial patterns, global counters, date/time with offsets, formulas, data columns.
- ✅ Counter memory between runs and computers (shared counter folder).
- ✅ Data sources: CSV, Excel, ODS, SQLite, PostgreSQL, MySQL/MariaDB, SQL Server, ODBC/Access, a typed list (0.5).
- ✅ Record filter, record selection, quantity per record, copies.
- ✅ Counter restart every day, week, month or year; remembered answers (0.3).
- 💭 Printer-side counting.

### Odoo integration
- ✅ Connect with URL, database, login and API key (JSON-2 API, JSON-RPC fallback). Read products, lots, locations, manufacturing orders, deliveries or any model, with a domain filter.
- ✅ *Print label* button in Odoo 20, printing by itself when a transfer or order is done, printed serials and lots written back (0.5; Odoo.sh or own server).
- ✅ Rules in LabelForge that print by themselves from any Odoo 14 to 20 without the app, also Odoo Online on the Custom plan (0.6).

### Printing
- ✅ System driver printing with sheets; direct ZPL/TSPL over network and USB queues; printer setup (dpi, darkness, speed, media, offsets, tear/peel/cut), test label, RFID EPC (ZPL).
- ✅ Print preview (first/last), quantity, start position, batch from data, print history with CSV export.
- ✅ Native EZPL, any installed printer with one click, printer status, print part of a run, reprint with the same numbers (0.3).
- ✅ Print station for operators, shared printers, printing over HTTP and from a watched folder (0.4).
- ✅ Users with passwords and roles; the print history says who printed which version (0.7).
- ✅ Print queue: jobs wait for their printer, backup printer, email alerts (0.9).
- ✅ Batches with header and end labels, cut after each batch (0.8).
- ✅ Weighing scales, and forms: print screens of your own that print one or more labels (0.10).
- ✅ Printing from a phone or a browser, through a page that LabelForge serves (0.11).
- ✅ SATO printers in their own language SBPL; Honeywell through ZSim2 (0.12). See [PRINTERS.md](PRINTERS.md).
- ✅ Labels with a data source on the phone page: find the record by a scan or by typing (0.13).
- 💭 Store artwork in the printer; a whole list of records from the phone.

## Releases

| Version | Content |
|---|---|
| 0.1 ✅ | App on 3 platforms, label setup, text/shapes/image, 8 barcode types, variables and serial patterns, save/open `.lfl`, print through system driver, SVG export. |
| 0.2 ✅ | 56 barcode types, PNG/PDF export, formulas, global counters, conditions, data sources and Odoo, designer tools, stock and sheets, symbols, direct ZPL/TSPL, print history. |
| 0.3 ✅ | Designer upgrades, layers, cut lines, symbol and icon libraries, templates, Rebo SMS-R1, native EZPL, any installed printer, status, reprints, counter restarts. |
| 0.4 ✅ | Print station, shared printers, HTTP and watched-folder printing. Released together with 0.3. |
| 0.5 ✅ | Odoo print button, automatic printing and write-back; label makers for pipes, chemicals, signs, lockout and wires. |
| 0.6 ✅ | Printing by itself from any Odoo without the app; right-click menu, changing several objects at once, font list, undo by the word; fixes from a bug hunt. |
| 0.7 ✅ | Users and passwords, label versions and approval; tables, bullet lists and PDF pictures. |
| 0.8 ✅ | Batches with header and end labels, labels with two sides. |
| 0.9 ✅ | Print queue, backup printer, email alerts. |
| 0.10 ✅ | Weighing scales and forms. |
| 0.11 ✅ | Printing from a phone or browser. |
| 0.12 ✅ | SATO printers (SBPL); Honeywell printers through ZSim2 (ZPL). |
| 0.13 ✅ | Labels with a data source on the phone page. |
| Later | Fixes from the first Godex and SMS-R1 prints; Honeywell's own DPL once there is a printer to try it on; store artwork in the printer. |
| 1.0 | NiceLabel 10 feature parity review, documentation, signed installers. |

Every change goes in [CHANGELOG.md](../CHANGELOG.md) and ships with a version number.
