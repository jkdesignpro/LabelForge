# When a printer cannot print

A label printer is sometimes off, out of labels, or unplugged. LabelForge can
print on another printer instead, keep the job until the printer works again,
and send an email when a person is needed.

All of this is set per printer, in *Printers…*, under **If it cannot print**.
Nothing changes for a printer where none of it is set: a print that cannot be
sent fails with a message, as before.

## What counts as "cannot print"

- The printer cannot be reached: it is off, the cable is out, the address is
  wrong, or the computer that shares it is off.
- The printer's driver or print queue refuses the job.
- With **Ask if ready** ticked (network printers that speak ZPL, EZPL or
  TSPL): the printer answers that it is out of labels or ribbon, that its lid
  is open, or that it is paused. A printer that does not answer the question
  is not held back. NOT PROVEN on a real printer yet.

A mistake in the label is something else: a barcode with wrong data, a
question without an answer, a label that is not approved. Such a print fails
at once and is not sent to the backup printer or kept waiting, because it
would fail there too.

A printer that takes the job and then jams is not noticed. LabelForge knows
that the job was sent, not that the labels came out.

## Backup printer

Choose another printer as **Backup printer**. When the printer cannot print,
the whole job goes to the backup printer. The message says so, and so does
the print history (the printer column has a `*`; point at it to read why).

- Choose a printer that takes the same labels. The job is made again for the
  backup printer, so another make or resolution is fine, but LabelForge does
  not check what is loaded in it.
- The backup of a backup is not used.
- If the job was already partly sent when the printer failed, it does not go
  to the backup printer, because labels would come out twice. The message
  says to print the rest with *Only labels*.

## Jobs wait

Tick **Jobs wait**. A job that cannot print (on the printer or its backup)
is then kept, and LabelForge tries again every 30 seconds while it is open.

- Jobs for one printer print in the order they came. A new job for a printer
  with waiting jobs waits behind them.
- Serial numbers and counters are taken when the job is made, not when it
  prints, so the numbers on the labels are in the order of the jobs.
- A waiting job is not in the print history. It gets there when it prints,
  with a note saying since when it waited.
- Waiting jobs are kept on disk and are still there after LabelForge or the
  computer was restarted. They are in the app's own data folder, in `queue`.

**History** in the toolbar shows a number when jobs wait. The window lists
them above the history:

| Button | What it does |
|---|---|
| Print now | Tries this job at once, and says why it still waits |
| Move to… | Prints it on another printer (designers and above) |
| Remove | Takes it out of the queue; it is not printed (designers and above) |

A job that fails for another reason while it waits (for example, its label
needs an approval that was taken back) stays in the list, marked *Cannot
print as it is*, until someone presses *Print now*, moves or removes it.

Prints from Odoo, a watched folder and other programs wait in the same way.
Odoo is told "Waiting for the printer", and the job counts as done there.
Over HTTP the answer has `"waiting": "why"` (see
[AUTOMATION.md](AUTOMATION.md)).

A printer shared by another computer: if "Jobs wait" is ticked for the
printer on the computer that shares it, the job waits there, and that
computer prints it. Tick it on this computer too if jobs should also wait
while the other computer is off.

## Email alerts

*Settings… > Email alerts* sends an email through your own mail server
(SMTP) when:

- **A print fails** that nobody watches: one asked for by Odoo, a watched
  folder or another program. A person printing at the screen sees the
  message there and gets no email.
- **A job has waited** longer than a number of minutes for its printer. One
  email per job.
- **A backup printer printed** instead of the printer that was asked for.

| Field | Meaning |
|---|---|
| Mail server | Name of the SMTP server, e.g. `smtp.example.com` |
| Security | STARTTLS (port 587), TLS from the start (port 465), or not encrypted (port 25, only inside your own network) |
| Port | Empty = the usual port for the security chosen |
| User name, password | Empty user name = no log-in. The password is kept in the keychain of the computer, not in the settings file |
| From | The address the emails come from |
| To | One or more addresses, with commas between them |

*Send a test email* tries the settings as they are in the window, before
they are saved. The same thing about the same printer is told at most once in
ten minutes, so a printer that is off does not fill a mailbox.

With STARTTLS or TLS the mail server must show a certificate that the
computer trusts: one from a public certificate authority, or from your own
one if that is installed on the computer. Otherwise nothing is sent, not
even the log-in, and the message says that the certificate is the reason.

Emails are sent while LabelForge is open on the computer that prints. NOT
PROVEN against a real mail server yet: it is tested against a stand-in
server only (plain, STARTTLS and TLS, with a log-in). Mail providers that
want a log-in through the browser (OAuth) instead of a password need an "app
password".
