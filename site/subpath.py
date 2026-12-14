"""Writes a copy of the page that works under a path of another site, such as /oxid.

    python site/subpath.py <destination folder> [prefix, default /oxid]

site/public is written for the root of a domain; the copy has every link to its own files prefixed.
"""
import re, shutil, sys
from pathlib import Path

src = Path(__file__).parent / "public"
dest = Path(sys.argv[1])
prefix = "/" + (sys.argv[2] if len(sys.argv) > 2 else "oxid").strip("/")

dest.mkdir(parents=True, exist_ok=True)
shutil.copytree(src / "assets", dest / "assets", dirs_exist_ok=True)
shutil.copy2(src / "favicon.ico", dest / "favicon.ico")
html = (src / "index.html").read_text(encoding="utf-8")
# links to the page's own files and to its front page: "/assets/..", ", /assets/.." (srcset), "/favicon.ico", href="/"
html = re.sub(r'(?<=["(])/(assets/|favicon\.ico)', prefix + r"/\1", html)
html = re.sub(r"(?<=, )/assets/", prefix + "/assets/", html)
html = html.replace('href="/"', f'href="{prefix}/"')
left = re.findall(r'(?:["(]|, )/(?!/)(?!' + prefix.strip("/") + r'/)[^"\s)]*', html)
if left:
    sys.exit(f"links that still point at the root: {left}")
(dest / "index.html").write_text(html, encoding="utf-8", newline="\n")
print(f"{dest} is ready to be served at {prefix}/")
