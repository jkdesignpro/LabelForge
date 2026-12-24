from datetime import timedelta

from odoo import api, fields, models

ONLINE = timedelta(minutes=2)


class LabelforgePrinter(models.Model):
    """A printer on a computer that runs LabelForge. Filled in by LabelForge."""
    _name = 'labelforge.printer'
    _description = 'Label printer'
    _order = 'name, station'

    name = fields.Char(required=True, readonly=True)
    station = fields.Char('Computer', readonly=True)
    station_key = fields.Char(required=True, readonly=True, groups='stock.group_stock_manager')
    model = fields.Char('Printer type', readonly=True)
    last_seen = fields.Datetime(readonly=True)
    online = fields.Boolean(compute='_compute_online')
    active = fields.Boolean(default=True)

    _name_uniq = models.Constraint('unique(station_key, name)', 'This computer already has a printer with that name.')

    @api.depends('last_seen')
    def _compute_online(self):
        limit = fields.Datetime.now() - ONLINE
        for p in self:
            p.online = bool(p.last_seen and p.last_seen > limit)

    @api.depends('name', 'station')
    def _compute_display_name(self):
        for p in self:
            p.display_name = f'{p.name} ({p.station})' if p.station else p.name

    @api.model
    def _sync(self, station, key, printers):
        """Bring the printers of one computer up to date."""
        mine = self.with_context(active_test=False).search([('station_key', '=', key)])
        now = fields.Datetime.now()
        names = set()
        for p in printers:
            name = str(p.get('name') or '').strip()
            if not name or name in names:
                continue
            names.add(name)
            vals = {'station': station, 'model': p.get('model') or '', 'last_seen': now, 'active': True}
            old = mine.filtered(lambda r: r.name == name)
            if old:
                old.write(vals)
            else:
                self.create({'name': name, 'station_key': key, **vals})
        mine.filtered(lambda r: r.name not in names).active = False

    @api.model
    def _seen(self, key):
        """Note that a computer is there, at most twice a minute."""
        now = fields.Datetime.now()
        self.search([('station_key', '=', key), ('last_seen', '<', now - timedelta(seconds=30))]).last_seen = now
