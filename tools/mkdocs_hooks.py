"""MkDocs build hook: publish the repository's screenshots/icons with the site.

The Markdown docs reference repository assets (``../assets/screenshots/...``)
so they render identically on GitHub and on the GitHub Pages site. MkDocs only
copies files inside ``docs_dir``; this hook copies the shared ``assets`` tree
into the built site after pages are written.
"""

from pathlib import Path
import shutil


def on_post_build(config, **kwargs):
    root = Path(__file__).resolve().parent.parent
    site_dir = Path(config["site_dir"])
    if not site_dir.is_absolute():
        site_dir = root / site_dir
    assets = root / "assets"
    if assets.is_dir():
        shutil.copytree(assets, site_dir / "assets", dirs_exist_ok=True)
