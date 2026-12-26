# Rebo SMS-R1

The SMS-R1 is a thermal-transfer print-and-cut system for signs, pipe markers
and labels. LabelForge designs for it and prints through Rebo's own driver.

> **NOT PROVEN.** Everything here was built from Rebo's user manual and driver
> 1.21.8.1 and tested without the machine. Nothing has been printed on a real
> SMS-R1 yet.

## What LabelForge does

- **Label for the SMS-R1**: under *Label*, set *Made for* to *Rebo SMS-R1*
  and choose the tape. The designer shows the tape colour, sets 300 dpi and
  offers sizes for 103 mm tape in the stock list.
- **15 ribbon colours**: every colour field becomes a list of ribbons (Black,
  White, Yellow, Orange, Red, Green, Brown, Blue, Pink, Purple, Gray, Silver,
  Gold, Dark Blue, Light Blue), with the exact colour values the driver uses to
  pick a ribbon. Symbols and SVG drawings can be recoloured to a ribbon.
- **30 tapes**: White, Transparent, the yellow, orange, red, green, blue and
  brown sign and pipe-marker colours, and the special tapes in Rebo's driver.
- **Cut lines**: any rectangle, ellipse or shape can be a cut line, or take
  the outline from an SVG file. It is sent as the closed magenta (255, 0, 255)
  hairline that Rebo's manual asks for, and never printed.
- **Checks** while you design: ribbons needed, whether there is a cut line,
  labels wider than 103 mm or longer than 2500 mm, open cut lines, colours
  that are not a ribbon, lines thinner than a printer dot, and photos (the
  machine prints solid colours only).
- **Templates**: warning sign, pipe marker, machine plate, valve tag, first aid.

## Setting it up

Rebo makes a driver for **Windows** only. It handles the network (Ethernet)
and USB connection to the machine, so LabelForge does not need to know which
one you use.

1. On a Windows computer, connect the SMS-R1 to the network and install
   Rebo's driver as their manual describes.
2. In LabelForge there: **Printers… → Printer type: Rebo SMS-R1**, then pick
   the installed printer. *Driver settings…* opens Rebo's own settings window;
   your choices are saved with the printer in LabelForge.
3. For **Mac and Linux**, or more Windows computers: turn on **Settings →
   Share printers** on that Windows computer, and add it elsewhere as
   *A printer shared by LabelForge on another computer*.

Rebo's *SMS-R1 Manager* window is part of their driver and works the same as
from any other program. Label size, white primer, black overprint, ribbon
saving, laminate and group cutting are chosen there. Without a cut line in the label, the Manager
adds a rounded rectangle.

## First test on the machine

1. *Print test label* on white tape with the black ribbon. Measure the 10 mm line.
2. The *Machine plate* template: two ribbons, a QR code and a cut line.
3. The *Valve tag* template: curved text and a round cut.
4. Note the results in [TESTING.md](TESTING.md).

## Printing without Rebo's driver (research)

A direct connection from any system would need the language that the driver
sends. What the text inside the driver files shows:

- Jobs look like ZPL with additions: `^XA`, `^PW`, `^LL`, `^LH`, `^PQ`, `^XZ`,
  a ribbon choice (`^RR<number>,<name>`), binary bitmaps (`^FO` with `^GFB`)
  per ribbon, and pen commands for the knife (`^RPM` move, `^RPD` down,
  `^RPU` up).
- The driver searches the network with UDP port 50020 and reads the ribbons
  and tape over port 9101.

The exact parameters are not public, so LabelForge does **not** send this
language: a wrong guess could waste ribbon or damage the cutter. Three small
jobs saved with the Manager's *Print to file* option would show the format:

1. a 20 mm black square,
2. a 20 mm red square,
3. a black square with a magenta cut line around it.
