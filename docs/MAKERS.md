# Label makers

**New… > Make a** asks a few questions and draws the whole label. The result
is a normal label: change anything you like afterwards. The answers are
remembered for the next time.

The makers know the sizes and colours of the standards named below, but you
stay responsible for the right words and the right place. When the label you
have open is made for the Rebo SMS-R1, the new one uses its ribbon colours
and gets a cut line where the outline is not a rectangle.

## Pipe marker

Choose the standard, what is in the pipe, the flow arrow and the outside
diameter (with insulation). Without your own words the marker says what is in it.

| Standard | What LabelForge does |
|---|---|
| ASME A13.1 | Colours by hazard. Letter height and length of the colour from the pipe diameter: 13 mm letters and 200 mm up to 33 mm, 19/200 up to 61 mm, 32/300 up to 170 mm, 64/600 up to 254 mm, 89/800 above. Pipes under 19 mm need a tag instead. |
| DIN 2403 | Groups 0 to 9 with their second colour, and a point in the flow direction. |
| BS 1710 | Basic colour, code colour, basic colour. Bands of 150, 100 and 150 mm to start with; check them against your copy of the standard. |

Letter heights for DIN and BS use the same table. Printed colours depend on
the printer and ribbon: compare them with a colour sample where it matters.

## Chemical label (GHS / CLP)

Type the H and P codes from **section 2.2 of the safety data sheet**.
LabelForge adds the statements in one of 24 languages, the diamonds and the
signal word, leaves out diamonds that another one replaces (CLP article 26),
and picks the smallest label that the package may have and the text fits on.

- Some H codes can be "Danger" or "Warning", depending on the category. The
  maker says so: check it.
- Dots in a statement must be replaced by what the data sheet says.
- The diamonds must have a **red frame**. A printer with one colour needs
  label stock with red diamonds printed on it.
- Letters are at least as high as the EU asks for in Regulation (EU)
  2024/2865 (a small x of 1.2 to 2 mm).

## Safety sign

DANGER, WARNING, CAUTION, NOTICE or SAFETY INSTRUCTIONS with a big first line,
smaller lines below it and a symbol. The symbols are LabelForge's own. Where
the official ISO 7010 sign is required, add its file with **Symbol…**.

## Lockout tag

A personal tag (name, department, phone, date and reason are asked when you
print) with a hole, and an energy source tag for the places where a machine
is locked out (E-1, P-2 and so on).

## Wire and cable labels

Type the wires as a list. `W1-W20` or `X1:1-12` makes a range, and leading
zeros are kept (`W01-W12`). Types: self-laminating wrap (printed part once
round the wire, clear part over it), plain wrap, flag, and heat-shrink sleeve.
The list is kept in the label under **Data**, so you can change it there.

## Terminal strip

One strip with all terminals or patch panel ports at the right pitch, with
lines between them and the text turned if you like. Measure the pitch over ten
terminals and divide by ten: a small error adds up over a long strip. Print
one and hold it against the terminals first.

## Where this comes from

- ASME A13.1: published size and colour summaries of pipe marker makers.
- DIN 2403: colour table in TRGS 201 annex 3.
- BS 1710: colour names from the WRAS guide; the screen colours are close to
  the BS 4800 paint colours, not exact.
- CLP: Regulation (EC) No 1272/2008. Texts © European Union, CC BY 4.0; see
  [ui/hp/LICENSE.txt](../ui/hp/LICENSE.txt). Diamonds: UNECE artwork.
