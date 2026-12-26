from odoo import _, api, fields, models
from odoo.exceptions import UserError


class LabelforgePrint(models.TransientModel):
    _name = 'labelforge.print'
    _description = 'Print label'

    label_id = fields.Many2one('labelforge.label', 'Label', required=True)
    printer_id = fields.Many2one('labelforge.printer', 'Printer', required=True, compute='_compute_from_label', store=True, readonly=False)
    copies = fields.Selection([('one', 'One label each'), ('qty', 'One label per unit')], 'How many', required=True, compute='_compute_from_label', store=True, readonly=False)
    number = fields.Integer('Copies', default=1, required=True)
    answer_ids = fields.One2many('labelforge.print.answer', 'print_id', 'Fill in', compute='_compute_answers', store=True, readonly=False)
    res_model = fields.Char(required=True)
    res_ids = fields.Json(required=True)
    total = fields.Integer('Labels', compute='_compute_total')
    offline = fields.Char(compute='_compute_offline')

    @api.model
    def default_get(self, names):
        vals = super().default_get(names)
        ctx = self.env.context
        ids = ctx.get('active_ids') or ([ctx['active_id']] if ctx.get('active_id') else [])
        if not ids or not ctx.get('active_model'):
            raise UserError(_('Choose what to print labels for first.'))
        vals.update(res_model=ctx['active_model'], res_ids=ids)
        # What this user printed last time from this screen.
        last = self.env['labelforge.job'].search([('create_uid', '=', self.env.uid), ('res_model', '=', ctx['active_model']), ('label_id.active', '=', True)], limit=1)
        label = last.label_id or self.env['labelforge.label'].search([], limit=1)
        if not label:
            raise UserError(_('There are no labels yet. Open LabelForge, go to Settings and turn on "Print jobs from Odoo".'))
        vals['label_id'] = label.id
        return vals

    def _records(self):
        return self.env[self.res_model].browse(self.res_ids).exists()

    @api.depends('label_id')
    def _compute_from_label(self):
        for w in self:
            last = self.env['labelforge.job'].search([('create_uid', '=', self.env.uid), ('label_id', '=', w.label_id.id), ('printer_id.active', '=', True)], limit=1)
            w.printer_id = last.printer_id or w.label_id.printer_id or self.env['labelforge.printer'].search([], limit=1)
            w.copies = w.label_id.copies or 'one'

    @api.depends('label_id')
    def _compute_answers(self):
        for w in self:
            w.answer_ids = [fields.Command.clear()] + [
                fields.Command.create({'name': v.name, 'answer': v.text}) for v in w.label_id.value_ids if v.source == 'ask']

    @api.depends('label_id', 'copies', 'number')
    def _compute_total(self):
        for w in self:
            items = w.label_id._items(w._records()) if w.label_id else []
            w.total = sum(w.label_id._count(i['qty']) if w.copies == 'qty' else 1 for i in items) * max(w.number, 1)

    @api.depends('printer_id')
    def _compute_offline(self):
        for w in self:
            p = w.printer_id
            w.offline = p.station if p and not p.online else False

    def action_print(self):
        self.ensure_one()
        answers = {a.name: a.answer or '' for a in self.answer_ids}
        job = self.label_id._queue(self._records(), self.printer_id, self.copies, self.number, answers)
        return {
            'type': 'ir.actions.client',
            'tag': 'display_notification',
            'params': {
                'type': 'warning' if self.offline else 'success',
                'message': _('%(count)s label(s) for %(printer)s wait until LabelForge runs on %(station)s.', count=job.total, printer=self.printer_id.name, station=self.offline)
                if self.offline else _('%(count)s label(s) sent to %(printer)s.', count=job.total, printer=self.printer_id.name),
                'next': {'type': 'ir.actions.act_window_close'},
            },
        }


class LabelforgePrintAnswer(models.TransientModel):
    _name = 'labelforge.print.answer'
    _description = 'Value to print'

    print_id = fields.Many2one('labelforge.print', required=True, ondelete='cascade')
    name = fields.Char('Value', required=True)
    answer = fields.Char('Text')
