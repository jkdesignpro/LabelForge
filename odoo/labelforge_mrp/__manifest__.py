# LabelForge for Odoo: free software under the GNU AGPL v3 or later.
{
    'name': 'LabelForge: manufacturing',
    'version': '20.0.1.0.0',
    'summary': 'Print LabelForge labels from manufacturing orders',
    'author': 'LabelForge contributors',
    'website': 'https://github.com/jkdesignpro/LabelForge',
    'license': 'AGPL-3',
    'category': 'Supply Chain/Manufacturing',
    'depends': ['labelforge', 'mrp'],
    'data': ['views/mrp_production_views.xml'],
    'auto_install': True,
    'installable': True,
}
