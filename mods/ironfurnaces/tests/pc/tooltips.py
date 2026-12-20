import os, runpy
os.environ['IF_ONLY'] = os.environ.get('IF_SECTIONS', 'tooltips,creative_tab')
runpy.run_path(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'suite.py'), run_name='__main__')
