from odoo import models


class MrpProduction(models.Model):
    _inherit = 'mrp.production'

    def button_mark_done(self):
        waiting = self.filtered(lambda p: p.state != 'done')
        res = super().button_mark_done()
        for mo in waiting.filtered(lambda p: p.state == 'done'):
            self.env['labelforge.label']._auto_print(mo, ['production'])
        return res
