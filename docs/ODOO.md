# LabelForge and Odoo

There are two ways to use them together.

| | Data from Odoo in LabelForge | Print from Odoo |
|---|---|---|
| What it does | You are in LabelForge and pick products, lots or orders from Odoo to print. | You are in Odoo and press **Print label**, or a receipt prints its labels by itself. |
| Extra app in Odoo | No | Yes, from the folder `odoo/` |
| Odoo version | 14 to 20 | 20 |
| Odoo Online | On the Custom plan | No: Odoo Online does not allow extra apps |
| Odoo.sh or your own server | Yes | Yes |

Both were tested with Odoo 20.0 Community in a test database. Print from Odoo
is **NOT PROVEN** in a live company yet, so try it in a copy of your database
first.

## Install the app in Odoo

1. Copy the folders `odoo/labelforge` and `odoo/labelforge_mrp` to the add-ons
   folder of your Odoo server. On Odoo.sh, put them in your own repository.
2. Restart Odoo. Turn on developer mode, open **Apps** and choose **Update
   Apps List**.
3. Install **LabelForge**. If you use Manufacturing, its part installs by
   itself.

## Connect LabelForge

1. In Odoo, make an API key: your picture > **My Preferences** > **Security** >
   **Create API Key**. The user needs the right *LabelForge: print station*;
   inventory administrators have it.
2. In LabelForge, set up your printers, and open **Settings**.
3. Choose the **labels folder**. Odoo can print the labels in it.
4. Turn on **Print jobs from Odoo**. Under **Connections**, add your Odoo with
   its address, database and API key.
5. Press **Save**. It says "Connected to Odoo" and your labels and printers
   appear in Odoo, under **Inventory > Labels**.

LabelForge must be running on the computer that has the printer. Several
computers can be connected at the same time. LabelForge asks Odoo for work, so
Odoo does not need to reach your network.

## Print

Press **Print label** on a product, lot, transfer or manufacturing order. In
lists, select some lines and use the **Actions** menu; that also works for
stock, locations and contacts. Choose the label, printer and number of copies.

**Inventory > Labels > Print jobs** shows what was printed, for what, by whom
and with which serial numbers. A job that failed says why, and can be printed
again from there.

## Set up a label

Open the label under **Inventory > Labels > Labels**.

- **What goes on the label**: every question and data column of the label, and
  what Odoo fills in. LabelForge guesses from the name: `part`, `lot`, `qty`
  or `barcode` are filled in at once. *Another field* takes any field from
  Odoo, as a path:

  | Starts with | Is |
  |---|---|
  | `product.` | the product, e.g. `product.weight`, `product.categ_id.name` |
  | `lot.` | the lot or serial number, e.g. `lot.ref` |
  | `line.` | the line of the transfer |
  | `order.` | the transfer or manufacturing order, e.g. `order.partner_id.city` |
  | `record.` | whatever you pressed the button on |

- **How many**: one label for each line, or one for every unit.
- **Labels for**: each product line, or one label for the whole order.
- **Print by itself**: when a receipt, delivery, transfer or manufacturing
  order is done. It can be limited to some products. A problem with a label
  never stops the receipt or order; it shows as a failed print job.
- **Write back to Odoo**: serial numbers that LabelForge makes can become the
  lot or serial numbers of the product, or go in a text field. For an open
  manufacturing order they are also filled in as the numbers it produces.

## Good to know

- Values are read, and numbers written, with the rights of the person who
  prints.
- No label prints twice because of a lost connection. If LabelForge stops in
  the middle of a job, the job is marked as failed and you decide.
- *Print again* makes a new job. Values from Odoo are the same, but counters in
  LabelForge give new numbers. To repeat the exact same numbers, reprint from
  the History in LabelForge.
- Finished jobs are removed from the list after 90 days.
