from odoo.exceptions import AccessError, UserError, ValidationError
from odoo.tests import Form, TransactionCase, new_test_user, tagged

KEY = 'station-1'
PART_TAG = {
    'name': 'part-tag',
    'values': [
        {'name': 'part_no', 'kind': 'prompt', 'default': ''},
        {'name': 'Description', 'kind': 'field'},
        {'name': 'lot', 'kind': 'prompt'},
        {'name': 'qty', 'kind': 'field'},
        {'name': 'operator', 'kind': 'prompt', 'default': 'JK'},
        {'name': 'finish', 'kind': 'field'},
    ],
    'outputs': ['serial'],
}


@tagged('post_install', '-at_install')
class TestLabelforge(TransactionCase):

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.jobs = cls.env['labelforge.job']
        cls.jobs.search([]).unlink()
        cls.jobs.register('shop-pc', KEY, [{'name': 'Godex', 'model': 'RT863i'}], [PART_TAG])
        cls.printer = cls.env['labelforge.printer'].search([('station_key', '=', KEY)])
        cls.label = cls.env['labelforge.label'].search([('name', '=', 'part-tag')])
        cls.pin = cls.env['product.product'].create({'name': 'Pin 4 mm', 'default_code': '10098', 'is_storable': True, 'tracking': 'lot', 'weight': 0.25})
        cls.nut = cls.env['product.product'].create({'name': 'Nut', 'default_code': '200', 'is_storable': True})
        cls.user = new_test_user(cls.env, 'floor', groups='stock.group_stock_user')
        cls.wh = cls.env['stock.warehouse'].search([('company_id', '=', cls.env.company.id)], limit=1)

    def receipt(self, *lines):
        """A receipt with (product, quantity, lot name) lines."""
        t = self.wh.in_type_id
        move = lambda p, q: (0, 0, {'product_id': p.id, 'product_uom_qty': q, 'location_id': t.default_location_src_id.id, 'location_dest_id': t.default_location_dest_id.id})
        picking = self.env['stock.picking'].with_user(self.user).create({
            'picking_type_id': t.id, 'location_id': t.default_location_src_id.id, 'location_dest_id': t.default_location_dest_id.id,
            'origin': 'PO7', 'move_ids': [move(p, q) for p, q, _lot in lines],
        })
        picking.action_confirm()
        for m, (_p, q, lot) in zip(picking.move_ids, lines):
            if lot:
                m.move_line_ids = [(5,), (0, 0, {'product_id': m.product_id.id, 'quantity': q, 'lot_name': lot, 'location_id': m.location_id.id, 'location_dest_id': m.location_dest_id.id})]
            else:
                m.quantity = q
            m.picked = True
        return picking

    def wizard(self, records, user=None):
        ctx = {'active_model': records._name, 'active_ids': records.ids, 'active_id': records[:1].id}
        return Form(self.env['labelforge.print'].with_user(user or self.user).with_context(**ctx))

    def value(self, name):
        return self.label.value_ids.filtered(lambda v: v.name == name)

    def test_register(self):
        self.assertEqual({v.name: v.source for v in self.label.value_ids}, {
            'part_no': 'code', 'Description': 'name', 'lot': 'lot', 'qty': 'qty', 'operator': 'ask', 'finish': 'label'})
        self.assertEqual(self.value('operator').text, 'JK')
        # Choices made in Odoo stay; new and removed values are followed.
        self.value('finish').write({'source': 'text', 'text': 'Black oxide'})
        again = dict(PART_TAG, values=[v for v in PART_TAG['values'] if v['name'] != 'qty'] + [{'name': 'gauge', 'kind': 'prompt'}])
        self.jobs.register('shop-pc', KEY, [{'name': 'Rebo'}], [again])
        self.assertEqual(self.value('finish').text, 'Black oxide')
        self.assertFalse(self.value('qty'))
        self.assertEqual(self.value('gauge').source, 'ask')
        self.assertFalse(self.printer.active)
        self.jobs.register('shop-pc', KEY, [{'name': 'Godex'}], [again])
        self.assertTrue(self.printer.active and self.printer.online)

    def test_print_products(self):
        self.value('finish').write({'source': 'path', 'path': 'product.weight'})
        w = self.wizard(self.pin | self.nut)
        self.assertEqual((w.label_id, w.printer_id, w.total), (self.label, self.printer, 2))
        w.number = 3
        self.assertEqual(w.total, 6)
        with w.answer_ids.edit(0) as a:
            self.assertEqual((a.name, a.answer), ('operator', 'JK'))
            a.answer = 'Sam'
        w.save().action_print()
        got = self.jobs.take(KEY)
        self.assertEqual(len(got), 1)
        self.assertEqual((got[0]['label'], got[0]['printer'], got[0]['track']), ('part-tag', 'Godex', ''))
        self.assertEqual(got[0]['records'], [
            {'copies': 3, 'values': {'part_no': '10098', 'Description': 'Pin 4 mm', 'lot': '', 'qty': '1', 'operator': 'Sam', 'finish': '0.25'}},
            {'copies': 3, 'values': {'part_no': '200', 'Description': 'Nut', 'lot': '', 'qty': '1', 'operator': 'Sam', 'finish': '0'}},
        ])
        # Being worked on: not handed out twice. Lost on the way: once more.
        self.assertFalse(self.jobs.take(KEY, [got[0]['id']]))
        self.assertFalse(self.jobs.take('another-computer'))
        self.assertEqual(self.jobs.take(KEY)[0]['id'], got[0]['id'])
        result = [{'id': got[0]['id'], 'ok': False, 'message': 'Out of paper'}]
        self.jobs.report(KEY, result)
        job = self.jobs.browse(got[0]['id'])
        self.assertEqual((job.state, job.message, job.create_uid), ('failed', 'Out of paper', self.user))
        self.jobs.report(KEY, [{'id': job.id, 'ok': True}])
        self.assertEqual(job.state, 'failed', 'a reported job does not change')
        self.assertFalse(self.jobs.take(KEY), 'a failed job is not printed again by itself')
        job.with_user(self.user).action_again()
        self.assertEqual(self.jobs.take(KEY)[0]['records'], got[0]['records'])

    def test_template_and_lot(self):
        w = self.wizard(self.pin.product_tmpl_id)
        self.assertEqual(w.total, 1)
        lot = self.env['stock.lot'].create({'name': 'L1', 'product_id': self.pin.id})
        self.value('finish').write({'source': 'path', 'path': 'lot.product_id.categ_id.name'})
        self.label.per = 'line'
        self.wizard(lot).save().action_print()
        values = self.jobs.take(KEY)[0]['records'][0]['values']
        self.assertEqual((values['part_no'], values['lot'], values['finish']), ('10098', 'L1', self.pin.categ_id.name or ''))

    def test_receipt_prints_by_itself(self):
        self.label.write({'auto': 'incoming', 'printer_id': self.printer.id, 'copies': 'qty', 'product_domain': "[('default_code', '=', '10098')]"})
        self.value('finish').write({'source': 'origin'})
        picking = self.receipt((self.pin, 4, 'B77'), (self.nut, 9, None))
        self.assertFalse(self.jobs.search([]))
        picking.button_validate()
        self.assertEqual(picking.state, 'done')
        got = self.jobs.take(KEY)
        self.assertEqual(got[0]['records'], [{'copies': 4, 'values': {
            'part_no': '10098', 'Description': 'Pin 4 mm', 'lot': 'B77', 'qty': '4', 'operator': 'JK', 'finish': 'PO7'}}])
        self.assertEqual(len(got), 1)

    def test_a_label_problem_never_stops_a_receipt(self):
        self.label.write({'auto': 'transfer', 'printer_id': self.printer.id})
        self.value('finish').write({'source': 'path', 'path': 'line.no_such_field'})  # only known when printing
        picking = self.receipt((self.nut, 1, None))
        picking.button_validate()
        self.assertEqual(picking.state, 'done')
        job = self.jobs.search([])
        self.assertEqual((job.state, 'no_such_field' in job.message), ('failed', True))
        with self.assertRaises(UserError):
            job.action_again()

    def test_order_labels(self):
        self.label.per = 'order'
        picking = self.receipt((self.pin, 4, 'B1'), (self.nut, 9, None))
        self.value('finish').write({'source': 'order'})
        self.wizard(picking).save().action_print()
        records = self.jobs.take(KEY)[0]['records']
        self.assertEqual((len(records), records[0]['values']['finish']), (1, picking.name))

    def test_numbers_are_written_back(self):
        lots = self.env['stock.lot'].create([{'name': n, 'product_id': self.pin.id} for n in ('A', 'B')])
        self.label.write({'save_to': 'field', 'save_value': 'serial', 'save_path': 'lot.ref'})
        self.wizard(lots).save().action_print()
        got = self.jobs.take(KEY)[0]
        self.assertEqual(got['track'], 'serial')
        self.jobs.report(KEY, [{'id': got['id'], 'ok': True, 'numbers': [['S1', 'S2'], ['S3']]}])
        self.assertEqual(lots.mapped('ref'), ['S2', 'S3'])
        job = self.jobs.browse(got['id'])
        self.assertEqual((job.state, job.first, job.last, job.message), ('done', 'S1', 'S3', False))

        # New serial numbers for the product; one is there already.
        self.label.write({'save_to': 'lot', 'save_path': False})
        self.env['stock.lot'].create({'name': 'S10', 'product_id': self.pin.id})
        self.wizard(self.pin).save().action_print()
        got = self.jobs.take(KEY)[0]
        self.jobs.report(KEY, [{'id': got['id'], 'ok': True, 'numbers': [['S10', 'S11']]}])
        self.assertEqual(self.env['stock.lot'].search_count([('product_id', '=', self.pin.id), ('name', 'in', ['S10', 'S11'])]), 2)
        self.assertFalse(self.jobs.browse(got['id']).message)

        # It cannot be written: the labels are still printed, and it says why.
        self.wizard(self.nut).save().action_print()
        got = self.jobs.take(KEY)[0]
        self.jobs.report(KEY, [{'id': got['id'], 'ok': True, 'numbers': [['X']]}])
        job = self.jobs.browse(got['id'])
        self.assertEqual((job.state, 'not tracked' in job.message), ('done', True))

    def test_rights(self):
        with self.assertRaises(AccessError):
            self.jobs.with_user(self.user).take(KEY)
        with self.assertRaises(AccessError):
            self.jobs.with_user(self.user).create({'label_id': self.label.id})
        with self.assertRaises(AccessError):
            self.label.with_user(self.user).write({'auto': 'transfer', 'printer_id': self.printer.id})
        # A field that the user may not see does not get printed either.
        self.value('finish').write({'source': 'path', 'path': 'product.create_uid.partner_id.signup_type'})
        with self.assertRaises(AccessError):
            self.wizard(self.pin).save().action_print()
        other = new_test_user(self.env, 'office', groups='base.group_user')
        self.value('finish').write({'source': 'label', 'path': False})
        self.wizard(self.pin).save().action_print()
        self.assertFalse(self.jobs.with_user(other).search([]))
        self.assertEqual(len(self.jobs.with_user(self.user).search([])), 1)

    def test_checks(self):
        for path in ('weight', 'product', 'product.nothing', 'product.weight.name', 'product.__class__', 'env.user'):
            with self.assertRaises(ValidationError, msg=path):
                self.value('finish').write({'source': 'path', 'path': path})
        for vals in ({'auto': 'transfer', 'printer_id': False}, {'product_domain': '[('}, {'save_to': 'lot'},
                     {'save_to': 'lot', 'save_value': 'nothing'}, {'save_to': 'field', 'save_value': 'serial', 'save_path': 'product.weight'}):
            with self.assertRaises(ValidationError, msg=vals):
                self.label.write(vals)
        with self.assertRaises(UserError):
            self.label._queue(self.pin, self.printer, number=200_000)
