# Which printers work, and how

LabelForge draws the label itself and sends the printer a picture of it, in
the printer's own language. So what a printer needs is one of the languages
below, or a driver installed on the computer.

| Printer type in *Printers…* | For | Proven on a real printer |
|---|---|---|
| Zebra, Honeywell (ZSim2), or any printer that understands ZPL | Zebra; Honeywell set to ZSim2; Godex in ZPL emulation; many others | not yet |
| Godex (EZPL) | Godex, e.g. the RT863i | not yet |
| TSC and compatibles (TSPL) | TSC and the many printers that copy it | not yet |
| SATO (SBPL) | SATO, e.g. CL4NX, CL6NX | not yet |
| Rebo SMS-R1 | see [SMS-R1.md](SMS-R1.md) | not yet |
| Any installed printer | everything that has a driver on this computer | through the system print dialog |
| A printer shared by another LabelForge | see [AUTOMATION.md](AUTOMATION.md) | tested between two computers' programs |

A printer that is not in the list still works as **Any installed printer**
when its maker's driver is installed.

## SATO (SBPL)

**NOT PROVEN on a real SATO printer yet.** The job is made from SATO's
programming manual and checked by a program that reads it back. Print a test
label first, and tell us what came out.

Set the printer up as *SATO (SBPL)*, connection *Network*, port 9100, and its
resolution (203, 305 or 609 dpi; choose 200, 300 or 600).

What LabelForge sends for each label, every command after the ESC character
(1B hex):

| Sent | Meaning |
|---|---|
| `A` | start of the label |
| `A1` + height and width in dots | the size of the label, 4 digits each (`A1V`height`H`width when one is 9999 or more) |
| `V` + number, `H` + number | where the picture goes, in dots down and across, counted from 1 |
| `GB` + bytes across + rows of 8 dots down + the picture | the picture in binary, 3 digits each; a 1 prints a dot |
| `Q` + number | how many of this label, up to 999999 |
| `Z` | end of the label |

Only the part of the label that has something on it is sent. A picture of
more than 999 bytes across or 999 times 8 rows down goes in several pieces.
The same label many times goes once, with the quantity.

What is **not** sent, and so stays as it is set in the menu of the printer:
darkness, speed, ribbon or heat-sensitive labels, the label sensor (gap, black
mark, continuous), cutter, peeler and tear-off. *Check status* and *Ask if
ready* are not there for a SATO printer, and RFID is refused.

Not in the manual in plain words, and so the first thing to look at on the
test label: that the highest bit of a byte is the dot on the left. The
manual's own example of a frame only gives a frame that way round.

Source: SATO, *CL4NX/CL6NX Programming Reference*, the pages on Start (A),
Stop (Z), Print quantity (Q), Vertical and horizontal print position (V, H),
Media size (A1) and Graphic print (G), read at
<https://www.manualslib.com/manual/1568178/Sato-Cl4nx.html> (pages 27, 29,
35, 36, 323, 324, 333). The frame example is in the older SATO XL400 manual.

## Honeywell

Honeywell's printers understand ZPL through what Honeywell calls **ZSim2**.
Honeywell lists it among the command languages of the PM45: "C# for Smart
Printing, DPL, Direct Protocol (DP), Fingerprint (FP), IPL, PDF, XML,
ZSim2 (ZPL-II)"
(<https://automation.honeywell.com/gb/en/products/productivity-solutions/printers/industrial-printers/pm45>).

So: set the command language of the printer to ZSim2 in its own menu or web
page, and set it up in LabelForge as *Zebra, Honeywell (ZSim2), or any
printer that understands ZPL*.

**NOT PROVEN on a real Honeywell printer yet.**

### Why not DPL, Fingerprint or IPL

LabelForge does not speak Honeywell's own languages yet. For DPL (also the
language of the older Datamax printers) the Datamax programmer's manual
describes how a picture is stored in the printer and then placed on a label,
but from the manual alone it is not sure which way up the stored picture
comes out, and which memory of the printer to name. A wrong guess prints
labels upside down or not at all, so it waits for a printer to try it on. An
older Datamax printer without ZPL works as **Any installed printer** with
Honeywell's driver.

Source: Datamax, *A-Class Programmer's Manual*, read at
<https://www.manualslib.com/manual/226868/Datamax-A-4310.html> (pages 36, 49,
147 to 149, 269).
