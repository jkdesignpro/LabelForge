import re
from datetime import datetime

from markupsafe import Markup

from odoo import _, api, fields, models
from odoo.exceptions import UserError, ValidationError
from odoo.tools import html2plaintext
from odoo.tools.safe_eval import safe_eval

MAX_LABELS = 100_000

# What a value of a label can be filled with, as (key, title, words that a
# value with this name probably means).
SOURCES = [
    ('code', 'Product code', 'code partno partnumber part pn sku itemcode item article artikelnummer reference defaultcode internalreference'),
    ('name', 'Product name', 'name description desc product productname title omschrijving naam'),
    ('barcode', 'Product barcode', 'barcode ean ean13 gtin upc'),
    ('lot', 'Lot or serial number', 'lot lotno lotnumber batch batchno batchnumber serial serialno serialnumber sn charge'),
    ('expiry', 'Expiry date', 'expiry expirydate expires exp bestbefore useby expirationdate'),
    ('qty', 'Quantity', 'qty quantity count amount aantal'),
    ('uom', 'Unit of measure', 'unit uom'),
    ('order', 'Transfer or order number', 'order orderno ordernumber job jobno jobnumber mo workorder transfer receipt picking'),
    ('origin', 'Source document', 'origin source po pono purchaseorder so salesorder'),
    ('partner', 'Customer or supplier', 'customer supplier vendor client partner klant leverancier'),
    ('location', 'Location', 'location bin shelf rack locatie'),
    ('path', 'Another field', ''),
    ('ask', 'Ask when printing', ''),
    ('text', 'Fixed text', ''),
    ('label', "The label's own value", ''),
]
ROOTS = ('record', 'product', 'lot', 'line', 'order')


class LabelforgeLabel(models.Model):
    """A label made in LabelForge, and what Odoo fills in on it."""
    _name = 'labelforge.label'
    _description = 'Label'
    _order = 'sequence, name'

    name = fields.Char(required=True, readonly=True, help='Name of the label file in the labels folder of LabelForge.')
    sequence = fields.Integer(default=10)
    active = fields.Boolean(default=True)
    printer_id = fields.Many2one('labelforge.printer', 'Usual printer')
    value_ids = fields.One2many('labelforge.value', 'label_id', 'Values')
    outputs = fields.Json(readonly=True)
    output_names = fields.Char('Numbers this label makes', compute='_compute_output_names')

    per = fields.Selection([('line', 'Each product line'), ('order', 'Each transfer or order')], 'Labels for', required=True, default='line')
    copies = fields.Selection([('one', 'One'), ('qty', 'One per unit of the quantity')], 'How many', required=True, default='one')

    auto = fields.Selection(selection='_selection_auto', string='Print by itself', required=True, default='no')
    product_domain = fields.Char('Only for products', default='[]')

    save_to = fields.Selection([
        ('no', 'Nowhere'),
        ('lot', 'New lot or serial numbers of the product'),
        ('field', 'A field'),
    ], 'Write printed numbers to', required=True, default='no')
    save_value = fields.Char('Number to write', help='Name of the serial number or counter on the label.')
    save_path = fields.Char('Field to write', help='For example lot.ref or product.x_last_serial. It gets the last number that was printed for that line.')

    _name_uniq = models.Constraint('unique(name)', 'This label is already in the list.')

    @api.model
    def _selection_auto(self):
        return [
            ('no', 'No'),
            ('incoming', 'When a receipt is done'),
            ('outgoing', 'When a delivery is done'),
            ('internal', 'When an internal transfer is done'),
            ('transfer', 'When any transfer is done'),
        ]

    @api.depends('outputs')
    def _compute_output_names(self):
        for label in self:
            label.output_names = ', '.join(label.outputs or [])

    @api.constrains('auto', 'printer_id')
    def _check_auto(self):
        for label in self:
            if label.auto != 'no' and not label.printer_id:
                raise ValidationError(_("Choose the usual printer: '%s' prints by itself.", label.name))

    @api.constrains('product_domain')
    def _check_product_domain(self):
        for label in self:
            try:
                self.env['product.product'].search(safe_eval(label.product_domain or '[]'), limit=1)
            except Exception as e:
                raise ValidationError(_('The product filter is not valid: %s', e)) from e

    @api.constrains('save_to', 'save_value', 'save_path')
    def _check_save(self):
        for label in self:
            if label.save_to == 'no':
                continue
            if not label.save_value:
                raise ValidationError(_('Say which printed number to write to Odoo.'))
            if label.outputs and label.save_value not in label.outputs:
                raise ValidationError(_("'%(value)s' is not a number that this label makes. It makes: %(names)s", value=label.save_value, names=label.output_names))
            if label.save_to == 'field':
                field = self._check_path(label.save_path)
                if field is not None and (field.type not in ('char', 'text') or (field.readonly and not field.store)):
                    raise ValidationError(_("'%s' is not a text field that can be changed.", label.save_path))

    # ---------- registered by LabelForge ----------

    @api.model
    def _sync(self, labels):
        """Add new labels and new values. Settings made here are kept."""
        have = {r.name: r for r in self.with_context(active_test=False).search([])}
        for item in labels:
            name = str(item.get('name') or '').strip()
            if not name:
                continue
            label = have.get(name)
            if not label:
                label = have[name] = self.create({'name': name})
            outputs = sorted(item.get('outputs') or [])
            if (label.outputs or []) != outputs:
                label.outputs = outputs
            asked = {str(v['name']): v for v in item.get('values') or [] if v.get('name')}
            label.value_ids.filtered(lambda v: v.name not in asked).unlink()
            old = set(label.value_ids.mapped('name'))
            self.env['labelforge.value'].create([{
                'label_id': label.id,
                'sequence': n,
                'name': value,
                'source': self._guess(value, v.get('kind')),
                'text': v.get('default') or '',
            } for n, (value, v) in enumerate(asked.items()) if value not in old])

    @api.model
    def _guess(self, name, kind):
        """A sensible first choice for a value, from its name."""
        word = re.sub(r'[^a-z0-9]', '', name.lower())
        for key, _title, words in SOURCES:
            if word in words.split():
                return key
        return 'ask' if kind == 'prompt' else 'label'

    # ---------- what to print ----------

    @api.model
    def _item(self, record, qty=1, **roots):
        """One line to print. `roots` are what field paths start from."""
        item = dict.fromkeys(ROOTS, None)
        item.update({'record': record, 'qty': qty, 'uom': '', **roots})
        for key, name, model in (('product', 'product_id', 'product.product'), ('lot', 'lot_id', 'stock.lot')):
            field = record._fields.get(name)
            if item[key] is None and field and field.comodel_name == model:
                item[key] = record[name]
        return item

    def _items(self, records):
        """The lines to print for records of any model."""
        self.ensure_one()
        records.check_access('read')
        lines = getattr(self, '_items_' + records._name.replace('.', '_'), None)
        return lines(records) if lines else [self._item(r) for r in records]

    def _items_product_template(self, records):
        return self._items_product_product(records.product_variant_ids)

    def _items_product_product(self, records):
        return [self._item(p, product=p, uom=p.uom_id.name) for p in records]

    def _items_stock_lot(self, records):
        return [self._item(r, r.product_qty, lot=r, uom=r.product_id.uom_id.name) for r in records]

    def _items_stock_quant(self, records):
        return [self._item(r, r.quantity, uom=r.product_id.uom_id.name) for r in records]

    def _items_stock_move_line(self, records):
        return [self._item(r, r.quantity, line=r, order=r.picking_id or r.move_id.picking_id, uom=r.uom_id.name) for r in records]

    def _items_stock_picking(self, records):
        if self.per == 'order':
            return [self._item(p, order=p) for p in records]
        items = []
        for picking in records:
            for move in picking.move_ids.filtered(lambda m: m.state != 'cancel'):
                lines = move.move_line_ids.filtered('quantity')
                if lines:
                    items += self._items_stock_move_line(lines)
                else:
                    items.append(self._item(move, move.product_uom_qty, line=move, order=picking, uom=move.uom_id.name))
        return items

    @api.model
    def _count(self, qty):
        """Whole labels for a quantity: 2.5 kg is one label, not three."""
        return max(int(qty), 1) if abs(qty - round(qty)) < 1e-6 else 1

    # ---------- values ----------

    @api.model
    def _check_path(self, path):
        """The last field of a path such as `product.categ_id.name`."""
        root, *names = (path or '').strip().split('.')
        if root not in ROOTS or not names or not all(names):
            raise ValidationError(_("'%(path)s' must start with %(roots)s and a dot, for example product.weight", path=path or '', roots=', '.join(ROOTS)))
        model = self.env[{'product': 'product.product', 'lot': 'stock.lot'}.get(root)] if root in ('product', 'lot') else None
        field = None
        for name in names:
            if model is None:
                return None  # depends on what is printed; checked then
            field = model._fields.get(name)
            if not field or name.startswith('_'):
                raise ValidationError(_("'%(path)s': %(model)s has no field called %(name)s", path=path, model=model._description, name=name))
            model = self.env[field.comodel_name] if field.relational else None
            if model is None and name != names[-1]:
                raise ValidationError(_("'%(path)s': nothing can follow %(name)s", path=path, name=name))
        return field

    @api.model
    def _follow(self, item, path):
        """The records that hold the last field of a path, and its name."""
        root, *names = path.strip().split('.')
        records = item.get(root)
        if records is None:
            return None, names[-1] if names else ''
        for name in names:
            if name not in records._fields:
                raise UserError(_("%(model)s has no field called %(name)s (in '%(path)s')", model=records._description, name=name, path=path))
            if name != names[-1]:
                records = records[name]
        return records, names[-1]

    @api.model
    def _text(self, value, field=None, record=None):
        """An Odoo value as it is printed. Dates are yyyy-mm-dd."""
        if isinstance(value, models.BaseModel):
            return ', '.join(value.mapped('display_name'))
        if field is not None and field.type == 'selection':
            return dict(field._description_selection(self.env)).get(value) or ''
        if isinstance(value, bool):
            return ('1' if value else '0') if field is not None and field.type == 'boolean' else ''
        if value is None:
            return ''
        if isinstance(value, datetime):
            return fields.Datetime.context_timestamp(self, value).strftime('%Y-%m-%d %H:%M')
        if isinstance(value, float):
            return f'{value:.6f}'.rstrip('0').rstrip('.')
        if isinstance(value, Markup):
            return html2plaintext(value).strip()
        return str(value)

    def _value(self, item, source, path=''):
        """The text for one source, empty if it does not apply here."""
        def first(*choices):
            for records, name in choices:
                if records and name in records._fields and records[:1][name]:
                    return self._text(records[:1][name], records._fields[name])
            return ''
        product, lot, line, order, record = (item[k] for k in ('product', 'lot', 'line', 'order', 'record'))
        match source:
            case 'code':
                return first((product, 'default_code'))
            case 'name':
                return product.with_context(display_default_code=False).display_name if product else record.display_name
            case 'barcode':
                return first((product, 'barcode'))
            case 'lot':
                return first((lot, 'name'), (line, 'lot_name'))
            case 'expiry':
                return first((lot, 'expiration_date'), (line, 'expiration_date'))[:10]
            case 'qty':
                return self._text(float(item['qty']))
            case 'uom':
                return item['uom'] or ''
            case 'order':
                return first((order, 'name'))
            case 'origin':
                return first((order, 'origin'))
            case 'partner':
                return first((order, 'partner_id'))
            case 'location':
                if record._name == 'stock.location':
                    return record.display_name
                return first((line, 'location_dest_id'), (record, 'location_id'), (order, 'location_dest_id'))
            case 'path':
                records, name = self._follow(item, path)
                if records is None:
                    return ''
                return ', '.join(filter(None, (self._text(r[name], r._fields[name]) for r in records)))
        return ''

    def _values(self, item, answers=None):
        """Values for one line. What the label keeps for itself is left out."""
        values = {}
        for v in self.value_ids:
            if v.source == 'ask':
                values[v.name] = (answers or {}).get(v.name, v.text or '')
            elif v.source == 'text':
                values[v.name] = v.text or ''
            elif v.source != 'label':
                values[v.name] = self._value(item, v.source, v.path)
        return values

    def _target(self, item):
        """Where the printed numbers of a line are written, for the job."""
        product = item['product']
        if self.save_to == 'field':
            records, name = self._follow(item, self.save_path)
            return {'model': records._name, 'id': records.id, 'field': name} if records and len(records) == 1 else None
        if self.save_to == 'lot' and product:
            order = item['order']
            return {
                'product': product.id,
                'company': (order.company_id if order else product.company_id or self.env.company).id,
                'order': [order._name, order.id] if order else None,
            }
        return None

    def _queue(self, records, printer=None, copies=None, number=1, answers=None, items=None):
        """Make a print job. Everything is read with the rights of the user."""
        self.ensure_one()
        printer = printer or self.printer_id
        if not printer:
            raise UserError(_("Choose a printer for '%s'.", self.name))
        items = self._items(records) if items is None else items
        lines = []
        for item in items:
            count = self._count(item['qty']) if (copies or self.copies) == 'qty' else 1
            lines.append({'values': self._values(item, answers), 'copies': count * max(number, 1), 'target': self._target(item)})
        total = sum(line['copies'] for line in lines)
        if not total:
            raise UserError(_('There is nothing to print here.'))
        if total > MAX_LABELS:
            raise UserError(_('%(total)s labels are too many for one job (at most %(most)s).', total=total, most=MAX_LABELS))
        return self.env['labelforge.job'].sudo().create({
            'label_id': self.id,
            'printer_id': printer.id,
            'source': ', '.join(records[:3].mapped('display_name')) + (' …' if len(records) > 3 else ''),
            'res_model': records._name,
            'company_id': self.env.company.id,
            'lines': lines,
            'total': total,
        })

    @api.model
    def _auto_print(self, records, events):
        """Print the labels that print by themselves. Never stops the user."""
        for label in self.sudo().search([('auto', 'in', events)]).sudo(False):
            try:
                with self.env.cr.savepoint():
                    items = label._items(records)
                    wanted = safe_eval(label.sudo().product_domain or '[]')
                    if wanted:
                        items = [i for i in items if i['product'] and i['product'].filtered_domain(wanted)]
                    if items:
                        label._queue(records, items=items)
            except Exception as e:
                self.env['labelforge.job'].sudo().create({
                    'label_id': label.id,
                    'printer_id': label.sudo().printer_id.id,
                    'source': ', '.join(records[:3].mapped('display_name')),
                    'res_model': records._name,
                    'company_id': self.env.company.id,
                    'state': 'failed',
                    'message': _('Not printed: %s', e),
                })


class LabelforgeValue(models.Model):
    """A value on a label and where it comes from."""
    _name = 'labelforge.value'
    _description = 'Label value'
    _order = 'sequence, id'

    label_id = fields.Many2one('labelforge.label', required=True, ondelete='cascade', index=True)
    sequence = fields.Integer()
    name = fields.Char('Value on the label', required=True, readonly=True)
    source = fields.Selection([(k, t) for k, t, _w in SOURCES], 'Filled with', required=True, default='ask')
    path = fields.Char('Field', help='For "Another field": starts with product, lot, line, order or record. For example product.weight, product.categ_id.name or lot.ref')
    text = fields.Char('Text', help='The fixed text, or the usual answer when asked.')

    @api.constrains('source', 'path')
    def _check_field(self):
        for v in self:
            if v.source == 'path':
                self.env['labelforge.label']._check_path(v.path)
