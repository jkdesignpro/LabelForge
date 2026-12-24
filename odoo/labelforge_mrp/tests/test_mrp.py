from odoo.tests import TransactionCase, tagged

KEY = 'station-1'


@tagged('post_install', '-at_install')
class TestLabelforgeMrp(TransactionCase):

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.jobs = cls.env['labelforge.job']
        cls.jobs.search([]).unlink()
        values = [{'name': n, 'kind': 'field'} for n in ('part', 'lot', 'qty', 'order')]
        cls.jobs.register('shop-pc', KEY, [{'name': 'Godex'}], [{'name': 'job-tag', 'values': values, 'outputs': ['serial']}])
        cls.printer = cls.env['labelforge.printer'].search([('station_key', '=', KEY)])
        cls.label = cls.env['labelforge.label'].search([('name', '=', 'job-tag')])
        cls.label.printer_id = cls.printer

    def order(self, tracking, qty):
        product = self.env['product.product'].create({'name': 'Shaft', 'default_code': 'S-1', 'is_storable': True, 'tracking': tracking})
        mo = self.env['mrp.production'].create({'product_id': product.id, 'product_qty': qty})
        mo.action_confirm()
        return mo

    def test_done_order(self):
        self.label.write({'auto': 'production', 'copies': 'qty'})
        mo = self.order(False, 5)
        mo.qty_producing = 5
        mo.button_mark_done()
        self.assertEqual(mo.state, 'done')
        got = self.jobs.take(KEY)
        self.assertEqual(len(got), 1)
        self.assertEqual(got[0]['records'], [{'copies': 5, 'values': {'part': 'S-1', 'lot': '', 'qty': '5', 'order': mo.name}}])

    def test_printed_serials_go_on_the_order(self):
        self.label.write({'save_to': 'lot', 'save_value': 'serial', 'copies': 'qty'})
        mo = self.order('serial', 3)
        self.label._queue(mo)
        got = self.jobs.take(KEY)[0]
        self.assertEqual(got['records'][0]['copies'], 3)
        self.jobs.report(KEY, [{'id': got['id'], 'ok': True, 'numbers': [['SN1', 'SN2', 'SN3']]}])
        self.assertFalse(self.jobs.browse(got['id']).message)
        self.assertEqual(sorted(mo.lot_producing_ids.mapped('name')), ['SN1', 'SN2', 'SN3'])
        mo.qty_producing = 3
        mo.set_qty_producing()
        mo.button_mark_done()
        self.assertEqual(mo.state, 'done')
        # Afterwards there is a label for each serial number.
        items = self.label._items(mo)
        self.assertEqual(sorted(i['lot'].name for i in items), ['SN1', 'SN2', 'SN3'])
