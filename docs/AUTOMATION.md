# Sharing printers and printing from other software

## Share printers between computers

On the computer with the printers: **Settings → Share printers**, then *Save*.
It shows an address, a port (9180) and an access key. The computer's firewall
may ask to allow LabelForge.

On the other computers: **Printers… → Printer type: A printer shared by
LabelForge on another computer**. Fill in the address and key and click *List
its printers*.

The traffic is plain HTTP, protected only by the key. Use it on a network you
trust, never over the internet. Labels that read picture files from a folder
cannot be printed on a shared printer yet; embedded pictures can.

Shared counters: point *Counters* in Settings at the same network folder on
every computer, and no number is ever used twice.

## Labels for automatic printing

Choose a **labels folder** in Settings. Every `.lfl` file in it can be printed
by its name, e.g. `Part tag`, or `Stores/Part tag` in a sub-folder. The same
folder feeds the print station.

With **Print only approved labels** in Settings, printing by name prints the
newest approved version of the label, and refuses a label that has none; see
[USERS.md](USERS.md). The print history shows what asked for each run
(*Another program*, *Watched folder*, *Odoo*).

A label's batches, header and end labels and its back print here as they do
from the print window; see [BATCHES.md](BATCHES.md). The number of labels you
ask for counts labels, not header and end labels.

A label with a weight from a scale: when the request has no value for that
variable, the computer that prints reads its own scale, and prints nothing
if it cannot. A value in the request is kept. See [SCALES.md](SCALES.md).

## Print over HTTP

Turn on *Share printers*. Send the access key with every request.

```sh
curl http://192.168.1.20:9180/api/print \
  -H "Authorization: Bearer YOUR-KEY" \
  -d '{"label": "Part tag", "printer": "Godex", "quantity": 2, "values": {"part": "10098101"}}'
```

| Request | What |
|---|---|
| `GET /api/status` | Is it running |
| `GET /api/printers` | Shared printers |
| `GET /api/labels` | Labels in the labels folder |
| `POST /api/print` | Print one label file (below) |
| `GET /` | The page for phones and browsers, see [PHONE.md](PHONE.md). It lists more requests, for forms and scales |

Fields of a print request:

| Field | Meaning |
|---|---|
| `label` | Name in the labels folder |
| `printer` | Name in LabelForge; may be left out if there is only one |
| `quantity` | Number of labels (1 if left out) |
| `values` | Answers to the label's questions |
| `records` | Several records: `[{"values": {"part": "A1"}, "copies": 3}]` |

The answer is the line for the print history, with the number of labels and
the first and last values (such as the serial numbers that were used), or
`{"error": "…"}`.

If the printer could not print and its jobs wait (see [QUEUE.md](QUEUE.md)),
the answer has `"waiting"` with the reason. The labels are then not printed
yet: LabelForge prints them when the printer works again. `"note"` says so
when the backup printer printed instead.

## Print by dropping a file

Turn on *Watch a folder* and choose the folder.

- **`.csv`**: one label per row. Columns `label`, `printer` and `copies` say
  what to print; every other column is a value. Without a `label` column the
  file is named after the label: `Part tag.csv`.
- **`.json`**: a print request as above.

Write the file under another name (such as `.tmp`) and rename it when it is
complete. LabelForge moves it to `printing`, then to `done` or `failed`; a
failed file gets a `.txt` with the reason. Files left in `printing` after a
crash are not printed again by themselves.

Checked with LabelForge's own tests, not yet with a real shop system.
