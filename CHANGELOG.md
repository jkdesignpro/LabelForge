# Changelog

All notable changes to LabelForge. Versions follow [Semantic Versioning](https://semver.org).

## [0.13.0] - 2026-12-24

Labels with a data source on the page for phones.

### Added
- **Find a record on the phone**: a label that takes its values from a
  spreadsheet, a database or Odoo now prints from the page for phones and
  browsers. Scan or type to find the record; an exact value is taken at
  once, otherwise the first eight matches are shown to choose from. The
  picture shows the label with the record, and *How many* is multiplied by
  the quantity column. After the print the page is ready for the next scan.
- The data is read by the computer that shares its printers, with its own
  connections, when the label is opened and again after two minutes. A
  record is printed only when it is in the data at that moment.
- Request for programs: `/api/screen/find`; `"record"` in
  `/api/screen/preview` and `/api/screen/print`. See docs/PHONE.md.

### Not in this version
- A whole list or a range of records from the phone: one record at a time.
- Forms with a data source.

## [0.12.0] - 2026-12-24

SATO and Honeywell printers.

### Added
- **SATO printers**: a new printer type *SATO (SBPL)* sends labels in SATO's
  own language. Made from SATO's programming manual for the CL4NX and CL6NX.
  **NOT PROVEN on a real SATO printer yet.** Darkness, speed, label sensor
  and cutter stay as they are set on the printer.
- **Honeywell printers**: they understand ZPL when set to *ZSim2*, so they
  work with the ZPL printer type, which now says so. NOT PROVEN on a real
  Honeywell printer yet.
- docs/PRINTERS.md: which printers work and how, what is sent to a SATO
  printer, and the makers' manuals it comes from.

### Fixed
- A message in the status line, such as *A label is between 1 and 5000 mm*,
  could be wiped out at once by a drawing of the label that was still on its
  way. The message now stays.

### Not in this version
- Honeywell's own languages (DPL, Fingerprint, IPL). The Datamax manual does
  not settle which way up a stored picture prints, so DPL waits for a
  printer to try it on. See docs/PRINTERS.md.

## [0.11.0] - 2026-12-24

Print from a phone or a browser.

### Added
- **A page for phones, tablets and other computers**: with *Share printers*
  on, LabelForge serves a page at its own address. It lists the forms and
  labels of the labels folder, asks their questions, shows a picture of the
  label, and prints on the printers of the computer. Nothing is installed on
  the phone. See docs/PHONE.md.
- The page asks for the access key once. *Settings > Sharing and automation*
  shows the address of the page and a **QR code** that opens it on a phone
  with the key filled in.
- Forms work on the page as in the print station, with big buttons, tick
  boxes, dates and a **Weigh** button that reads the scale of the computer.
- A name typed on the phone is written in the print history, for example
  `Jacob (phone or browser)`.
- Requests for programs: `/api/forms`, `/api/screen`, `/api/screen/preview`,
  `/api/screen/print`, `/api/weigh`.

### Changed
- When an answer of a form is missing, the picture of its labels no longer
  repeats the same complaint for each label.
- The pictures of a form's labels are named without their folder.

### Not in this version
- Labels that take their values from a data source cannot be printed from
  the page yet. The traffic is not encrypted: for a network you trust only.

## [0.10.0] - 2026-12-24

Weighing scales, and print screens of your own.

### Added
- **Scales**: a label can take a weight from a scale. Set scales up in
  *Settings > Scales*, over the network or a serial port (RS-232, USB), with
  what to ask for Mettler Toledo (MT-SICS), A&D and Ohaus scales, scales that
  send by themselves, and any other scale that sends a line of text.
  LabelForge waits for a stable weight. *Read now* shows what the scale
  sends. See docs/SCALES.md. NOT PROVEN on a real scale: tested with
  stand-in scales that send what the makers' manuals say.
- A variable with the source *Ask when printing* has **From a scale** in its
  input rules, with the unit to turn the weight into (g, kg, mg, t, lb, oz)
  and the number of decimals. *Smallest* and *Largest* check the weight.
- A **Weigh** button in the print window and the print station. A weight
  that is still empty is read when the label prints.
- For Odoo, the watched folder and other programs, the computer that prints
  reads its scale when the request has no weight.
- **Forms**: a print screen of your own for the print station, made in the
  new *Forms…* window. A form asks with text and number fields, pick lists,
  big buttons, tick boxes, dates and weights, in one to three columns, and
  prints one or more labels with the answers. Each label can have its own
  number (also from a field), its own printer, and can print only when a
  field has a certain answer. The window shows the form and its labels as
  you build. See docs/FORMS.md.
- *Add the labels' questions* fills a form with the questions of its labels.
- Forms are at the top of the list in the print station. Everything is
  checked before the first label of a form prints.

### Changed
- A label whose weight comes from a scale never prints the sample weight of
  the designer: without a weight it does not print.

## [0.9.0] - 2026-12-24

What happens when a printer cannot print.

### Added
- **Backup printer**: a printer can name another printer that prints the job
  instead when it cannot be reached or is not ready. The message and the
  print history say that the backup printer printed. See docs/QUEUE.md.
- **Print queue**: with *Jobs wait* ticked for a printer, a job that cannot
  print is kept and printed when the printer works again, in the order the
  jobs came. LabelForge tries every 30 seconds. Waiting jobs survive a
  restart.
- The *History* button shows how many jobs wait. The history window lists
  them, with *Print now*, *Move to* another printer and *Remove*.
- **Ask if ready**: a network printer that speaks ZPL, EZPL or TSPL can be
  asked before each job whether it is ready. Out of labels or ribbon, an open
  lid or a pause then counts as "cannot print". NOT PROVEN on a real printer.
- **Email alerts** through your own mail server: when a print that nobody
  watches fails (Odoo, watched folder, other programs), when a job has waited
  too long for its printer, and when a backup printer printed. With a test
  email. NOT PROVEN against a real mail server.
- All of this works for every way of printing: the print window, the print
  station, Odoo, the watched folder, other programs over HTTP and printers
  shared by another computer.

### Changed
- A print fails at once, and is not sent to the backup printer or kept
  waiting, when the mistake is in the label and not in the printer.
- When a run stops half way, the message says that part of it was already
  sent, and to print the rest with *Only labels*.
- Odoo is told "Waiting for the printer" for a job that waits, and the
  watched folder and the Odoo rules write "labels waiting for the printer" in
  their log instead of "printed".
- Over HTTP, the answer to a print that waits has `"waiting"` with the
  reason.
- The print history shows a `*` at the printer when there is something to
  say about the print: point at it to read what.
- The print history leaves out the batch values of a run that was one batch,
  and the *Reprint* button is in view without scrolling sideways.

### Credits
- Emails are sent with [lettre](https://lettre.rs) (MIT licence).

## [0.8.0] - 2026-12-24

Batches with header and end labels, and both sides of a label.

### Added
- **Header and end labels**: a label can have a header label, printed before
  each batch, and an end label, printed after it, each with its own design.
  They can show the batch: `{batch_no}`, `{batch_of}`, `{batch_labels}`, and
  values of its first and last label such as `{first.sn}` and `{last.sn}`.
  They use no serial numbers. See docs/BATCHES.md.
- **Batches**: a print run is cut into batches after a number of labels, or
  each time a value changes. Every label can show its place with
  `{batch_pos}` and `{batch_labels}`, for "3 of 10".
- **Both sides**: a label can have a back with its own design. A printer that
  works through its driver is asked to print both sides, the print dialog and
  PDF export get a front and a back page for every label, and a label printer
  that prints one side prints the back as the next label. On sheets each back
  is placed behind its own front. NOT PROVEN on a real two-sided printer.
- Buttons above the label switch between front, back, header label and end
  label. Adding, pasting and *Select all* work on the part that is open.
- A printer set to cut after the job cuts after each batch. NOT PROVEN on a
  real cutter.
- The print window says how many batches a run has, how many header and end
  labels come with it, and how this printer prints the back.
- Templates *Parts in batches, with header label* and *Hang tag, both sides*.
- Exporting a picture (PNG, SVG) takes the part that is open.

### Changed
- Labels with more than a front are saved as file format 2, so that an older
  LabelForge refuses them instead of printing every part on the front. Other
  labels stay format 1.

## [0.7.0] - 2026-12-24

Who may do what, what a label was before, and tables.

### Added
- **Users** with passwords and four roles: operator (prints at the print
  station), designer, approver and administrator. Log out by hand or after a
  time without use. The print history says who printed. See docs/USERS.md,
  also for what this does not protect against.
- **Label versions**: every save of a label in the labels folder is kept.
  *Versions…* shows who saved what and when, a picture, what changed since
  the version before, and brings an old version back.
- **Approval**: an approver approves a version. With *Print only approved
  labels*, the print station, Odoo, the watched folder and other programs
  print the newest approved version, whatever was changed since. *Approved
  by someone else* asks for a second person.
- **Tables**: a grid of cells with variables, column widths and alignment, a
  heading row, and rows that grow with their text.
- **Lists**: a text with a bullet, dash or number for each line, and wrapped
  lines indented under their own text.
- **PDF pages as pictures**: *Picture…* takes a PDF and asks for the page. It
  comes in as a drawing, sharp at any size. A variable picture file can be a
  PDF too.
- Template *Box contents*, with a table and a list.
- *New…* lists the labels of the labels folder, to open them from there.
- The print history shows the version of the label that was printed.

### Fixed
- After typing in a text field of the properties, the first click on another
  field did nothing.

## [0.6.0] - 2026-12-24

Any Odoo, and a round of fixes and comforts.

### Added
- **Print by itself from any Odoo, without the app in Odoo**: under
  *Settings > Odoo*, add a rule such as "a receipt is done" or "a lot is
  made". LabelForge looks every 10 seconds and prints one label for each new
  record, on Odoo 14 to 20, Odoo Online (Custom plan), Odoo.sh or your own
  server. *Try it* shows how many records match and what would print. It can
  leave a note in Odoo and set a field when printed. See docs/ODOO.md.
- Odoo data: a field of a linked record, such as `product_id.default_code`.
- **Right-click menu** in the designer: cut, copy, paste, duplicate, delete,
  to front or back, lock, group, select all.
- **Several objects at once**: with more than one selected, set the text size,
  font, bold, italic, colour and lock for all.
- The font box lists the fonts of this computer.
- Lists typed in a maker take letter ranges such as `A-F`.
- The pipe marker maker says when a pipe is too thin for a marker.

### Changed
- Undo takes back a word or a move, not one letter or one step at a time.
- A check that shows a problem names the object by what it is ("Text: PART
  {part}") and a click selects it.
- A new object is made smaller when the label is small.
- The printer dialog explains darkness -1, speed 0 and "Black below".
- The bar under the label wraps on a small window, so Zoom stays in reach.

### Fixed
- Renaming a variable left the old name in texts, barcodes, conditions and
  formulas; these now follow the new name. Two variables cannot have one name.
- A width or height of 0 or less was accepted for objects and for the label.
- Lines with nothing in them in a CSV file or a typed list became records.
- A label file with objects without an id, or with the same id twice, could
  not be edited properly.
- Windows: two prints taking a number from one counter at the same moment
  could fail with "Cannot lock counter ... Access is denied".
- "1 objects" in the status bar.
- The serial number in the part tag example sat at the top of its black box.

## [0.5.0] - 2026-12-24

Print from Odoo, and labels that make themselves.

### Added
- **Print from Odoo 20**: an app for Odoo (`odoo/`) with a *Print label* button
  on products, lots, transfers, stock, locations, contacts and manufacturing
  orders. LabelForge fetches the jobs, prints them and reports back. Can print
  by itself when a transfer or order is done, and writes printed serial
  numbers back to Odoo. See docs/ODOO.md. For Odoo.sh or your own server:
  Odoo Online does not accept extra apps.
- **Label makers** in *New…*: pipe markers, chemical labels (GHS/CLP) in 24
  languages, safety signs, lockout tags, wire and cable labels, and terminal
  strips. See docs/MAKERS.md.
- The nine GHS diamonds in the symbol library.
- Data source *A list typed here*: type or paste a table, kept in the label.

### Changed
- Wrapped text that shrinks to fit gets smaller before it splits a word.
- Long words such as `dust/fumes/gas` break after a slash or dash.

### Fixed
- Printers through a Windows driver: the drawing was half a dot off, which
  made some bars a dot too wide or narrow.
- Odoo 20: the usual fields for manufacturing orders and lots did not exist.
- Wrapped text: a long word that was not the first on its line ran out of the box.

## [0.4.0] - 2026-12-24

Printing for the whole shop.

### Added
- **Print station**: a big, simple screen for the people who print. Shows the
  labels in the labels folder, asks the questions, finds a record by scanning,
  and prints. Labels cannot be changed there.
- **Shared printers**: LabelForge on one computer can offer its printers to
  the others, protected by an access key kept in the system keychain. Macs and
  Linux computers can use Windows-only printers this way.
- **Printing from other software**: over HTTP (`POST /api/print`) or by
  dropping a CSV or JSON file in a watched folder. See docs/AUTOMATION.md.
- **Settings**: labels folder, library, counters and history folders (each can
  be on the network), symbol folders, sharing, and a list of the counters to
  see or set the next number.

### Changed
- The desktop app and the browser test version now share all their commands.
- One LabelForge window per computer; opening a `.lfl` file uses it.

## [0.3.0] - 2026-12-24

A better designer, big symbol libraries and the Rebo SMS-R1. Released
together with 0.4.0.

### Added
- **Rebo SMS-R1** print and cut (docs/SMS-R1.md): its 15 ribbon and 30 tape
  colours, cut lines from any shape or SVG outline, label sizes, five
  templates, and checks for size, open cut lines, colours that are not a
  ribbon and lines that are too thin. Prints through Rebo's Windows driver.
- **Printers**: Godex in its own language (EZPL); any printer installed on
  the computer with one click, sent as shapes and with the driver's own
  settings (Windows); *Check status*; ribbon or heat-sensitive setting; turn
  90 degrees.
- **Symbols**: 51 new built-in symbols (geometric tolerances, surface
  texture, projection, protective equipment, machine controls, handling), a
  searchable offline library of 7,000+ icons, your own folders of SVG, PNG or
  JPEG files, and recolouring of SVG drawings.
- **Designer**: handles on every side and for turning, grid with a choice of
  snap, line-up guides, editing text on the label, copy and paste between
  labels with their variables, pasting and dropping pictures and text, layers
  (show, print, lock, condition), object names, drag to reorder, "do not
  print" objects, same width and height, zoom with the mouse wheel.
- **Objects**: 17 shapes, outlines from SVG files, text round a circle.
- **Checks** panel: text that does not fit, bars too narrow for the printer,
  and more, while you design. Shows the narrowest bar width.
- **Templates**: 16 new ones plus your own; recent labels.
- **Print**: only part of a run, and reprint an earlier run with the same
  numbers, dates and data from the print history, which can now be searched.
- **Variables**: counters that restart every day, week, month or year;
  questions that remember the last answer.
- **Safety net**: unsaved work comes back after a crash, and closing the
  window asks first. Files are written so that a crash cannot damage them.
- `.lfl` files open with a double-click.

### Fixed
- Deleting a printer or connection in the desktop app did not wait for the
  answer to "are you sure".
- A data column with the same name as a question now answers it.
- The print history CSV can no longer start a formula in a spreadsheet.

### Changed
- The quantity in the print window starts at 1 each time.
- *Example* is now a template under *New…*.

### NOT PROVEN yet (needs the real thing)
- The Rebo SMS-R1, EZPL and printer status on a real Godex, and everything
  listed under 0.2.0.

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
