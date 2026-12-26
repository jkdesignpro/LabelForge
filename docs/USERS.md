# Users, label versions and approval

Three things that belong together in a shop where more than one person
touches the labels: who may do what, what a label looked like before, and
which version may be printed.

All three are off until you turn them on. Without users, LabelForge works as
before: everyone who opens it can do everything.

## Users

**Settings > Users > Add a user…** The first user must be an administrator,
and is logged in at once. From then on LabelForge asks for a name and a
password when it starts.

| Role | May |
|---|---|
| Operator | Print at the print station. Sees nothing else. |
| Designer | Also make and change labels, and print from the designer. |
| Approver | Also approve labels. |
| Administrator | Also settings, printers, connections, counters and users. |

- The name of who is logged in is at the top right. Click it to log out or
  to change your own password.
- **Log out after … minutes without use** locks the window when nobody is
  there. Work that was open stays open for the next person who logs in.
- **Users folder**: point several computers at one shared folder and they
  have the same users.
- The print history says who printed each run.
- Passwords are at least 4 characters, so a PIN works for operators. Use a
  longer one for administrators.

### What this protects, and what it does not

Passwords are stored as salted PBKDF2-SHA256 hashes (600,000 rounds) in
`users.json`; nobody can read a password from that file. The rules are
checked by the part of LabelForge that does the work, not only hidden on the
screen.

It keeps people to their own job inside LabelForge. It is **not** protection
against someone who can change files on the computer or in the shared
folders: they can edit a label file, or remove `users.json`. Use the access
rights of Windows, macOS or the file server for that: give operators read
access only to the labels folder and the users folder.

Printing that runs by itself (Odoo, the watched folder, other programs over
HTTP, printers shared with other computers) does not need anyone to be logged
in. It goes on while the window shows the login.

If the only administrator forgets the password: close LabelForge and remove
`users.json` from the users folder (by default the settings folder of
LabelForge). All users are gone then, and you start again.

## Label versions

Every time a label **in the labels folder** is saved, LabelForge keeps a
copy. **Versions…** in the designer shows them, newest first: when it was
saved, by whom, a note, and a picture.

- **Changed since version N** lists what is different from the version
  before: objects added, removed, moved, resized or changed, the label size,
  variables and data source.
- **Note**: write down what changed or why.
- **Open this version** puts an old version in the designer. Nothing is lost:
  when you save, it becomes the newest version, with the note "Back to
  version N".
- Saving without changing anything does not make a version.
- A label that was changed or copied into the folder outside LabelForge is
  taken in as a new version the next time it is opened.
- The newest 50 versions of a label are kept, and every approved one.

The versions are in the hidden folder `.versions` inside the labels folder, so
a backup of the labels folder has them too. Open labels from the folder with
**New… > Labels folder**. Labels saved elsewhere have no versions.

## Approval

In **Versions…**, an approver presses **Approve** on a version. The list
shows who approved it and when.

With **Settings > Label versions > Print only approved labels**:

- The print station, Odoo (button and rules), the watched folder and other
  programs print the **newest approved version** of a label. A designer can
  go on changing and saving the label; production keeps printing the approved
  version until a newer one is approved.
- A label without an approved version is shown as *not approved* and does
  not print there.
- Printing from the designer still works for every version, for test prints.
  The print history shows the version number of every run, so a test print
  can be told from a production print.
- **Approved by someone else** adds a second pair of eyes: a version cannot
  be approved by the person who saved it.

**Take back the approval** withdraws it; the approved version before it
prints again, if there is one.

Approval without users works too (anyone can approve then), but the record
does not say who.
