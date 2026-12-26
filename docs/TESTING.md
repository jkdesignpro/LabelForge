# Testing

## Core unit tests

```sh
cargo test -p labelforge-core -p labelforge-data
```

Covers the serial pattern engine (counters, dates, check digits against
published examples), Code 128 character-set choice, EAN check digits, QR and
Data Matrix structure, SVG rendering of every object type, the `.lfl` round
trip, dot snapping and the example label. 0.2 adds: formulas, input rules,
conditions and anchors, global counters under concurrent use, text wrap and
shrink-to-fit, picture files, sheet layout, print runs from records, ZPL
compression (encoded and decoded again), ZPL/TSPL job layout, sending to a
TCP listener, the print history, CSV/Excel/ODS/SQLite reading and Odoo
against a fake JSON-2 and JSON-RPC server.

0.3 and 0.4 add: layers, curved text, outlines and cut lines, warnings, vector
output compared with the normal renderer, SMS-R1 ribbon matching and checks,
EZPL, printer status replies, counter restarts, reprints, printer sharing
between two LabelForges, print requests over HTTP, the watched folder,
settings and keychain handling.

0.5 adds: print jobs from Odoo (against a fake server), typed lists and word
breaks.

0.8 adds: batches by count and by value, header and end labels, part of a run
with batches, both sides on a roll and on sheets, the cut after each batch,
and the options given to CUPS for both sides. Asking a Windows driver for both
sides is tried only with "Microsoft Print to PDF", which prints one side: it
shows that the request does no harm, not that a printer turns the page.

0.9 adds: a printer that is off with a backup printer, jobs that wait and
print in order when the printer is back, moving and removing waiting jobs, a
shared printer that keeps the job on its own computer, and the emails,
against a stand-in mail server in the test: not encrypted, with STARTTLS and
with TLS, with a log-in, and refusing a certificate that is not trusted. Not tried: a real printer that
says it is out of labels, and a real mail server.

0.10 adds: the lines that Mettler Toledo, A&D and Ohaus scales send (from
their manuals), units and rounding, a stand-in scale on the network that is
asked until the weight is stable, one that sends by itself, a serial port (a
pair of pretend ports, on Linux and macOS only), a label weighed when it
prints, and forms: answers checked and made ready, which labels print and how
many, nothing printed when one label of a form cannot print. Not tried: a
real scale.

0.11 adds: the page for phones and browsers: it is served without the key
and holds none, every other request is refused without the key, a label on
its own comes as a form of its questions, pictures and mistakes before
printing, the name of the person in the history. Not tried: a real phone on
a real Wi-Fi network (the interface test uses a browser set to the size of a
phone, on the same computer).

0.12 adds: the job for a SATO printer, read back by a program that
understands the commands LabelForge sends (size, position, picture,
quantity); a label that is not a multiple of 8 dots high, a single dot, and a
label longer than one picture may be. Not tried: a real SATO or Honeywell
printer.

0.13 adds: finding a record as a scan or as typed, records kept and read
again, the page for phones with a label that has a data source: the record's
quantity times how many, nothing printed without a record, with a quantity
of 0, or with a record that is not in the data any more. The interface test
does it with a CSV file; a database or Odoo behind the phone page is not
tried.

### The Windows parts on Linux

With `mingw-w64` and `wine` the Windows printing code runs without Windows
(its drawing is compared with the normal renderer):

```sh
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine64
cargo test -p labelforge-core --target x86_64-pc-windows-gnu --target-dir target/win
```

On a real Windows computer the tests also print through "Microsoft Print to
PDF" when it is installed.

## Interface tests

`tools/ui-test.cjs` uses the whole interface in a real browser: templates,
moving and resizing, copy and paste, layers, symbols, SMS-R1 labels, printer
setup, printing a range to a pretend printer, history and reprint, data, the
print station, Odoo jobs and rules, scales, forms, the page for phones, the label makers, undo, renaming,
right-click, versions and approval, logging in with each role, tables and
lists, sides and batches, a PDF made by the browser as a picture, exports and
recovery after a crash. `LF_ONLY=makers` runs only the tests with that word in
their name, `LF_ONLY='printers: set|sides and'` those with either.

```sh
cargo build -p labelforge-dev && node tools/ui-test.cjs
```

## Odoo

`tools/odoo-test.sh` starts a real Odoo 20 and its database in Docker, runs the
tests of both Odoo apps, then prints from Odoo through LabelForge to a pretend
printer, with the button and with rules, and removes the containers again
(about a minute; `KEEP=1` leaves them running):

```sh
cargo build -p labelforge-dev && tools/odoo-test.sh
```

Result on 2026-12-24 (0.7.0): all passed on Odoo 20.0 Community.

## Live database tests

Ignored by default. With local test servers (database `lfdb`, table
`parts(part, qty, weight, made)` with rows `('10098101', 3, 1.25, '2026-11-20')`
and `('10098102', 1, null, null)`):

```sh
LF_TEST_DB_USER=... LF_TEST_DB_PASSWORD=... cargo test -p labelforge-data --features odbc-unix -- --ignored
```

Result on 2026-11-27 (0.2.0): PostgreSQL 16, MariaDB 10.11, and ODBC through
unixODBC with the SQLite3 and PostgreSQL drivers: all pass. SQL Server and
Access: not tested yet.

## Barcode decode check

Every symbology is rendered through the real core and decoded with
[zxing-cpp](https://github.com/zxing-cpp/zxing-cpp), an independent decoder,
so a wrong encoder table is caught (this is how the Codabar library bug was found).

```sh
cargo run -p labelforge-dev &          # serves the UI and API on 127.0.0.1:8765
npm i -D playwright && npx playwright install chromium   # once
node tools/verify-barcodes.cjs barcode-check
pip install zxing-cpp pillow           # once
python3 tools/decode.py barcode-check  # prints PASS/FAIL per barcode
```

Result on 2026-11-27 (0.1.0): 10 of 10 PASS (Code 128 x3, Code 39, Code 93,
EAN-13, EAN-8, ITF, QR, Data Matrix).

Result on 2026-11-27 (0.2.0, Zint engine): 41 PASS, 0 FAIL, 15 SKIP (types
zxing-cpp cannot read, such as postal codes). `tools/verify_raster.py` also
renders through the Rust rasteriser at 203, 300 and 600 dpi and decodes those.

Result on 2026-12-24 (0.4.0): the same, 41 PASS, 0 FAIL, 15 SKIP, both in the
browser and through the rasteriser at 203, 300 and 600 dpi.

0.2.0: a ZPL job for the example label (203 dpi) was decoded back to an image and
its Code 128 and QR codes read correctly.

## Designer in a browser

`cargo run -p labelforge-dev` then open <http://127.0.0.1:8765/>. The browser
version uses file download/upload instead of native dialogs, otherwise it is
the same interface as the desktop app.

## Printing on real printers

Before each release, print the example part tag on each printer we support and
scan the barcodes with a phone or scanner. Record the result here.

| Date | Version | Printer | Path | Result |
|---|---|---|---|---|
| 2026-11-27 | 0.1.0 | (none, Linux desktop app launch check under Xvfb) | n/a | App starts, designer renders through the Rust core |
| | 0.4.0 | Godex RT863i (600 dpi) | Godex (EZPL); ZPL emulation; driver | not yet tested |
| | 0.4.0 | Rebo SMS-R1 | Rebo's Windows driver, see [SMS-R1.md](SMS-R1.md) | not yet tested |
| | 0.4.0 | any TSPL printer | Direct TSPL | not yet tested |
| | 0.12.0 | any SATO printer | SATO (SBPL), see [PRINTERS.md](PRINTERS.md) | not yet tested |
| | 0.12.0 | any Honeywell printer | ZPL with the printer set to ZSim2, see [PRINTERS.md](PRINTERS.md) | not yet tested |
| | 0.10.0 | any weighing scale | Network or serial port, see [SCALES.md](SCALES.md) | not yet tested |
