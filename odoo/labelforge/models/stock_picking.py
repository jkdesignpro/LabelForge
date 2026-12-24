from odoo import models


class StockPicking(models.Model):
    _inherit = 'stock.picking'

    def _action_done(self):
        res = super()._action_done()
        for picking in self.filtered(lambda p: p.state == 'done'):
            self.env['labelforge.label']._auto_print(picking, ['transfer', picking.picking_type_id.code])
        return res
