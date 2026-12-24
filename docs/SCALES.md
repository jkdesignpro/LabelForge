# Weighing scales

A label can take a weight from a scale: put the part on the scale, press
Print, and the weight is on the label.

**NOT PROVEN on a real scale yet.** Everything here was tested with programs
that stand in for a scale and send what the makers' manuals say a scale
sends. Before you trust a weight on a label, put a known weight on the scale,
press **Read now** in the scale's settings and compare.

## Set up a scale

*Settings… > Scales > Add a scale…*

| Field | What to put there |
|---|---|
| Name | Your name for it, e.g. `Bench scale` |
| Scale | The make. This sets what the scale is asked with (see below) |
| Connection | **Network** (a scale with a network socket, or a serial scale behind a serial-to-network box) or **Serial port** (RS-232, or USB that shows up as a serial port) |
| Address, Port | For a network scale |
| Port, Speed, Data bits, Parity, Stop bits, Handshake | For a serial scale. They must be the same as in the menu of the scale |
| Stable only | Wait until the weight has come to rest (on by default) |
| Wait seconds | How long to wait for a stable weight before giving up |

**Read now** reads the scale with the settings as they are in the window,
before you save them. It shows the weight and the line that the scale sent.

The scale belongs to the computer it is connected to. Scales are in the
settings of that computer.

### What the scale is asked with

| Scale | Asked with | Serial settings | Source |
|---|---|---|---|
| Mettler Toledo (MT-SICS) | `SI` + CR LF ("send the weight now") | as set on the scale | [MT-SICS reference manual][mt] |
| A&D, and the many scales that answer the same way | `Q` + CR LF | LabelForge proposes 7 data bits, even parity, as in A&D's manual | [A&D interface manual][and] |
| Ohaus | `IP` + CR LF ("print now") | LabelForge proposes 9600 baud, 8 data bits, no parity, as in Ohaus's manual | [Ohaus RS-232 manual][ohaus] |
| It sends by itself | nothing: LabelForge listens | | For a scale set to send on its Print key or all the time |
| Another scale that must be asked | what its manual says | | Write `\r` for carriage return, `\n` for line feed, `\x05` for other codes |

The serial settings in the table are only a start: the menu of your scale decides.

LabelForge asks again every 0.4 seconds until the scale answers with a
stable weight, or the wait is over.

### What LabelForge understands

Scales send one line of text for each weight. These layouts are read without
being told the make:

- Mettler Toledo MT-SICS: `S S     100.00 g` (stable), `S D     129.07 g`
  (moving). `S I` (cannot weigh now), `S +` and `S -` (out of range) are
  reported as such.
- A&D layout: `ST,+00123.45  g` (stable), `US,…` (moving), `OL,…` (out of
  range), also with more headers such as `ST,GS,+  1.234kg`.
- Ohaus: `    12.34 kg   ? G`, where `?` means moving.
- Any other line with a number and a unit behind it, such as
  `Gross 12.34 kg`, or a line that is only a number.

A decimal comma is read as a decimal point. Units that are known: mg, g, kg,
t, oz, lb, and ct, gn, dwt, ozt, tl, N, %, pcs (these last ones are shown as
the scale sends them and cannot be turned into another unit).

A scale that does not say whether the weight is stable must send the same
weight twice in a row (or be silent for a moment after one line) before
LabelForge takes it. Untick **Stable only** to take the first weight.

### Not supported

- The binary "continuous" output of Toledo scales (a frame with status
  bytes instead of a line of text). Set the scale to send lines of text.
- Scales that only work through the maker's own Windows driver or as a USB
  keyboard. A scale that types like a keyboard needs no setup at all: click
  in the field and press its Print key.
- A weight that moves on the screen while you watch. LabelForge reads the
  scale when you press **Weigh** and when the label prints.

## Use the weight on a label

1. Add a variable with the source **Ask when printing**.
2. Open its **Input rules** and choose the scale under **From a scale**:
   a scale by name, or *The first scale* (good for labels that are used on
   several computers, each with its own scale).
3. **Weight in**: the unit the label wants. LabelForge turns the weight of
   the scale into it (g, kg, mg, t, lb, oz). *As the scale says* keeps it.
4. **Decimals**: the digits after the point. A half rounds up. *As the scale
   says* keeps the digits of the scale.
5. *Smallest* and *Largest* in the same rules check the weight: an empty
   scale then prints nothing.

The variable is used like any other: `{weight} kg` in a text, in a barcode,
in a formula.

In the designer the variable shows its **default** as a sample. The sample is
never printed.

## When the weight is read

- **Print window and print station**: the field for the weight has a
  **Weigh** button. Press it to read the scale and look at the weight first.
  If the field is empty when you press Print, the scale is read then. You can
  also type a weight.
- **Odoo, the watched folder, other programs**: when the request has no
  value for the variable, the computer that prints reads its scale. A value
  that comes with the request is kept.
- Every label of one print run gets the same weight. To weigh each part,
  print one label at a time.
- **Reprints** from the history keep the weight that was printed.
- If the scale cannot be read, or the weight does not come to rest in time,
  nothing prints and the message says why.

## Serial ports

Serial ports are opened with the [serialport](https://crates.io/crates/serialport)
library (MPL-2.0). On Linux the user must be allowed to open the port, on
most systems by being in the `dialout` group.

[mt]: https://www.mt.com/dam/P5/labtec/phased-out/1-documents/ax-mx-umx-sics-ba-11780417.pdf
[and]: https://aandd.jp/products/manual/balances/sce03.pdf
[ohaus]: https://tester.co.uk/files/get/download/id/11065/ohaus-rs232-interface-manual.pdf
