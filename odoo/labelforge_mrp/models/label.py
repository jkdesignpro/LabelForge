from odoo import api, fields, models


class LabelforgeLabel(models.Model):
    _inherit = 'labelforge.label'

    @api.model
    def _selection_auto(self):
        return super()._selection_auto() + [('production', 'When a manufacturing order is done')]

    def _items_mrp_production(self, records):
        """One line per produced lot or serial number, or one for the order."""
        items = []
        for mo in records:
            roots = {'product': mo.product_id, 'order': mo, 'uom': mo.uom_id.name}
            total = mo.qty_produced or mo.qty_producing or mo.product_qty
            made = mo.move_finished_ids.move_line_ids.filtered(lambda l: l.product_id == mo.product_id and l.lot_id and l.quantity)
            if self.per == 'order':
                items.append(self._item(mo, total, lot=mo.lot_producing_ids[:1], **roots))
            elif made and mo.state == 'done':
                items += [self._item(mo, l.quantity, lot=l.lot_id, line=l, **roots) for l in made]
            elif mo.lot_producing_ids:
                one = 1 if mo.product_tracking == 'serial' else total
                items += [self._item(mo, one, lot=lot, **roots) for lot in mo.lot_producing_ids]
            else:
                items.append(self._item(mo, total, **roots))
        return items


class LabelforgeJob(models.Model):
    _inherit = 'labelforge.job'

    @api.model
    def _save_lots(self, env, target, names):
        """Serial numbers printed for an open order are the ones it makes."""
        lots = super()._save_lots(env, target, names)
        model, order = target.get('order') or (None, None)
        if model == 'mrp.production':
            mo = env[model].browse(order).exists()
            if mo and mo.state not in ('done', 'cancel') and mo.product_id.id == target['product']:
                mo.lot_producing_ids = [fields.Command.link(lot.id) for lot in lots]
        return lots
