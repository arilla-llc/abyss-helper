"""Сжать PNG в папке: oxipng/pngquant, если установлены, иначе Pillow (палитра 256 цветов + optimize).

python3 e2e/compress-png.py ../docs/screenshots [--max-kb 300]
"""
import shutil, subprocess, sys
from pathlib import Path

folder = Path(sys.argv[1] if len(sys.argv) > 1 else "../docs/screenshots")
max_kb = int(sys.argv[sys.argv.index("--max-kb") + 1]) if "--max-kb" in sys.argv else 300

for p in sorted(folder.glob("*.png")):
    before = p.stat().st_size
    if shutil.which("pngquant"):
        subprocess.run(["pngquant", "--force", "--skip-if-larger", "--quality", "70-95", "--output", str(p), str(p)], check=False)
    elif before > max_kb * 1024:
        try:
            from PIL import Image
        except ImportError:
            print("нет pngquant и Pillow — пропускаю", p.name)
            continue
        im = Image.open(p).convert("RGB")
        q = im.quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.FLOYDSTEINBERG)
        tmp = p.with_suffix(".tmp.png")
        q.save(tmp, optimize=True)
        if tmp.stat().st_size < before:
            tmp.replace(p)
        else:
            tmp.unlink()
    if shutil.which("oxipng"):
        subprocess.run(["oxipng", "-o", "4", "--strip", "safe", "-q", str(p)], check=False)
    elif before <= max_kb * 1024 and not shutil.which("pngquant"):
        try:
            from PIL import Image
            tmp = p.with_suffix(".tmp.png")
            Image.open(p).save(tmp, optimize=True)
            if tmp.stat().st_size < before:
                tmp.replace(p)
            else:
                tmp.unlink()
        except ImportError:
            pass
    print(f"{p.name}: {before // 1024} → {p.stat().st_size // 1024} КБ")
