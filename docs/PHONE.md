# Print from a phone or a browser

A phone, a tablet or any other computer can print labels on the printers of a
computer that runs LabelForge. Nothing is installed on the phone: it opens a
page in its browser. The page comes from LabelForge itself, not from the
internet.

Use it to print a bin label while standing at the shelf, or to give a second
workplace a print screen without installing LabelForge there.

## Switch it on

On the computer with the printers:

1. *Settings… > Folders*: choose the **labels folder** and save your labels
   (and [forms](FORMS.md)) there. The page offers what is in this folder.
2. *Settings… > Sharing and automation*: tick **Share printers** and save.
   LabelForge shows the **Address**, the **Access key**, and under **Phone or
   browser** the address of the page, such as `http://192.168.1.20:9180/`.
3. On the phone, either
   - press **QR code** in the settings and scan it with the phone's camera.
     The page opens ready to print; or
   - type the address into the browser and type the access key once.

The phone must be on the same network as the computer (the shop's Wi-Fi),
and LabelForge must be running on the computer. If the page does not open,
the firewall of the computer may be blocking the port: allow LabelForge
when Windows or macOS asks, or open the port shown in the settings.

Add the page to the phone's home screen to open it like an app.

## Print

- The list shows the **forms** first, then the labels by folder. Type in
  *Find a label* to shorten it.
- Tap one, answer its questions, set how many, choose the printer, and look
  at the picture of the label. **Print** stays grey while something is
  missing, and the bar at the bottom says what.
- A form looks as it does in the print station: fields, pick lists, big
  buttons, tick boxes, dates. A weight has a **Weigh** button. It reads the
  scale of the computer, not anything on the phone.
- **A label with a data source** (a spreadsheet, a database, Odoo) starts
  with *Scan or type to find the record*. Scan a barcode with a scanner
  that types, or type a few letters. A value that is exactly what you
  scanned is taken at once; otherwise the page shows the first eight records
  that match, and you tap one. The picture then shows the label with that
  record. *How many* is multiplied by the quantity column of the data
  source, when it has one. After the print the box is empty again, ready
  for the next scan.
- After the print the screen is ready for the next label. Fields with *Keep
  answer* (forms) or *Remember* (labels) keep what you typed.
- **Your name** (asked together with the key, optional) is written in the
  print history of the computer: `Jacob (phone or browser)`.
- **Key** at the top changes the key or the name. **Back** returns to the
  list.

Everything is checked and printed by the computer, in the same way as from
its own print station: approved versions only when that is switched on,
serial numbers and counters, backup printers and waiting jobs, the print
history.

## What it cannot do

- From a label with a data source it prints **one record at a time**. A
  whole list, or a range of it, prints at the computer.
- A **form** cannot use a data source: only a label on its own can.
- It does not change labels, forms or settings, and it does not show the
  print history.
- It does not use the camera of the phone to scan barcodes into a field.
  Browsers allow that only on encrypted pages. The keyboard of the phone, or
  a scanner that types, works.
- The system print dialog (sheets on an office printer) is not offered:
  the page prints on the label printers set up in *Printers…*.

## Safety

- **The traffic is not encrypted.** Use it only on a network you trust, not
  over the internet. To print from outside, use a VPN into the shop network.
- **The access key is the lock.** Whoever has it can print the labels of the
  labels folder on the shared printers, and see pictures of them. They
  cannot open or change anything else. It is the same key that other
  computers and programs use (see [AUTOMATION.md](AUTOMATION.md)).
- The phone keeps the key in the browser's storage for this page, so it is
  asked only once. **New key** in the settings locks every phone and
  computer out until it gets the new key.
- The QR code holds the key. Do not leave it on the screen, and do not print
  it for everyone to see.
- **Records**: whoever has the key can search the data sources of the
  labels in the labels folder, and so read their records, eight at a time.
  The data is read by the computer, with its own saved connections; no
  password of a database or of Odoo goes to the phone. The computer reads
  the data when the label is opened and again when it is older than two
  minutes, and it prints only a record that is in the data at that moment,
  not what the phone remembers.
- The page itself holds no secrets and can be opened without the key. It
  shows nothing of the computer until the right key is typed. A wrong key is
  answered slowly, to slow down guessing.
- With users set up in LabelForge, the page still asks for the key only, not
  for a user. Think of the key as an operator's log-in that several people
  share. The name in the print history is what the person typed.

## For programs

The page uses requests that your own programs can use too, with the same
`Authorization: Bearer <access key>` header as in
[AUTOMATION.md](AUTOMATION.md):

| Request | What it does |
|---|---|
| `GET /api/forms` | The forms in the labels folder: `[{"name", "folder"}]` |
| `POST /api/screen` with `{"form": "Goods in"}` or `{"label": "Stores/Part tag"}` | The form, or the questions of the label as a form: fields, kinds, choices |
| `POST /api/screen/find` with `{"label": "Stock label", "text": "P-1"}` | For a label with a data source (`/api/screen` then has `"find": {"columns", "records"}`): `{"columns", "hits", "total", "one"}`. `hits` are the first eight records, each a list of values; `one` says that the text is exactly a value of one record |
| `POST /api/screen/preview` with also `"values": {…}, "quantity": 2` | What would print: for each label its name, number, picture (SVG) and what is wrong |
| `POST /api/screen/print` with also `"printer": "Godex", "by": "Jacob"` | Prints. The answer has `text`, `waiting` and the print `records` |
| the last two, for a label with a data source, with also `"record": ["P-1", "Bolt", "2"]` | The record to show or print: one of the `hits`, as it came. It is refused when it is not in the data any more |
| `POST /api/weigh` with `{"scale": "*", "unit": "g", "decimals": 0}` | Reads a scale of the computer: `{"text": "1250"}` |
