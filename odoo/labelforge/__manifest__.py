# LabelForge for Odoo: free software under the GNU AGPL v3 or later.
{
    'name': 'LabelForge',
    'version': '20.0.1.0.0',
    'summary': 'Print LabelForge labels from products, lots, transfers and orders',
    'author': 'LabelForge contributors',
    'website': 'https://github.com/jkdesignpro/LabelForge',
    'license': 'AGPL-3',
    'category': 'Supply Chain/Inventory',
    'depends': ['stock'],
    'data': [
        'security/groups.xml',
        'security/ir.access.csv',
        'views/label_views.xml',
        'views/job_views.xml',
        'views/print_views.xml',
        'views/menus.xml',
    ],
    'installable': True,
}
