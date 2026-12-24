# Forms

A form is a print screen of your own for the print station. It asks the
person who prints for a few things, typed, picked from a list, pressed on big
buttons or weighed, and prints one or more labels with the answers.

Use a form when:

- one job needs **several labels** (a tag for the part, a label for each
  box, a hold tag only when the part failed);
- the people who print should see **only what they must fill in**, in your
  words and your order, with buttons big enough for gloves;
- the same answer goes onto more than one label.

A label on its own already asks its questions in the print station. A form is
for when that is not enough.

## Make a form

*Forms…* in the toolbar. Choose the labels folder in *Settings* first: forms
are kept there, next to the labels they print, as files that end in `.lff`.

On the left you build the form. On the right you see it as the print station
will show it, and under it the labels as they would print. Type in the form
on the right to try it.

### The form itself

| Field | Meaning |
|---|---|
| Name | The name in the print station. Also the name of the file |
| Note | A line under the name for the person who prints |
| Side by side | One, two or three fields in a row |
| Ask how many | Show a quantity. Labels without their own number print this many |
| Printer | Always print on this printer, or let the person choose |

### Labels it prints

Add each label that the form prints. They print in this order. For each one:

| Field | Meaning |
|---|---|
| Label | A label from the labels folder |
| How many | Empty: the quantity that the form asks for (or 1). A number: always that many. The name of a number field: as many as the person filled in there. 0 prints none |
| Only when … is | Print this label only when a field has this answer, e.g. the hold tag only when *Result* is `Hold` |
| Printer | Print this label on another printer than the rest of the form |

### What it asks for

**Add the labels' questions** makes a field for each *Ask when printing*
variable of the form's labels, with its text, choices, rules and scale. That
is the quick start. Change, reorder (↑ ↓) and remove (×) as you like.

Each field has a **Caption** (what the person reads) and **Fills in**: the
name of the value in the labels that gets the answer. That is a variable of
the label, or simply `{name}` in a text or barcode of the label. Every label
of the form that uses the name gets the same answer.

| Kind | What the person sees | Settings |
|---|---|---|
| Text | A field to type or scan into | At the start, Capital letters |
| Number | A field for a number | At the start, Smallest, Largest. A decimal comma is fine |
| Pick list | A drop-down list | Choices, At the start |
| Big buttons | One big button for each choice | Choices, At the start |
| Tick box | A box to tick | What the labels get when it is ticked (`Yes` if empty) and when it is not |
| Date | A date picker | At the start (`today`, or a date written as `2026-12-24`), Written as: e.g. `{DD}/{MM}/{YYYY}` |
| Weight from a scale | A field with a **Weigh** button | Scale, Weight in, Decimals, Smallest, Largest. See [SCALES.md](SCALES.md) |
| Heading | A line of text across the form | |

**Must be filled** stops the print while the field is empty. **Keep answer**
leaves the answer in the field after a print; the other fields go back to
how they start.

**Save** writes the form. A form with a mistake (no name, no label, two
fields that fill in the same value) is not saved, and the message says what
is wrong.

## Print from a form

*Print station*: forms are at the top of the list, under **Forms**.

- Fill in the fields. Enter moves to the next field, so a scanner that sends
  Enter after each code walks through the form. Printing is from the Print
  button only.
- The labels that will print are on the right, each with its number. They
  change as you answer: a label with *Only when* comes and goes.
- What is wrong is said at the bottom, and Print stays grey until it is put
  right.
- A weight that is still empty is read from the scale when you press Print.
- Everything is checked before the first label comes out. If one of the
  labels cannot print (an answer missing, a label that is not approved, a
  printer that is not there), none prints.
- After the print the form is ready for the next part.

Each label of a form is its own line in the print history, and can be
reprinted from there.

## Good to know

- Forms print the labels **as they are in the labels folder**. With
  *Print only approved labels* switched on in Settings, a form prints the approved
  version of each label, like every other way of printing.
- A backup printer, waiting jobs and email alerts work for forms as for
  other prints. If a printer fails after some labels of the form were sent,
  the message names what was sent and what was not.
- Serial numbers and counters of each label go on as usual.
- A form itself has no versions and no approval. Its labels have.
- Making, changing and deleting forms needs the role *Designer* or above.
  Printing from a form needs *Operator*.
- The system print dialog (sheets on an office printer) is not offered for
  forms: a form prints on the label printers set up in *Printers…*.
- A form file is plain JSON, like a label. It can be copied to another
  computer together with its labels.
