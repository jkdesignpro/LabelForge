import logging
from datetime import timedelta

from odoo import _, api, fields, models
from odoo.exceptions import AccessError, UserError

_logger = logging.getLogger(__name__)


class LabelforgeJob(models.Model):
    """Labels waiting for, or printed by, a computer that runs LabelForge.

    LabelForge asks for work over the JSON-2 API with `register`, `take` and
    `report`, so Odoo never has to reach a computer in the shop.
    """
    _name = 'labelforge.job'
    _description = 'Label print job'
    _order = 'id desc'

    label_id = fields.Many2one('labelforge.label', 'Label', required=True, readonly=True, ondelete='cascade')
    printer_id = fields.Many2one('labelforge.printer', 'Printer', readonly=True, ondelete='cascade', index=True)
    source = fields.Char('Printed for', readonly=True)
    res_model = fields.Char(readonly=True)
    company_id = fields.Many2one('res.company', readonly=True)
    state = fields.Selection([
        ('queued', 'Waiting'), ('printing', 'Printing'), ('done', 'Printed'), ('failed', 'Failed'), ('cancel', 'Cancelled'),
    ], default='queued', required=True, readonly=True, index=True)
    lines = fields.Json(readonly=True)
    total = fields.Integer('Labels', readonly=True)
    message = fields.Char(readonly=True)
    first = fields.Char('First number', readonly=True)
    last = fields.Char('Last number', readonly=True)
    date_taken = fields.Datetime('Sent to LabelForge', readonly=True)
    date_done = fields.Datetime('Finished', readonly=True)

    @api.depends('label_id', 'source')
    def _compute_display_name(self):
        for job in self:
            job.display_name = f'{job.label_id.name}: {job.source or ""}'

    def action_again(self):
        """Print the same labels once more, as a new job."""
        self.check_access('read')
        for job in self:
            if not job.lines:
                raise UserError(_('This job has no labels. Print again from the document.'))
            job.sudo().copy({'state': 'queued'})

    def action_cancel(self):
        self.check_access('read')
        jobs = self.sudo().try_lock_for_update()
        jobs.invalidate_recordset(['state'])
        jobs.filtered(lambda j: j.state == 'queued').state = 'cancel'

    # ---------- called by LabelForge ----------

    @api.model
    def _station(self, key):
        if not self.env.user.has_group('labelforge.group_station'):
            raise AccessError(_("The user of this API key needs the right 'LabelForge: print station'."))
        if not key:
            raise UserError(_('The computer did not say who it is.'))
        return self.sudo()

    @api.model
    def register(self, station, key, printers, labels):
        """A computer tells which printers and labels it has."""
        env = self._station(key).env
        env['labelforge.printer']._sync(station, key, printers)
        env['labelforge.label']._sync(labels)
        return True

    @api.model
    def take(self, key, known=(), limit=5):
        """Hand out waiting jobs for the printers of this computer.

        `known` are the jobs that LabelForge has started or finished but not
        reported yet. A job that is marked as printing here and unknown there
        got lost on the way, so it is handed out again.
        """
        jobs = self._station(key)
        jobs.env['labelforge.printer']._seen(key)
        mine = [('printer_id.station_key', '=', key), ('printer_id.active', '=', True), ('id', 'not in', list(known))]
        found = jobs.search([('state', 'in', ('queued', 'printing')), *mine], order='id', limit=limit)
        found = found.try_lock_for_update()
        found.invalidate_recordset(['state'])
        found = found.filtered(lambda j: j.state in ('queued', 'printing'))
        found.write({'state': 'printing', 'date_taken': fields.Datetime.now()})
        return [{
            'id': j.id,
            'label': j.label_id.name,
            'printer': j.printer_id.name,
            'track': j.label_id.save_value if j.label_id.save_to != 'no' else '',
            'records': [{'values': line['values'], 'copies': line['copies']} for line in j.lines or []],
        } for j in found]

    @api.model
    def report(self, key, results):
        """Results of jobs: `{id, ok, message, numbers}`. `numbers` are the
        printed values of the tracked number, one list per line. Telling the
        same result twice does no harm."""
        jobs = self._station(key)
        for r in results:
            job = jobs.search([('id', '=', int(r['id'])), ('printer_id.station_key', '=', key), ('state', '=', 'printing')])
            if not job:
                continue
            job.lock_for_update()
            vals = {'state': 'done' if r.get('ok') else 'failed', 'message': r.get('message') or False, 'date_done': fields.Datetime.now()}
            numbers = [[str(n) for n in line] for line in r.get('numbers') or []]
            flat = [n for line in numbers for n in line]
            if flat:
                vals.update(first=flat[0], last=flat[-1])
            job.write(vals)
            if r.get('ok') and flat:
                job._save(numbers)
        return True

    def _save(self, numbers):
        """Write printed numbers to Odoo, with the rights of whoever printed.
        The labels exist by now, so a problem here is only noted."""
        self.ensure_one()
        try:
            with self.env.cr.savepoint():
                env = self.with_user(self.create_uid).with_company(self.company_id).env
                for line, printed in zip(self.lines, numbers):
                    target = line.get('target')
                    if not target or not printed:
                        continue
                    if 'field' in target:
                        env[target['model']].browse(target['id']).exists().write({target['field']: printed[-1]})
                    else:
                        self._save_lots(env, target, printed)
        except Exception as e:
            _logger.info('LabelForge job %s: numbers not written: %s', self.id, e)
            self.message = _('Printed, but the numbers were not written to Odoo: %s', e)

    @api.model
    def _save_lots(self, env, target, names):
        """Make the lots or serial numbers that do not exist yet."""
        product = env['product.product'].browse(target['product'])
        if not product.tracking:
            raise UserError(_("'%s' is not tracked by lots or serial numbers.", product.display_name))
        Lot = env['stock.lot']
        names = list(dict.fromkeys(names))
        lots = Lot.search([('product_id', '=', product.id), ('name', 'in', names), ('company_id', 'in', [False, target['company']])])
        have = set(lots.mapped('name'))
        return lots | Lot.create([{'name': n, 'product_id': product.id, 'company_id': target['company']} for n in names if n not in have])

    @api.autovacuum
    def _gc_jobs(self):
        old = fields.Datetime.now() - timedelta(days=90)
        self.sudo().search([('state', 'in', ('done', 'cancel', 'failed')), ('create_date', '<', old)], limit=5000).unlink()
