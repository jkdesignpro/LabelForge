# Both sides, batches, header and end labels

A label can have up to four parts. Each part has its own design and the same
size:

| Part | Prints |
|---|---|
| Front | once for every label |
| Back | on the other side of every label |
| Header label | once before each batch |
| End label | once after each batch |

Switch them on under **Label > Sides, batches**. Buttons above the label then
choose the part you are designing. New and pasted objects go on the part that
is open, and *Select all* takes the objects of that part only. All parts share
the label's variables and data.

Two templates show it: *Parts in batches, with header label* and *Hang tag,
both sides*.

## Batches

A print run is one batch, or is cut into batches:

- **after a number of labels**, for example a bag of 10 parts, or
- **when a value changes**, for example a new batch for each order number in
  the data. Choose a variable or a data column. Sort the data by that value
  first: a value that comes back later starts a new batch again.

Every label, on any part, can show where it is:

| Write | Shows |
|---|---|
| `{batch_no}` | number of this batch in the run, from 1 |
| `{batch_of}` | number of batches in the run |
| `{batch_labels}` | labels in this batch |
| `{batch_pos}` | place of this label in its batch, from 1 |

So `{batch_pos} of {batch_labels}` prints `3 of 10`, also without header or
end labels and without cutting the run into batches (then the run is the
batch). A variable of your own with one of these names wins.

## Header and end labels

A header label takes its values from the first label of its batch, an end
label from the last one. Both can also show values of both ends of the batch:
`{first.sn}` and `{last.sn}` are the value `sn` of the first and last label.
`S/N {first.sn} to {last.sn}` prints `S/N 0041 to 0050`.

Header and end labels use no serial or counter numbers and are not counted in
the print history, which counts labels.

When you print only part of a run (*Only labels 5 to 12*, or a reprint), a
header label prints if the first label of its batch is among them, an end
label if the last one is.

A printer set to **cut after the job** cuts after each batch instead, when the
label has batches or a header or end label. (NOT PROVEN on a real cutter.)

RFID: only the labels themselves get their tag written, not header and end
labels.

## Both sides

Tick **Print on both sides** and design the back under *Back*.

How the back comes out depends on the printer:

- **A printer that works through its own driver** (type *Any other printer
  installed on this computer*): LabelForge asks the driver to print both
  sides. The driver's own two-sided setting is left alone for labels with one
  side. NOT PROVEN on a real two-sided printer yet.
- **The system print dialog and PDF export**: every label is a front page
  followed by a back page. Choose two-sided printing in the dialog.
- **Zebra, Godex and TSC label printers** print one side at a time. The back
  of each label comes out as the next label, for example to fold over or to
  stick back to back.

A header or end label has no back. Where the printer turns the page, it gets
an empty back, so that fronts stay on fronts.

**The page turns** says how the sheet is turned over: side to side like a book
page, or top to bottom like a notepad. On sheets with several labels the backs
are placed so that each sits behind its own front. Print one sheet on plain
paper and hold it against the light before a big run.

## Other programs, Odoo and the print station

Batches, header and end labels and the back belong to the label, so they print
the same way from the print station, from Odoo, from a watched folder and over
HTTP. Nothing has to be set there.

## Older versions

A label that has more than a front is saved as file format 2. LabelForge 0.7
and older say that it was made by a newer version, instead of printing all
parts on top of each other. Labels with only a front stay format 1.
