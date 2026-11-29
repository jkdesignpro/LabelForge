# Changelog

All notable changes to LabelForge. Versions follow [Semantic Versioning](https://semver.org).

## [0.2.0] - 2026-11-27

Everything in the designer, barcode, data and printing areas of the plan.

### Added
- **Barcodes**: new engine (Zint 2.15, built in) with 56 types: Code 128,
  Code 39 (also full ASCII and LOGMARS), Code 93, ITF, Codabar, Code 11, MSI,
  Telepen, Pharmacode, EAN-13/8, UPC-A/E, ISBN, GS1-128, ITF-14, EAN-14,
  SSCC, GS1 DataBar (5 kinds), QR, Micro QR, rMQR, Data Matrix (also GS1),
  PDF417, compact and Micro PDF417, Aztec, MaxiCode, DotCode, Han Xin,
  Codablock F, Code 16K, HIBC types and postal codes (POSTNET, PLANET,
  Intelligent Mail, RM4SCC, Mailmark, KIX, Australia Post, Japan Post,
  UPU S10, DPD). Grouped type list, an example
  for each type, a GS1 AI helper, error correction and quiet zones.
- **Export**: PNG of one label, PDF of a whole print run (vector, fonts
  embedded) and SVG.
- **Variables**: formulas (text, maths, IF, dates, check digits), date
  offsets (+days, +months), input rules for prompts (required, length,
  allowed characters, range, pick list, upper case), global counters shared
  between labels and computers (a counter folder; numbers are reserved when
  printing), and every data column usable as `{column}`.
- **Objects**: show-if conditions, anchoring to another object (moves up when
  that object is hidden), word wrap, shrink-to-fit, rich text (`<b>`, `<i>`,
  `<u>`), line spacing, vertical alignment, picture files from a path with
  variables (one photo or logo per record), free rotation.
- **Data sources** (new `labelforge-data` crate): CSV, Excel and ODS, SQLite,
  PostgreSQL, MySQL/MariaDB, SQL Server, ODBC (Access and any ODBC driver,
  Windows) and Odoo (JSON-2 API for Odoo 19+, JSON-RPC for older versions).
  Record filter formula, labels per record from a quantity column, tick
  which records print, preview record by record. Saved connections keep
  passwords and API keys in the system keychain. Only SELECT queries run.
- **Designer**: multi-select (Shift-click, drag a box, Ctrl/⌘ A), align
  and distribute, centre on label, group and ungroup (Ctrl/⌘ G), rotate 90°
  (Ctrl/⌘ R), mm rulers.
- **Label stock**: common roll sizes and A4/Letter sheets (Avery-size codes),
  custom sheets, several labels per page in print and PDF, and skipping used
  positions on a part-used sheet.
- **Symbol library**: 30 LabelForge-drawn pictograms (safety, handling,
  electrical, arrows, general, shop).
- **Direct printing**: ZPL and TSPL from a bitmap at the printer's
  resolution, sent over the network (TCP 9100) or raw to a USB print queue
  (CUPS on macOS/Linux, the Windows spooler). Printer setup with dpi,
  darkness, speed, media, offsets, tear/peel/cut and a test label. RFID EPC
  writing (ZPL).
- **Print history**: every run is logged with its first and last values;
  viewable in the app and exportable as CSV.

### Changed
- Label files keep schema 1; new fields are optional, so 0.1 labels open unchanged.
- A variable always wins over a data column with the same name.

### Not proven yet (needs a real printer or server)
- TSPL output, cutter/peel modes, RFID writing, Godex printers through their
  ZPL emulation (native Godex EZPL is not written yet), SQL Server, Access
  and a real Odoo database.

### Not in this version
- Printer-side counters, storing artwork in the printer, header/trailer
  labels, native EZPL.

## [0.1.0] - 2026-11-27

First version.

### Added
- Desktop app (Tauri 2) for macOS (universal), Windows and Linux.
- Label setup: size, corner radius, printer dpi.
- Objects: text, rectangle, ellipse, line, image; barcodes Code 128, Code 39,
  Code 93, EAN-13, EAN-8, Interleaved 2 of 5, QR Code, Data Matrix.
- Designer: select, drag, resize, nudge, snap, zoom/fit, undo/redo, duplicate,
  delete, front/back, lock, rotation.
- Variables: fixed, asked when printing, serial/pattern, date/time.
- Serial pattern engine with prefix/suffix text, number/base-36/letter counters,
  date/time tokens and GS1 mod 10, Luhn and mod 43 check digits.
- Barcode modules snapped to whole printer dots for reliable scanning.
- Print dialog with prompts, quantity, start position and first/last preview;
  printing through the system print dialog.
- `.lfl` label file format (JSON, schema 1), SVG export.
- Example part tag, core unit tests, barcode decode check, CI and release workflows.

### Known limits
- Codabar is not offered yet: the encoder library we use has the B and C
  start/stop characters swapped. It returns once we have a verified encoder.
- Printing goes through the system driver only; direct Godex/Zebra printing is planned for 0.4.
