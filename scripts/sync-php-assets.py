#!/usr/bin/env python3
"""Copy the shared assets from the PHP cg-component repository.

    python3 scripts/sync-php-assets.py [path/to/CGWebFramework]

The PHP repository is the source of truth for markup and styles:

- resources/css/cg-component.css is cut from the PHP resources/css/app.css exactly as
  ComponentPackageBuilder cuts components.css: the primary palette fallback, the shared
  sections the components depend on, then everything from the component marker to the end.
  The component rules themselves are copied unchanged.
- crates/cg-component/tests/fixtures/php/ receives the PHP visual snapshots
  (tests/Snapshots/ComponentShowcase), which the parity tests compare against.
- resources/js/cg/ receives the JavaScript runtime: every module that components.js and
  runtime.js import, traced the way ComponentPackageBuilder traces them, with linker/actions.js
  cut at the `// make:linker-action` marker (only the built-in actions). Unchanged otherwise.
- resources/js/cg-lang.json receives the translations those modules read through window.__()
  (PHP lang/<locale>/linker.php, and view.php's notify and validation keys). It needs `php`.

The path defaults to $CG_PHP_PATH, then ../CGWebFramework.
"""

import hashlib
import json
import os
import subprocess
import re
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MARKER = "/* --------------------------------------------------------------------------\n * CG composable component framework"
JS_ENTRIES = ["components.js", "runtime.js"]
ACTIONS_MARKER = "// make:linker-action"
NPM_PEERS = {"@amcharts/amcharts5", "@amcharts/amcharts5-fonts", "@amcharts/amcharts5-geodata", "chart.js", "chartjs-adapter-date-fns", "chartjs-plugin-zoom", "date-fns"}
IMPORT = re.compile(r"""(?:\bfrom\s*|\bimport\s*\(\s*|^\s*import\s+)['"]([^'"]+)['"]""", re.M)
SHARED_SECTIONS = ["notify：toast / callout", "彈出視窗：中心彈出"]
BANNER = re.compile(r"^/\* -{20,} \*/\s*$")


def main() -> None:
    php = Path(sys.argv[1] if len(sys.argv) > 1 else os.environ.get("CG_PHP_PATH", ROOT.parent / "CGWebFramework")).resolve()
    app_css = php / "resources/css/app.css"
    snapshots = php / "tests/Snapshots/ComponentShowcase"

    if not app_css.is_file() or not snapshots.is_dir():
        sys.exit(f"Not a cg-component PHP repository: {php}")

    css = app_css.read_text(encoding="utf-8")
    offset = css.find(MARKER)
    if offset < 0:
        sys.exit("Component CSS marker not found in app.css")

    component_css = css[offset:]
    shared = "".join(section(css[:offset], title) + "\n" for title in SHARED_SECTIONS)
    digest = hashlib.sha256(component_css.encode("utf-8")).hexdigest()

    target = ROOT / "resources/css/cg-component.css"
    target.write_text(header(digest) + palette_fallback() + "\n" + shared + component_css, encoding="utf-8")

    fixtures = ROOT / "crates/cg-component/tests/fixtures/php"
    fixtures.mkdir(parents=True, exist_ok=True)
    for file in sorted(snapshots.iterdir()):
        if file.suffix in {".html", ".json"}:
            shutil.copyfile(file, fixtures / file.name)

    js_root = php / "resources/js"
    js_target = ROOT / "resources/js/cg"
    if js_target.exists():
        shutil.rmtree(js_target)
    modules = javascript_closure(js_root)
    for relative in modules:
        source = (js_root / relative).read_text(encoding="utf-8")
        if relative == "linker/actions.js":
            source = builtin_actions(source)
        destination = js_target / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(source, encoding="utf-8")
    print(f"Copied {len(modules)} JavaScript modules to {js_target.relative_to(ROOT)}")

    translations = export_translations(php / "lang")
    lang_target = ROOT / "resources/js/cg-lang.json"
    lang_target.write_text(json.dumps(translations, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(f"Wrote {lang_target.relative_to(ROOT)} ({', '.join(sorted(translations))})")

    manifest = (snapshots / "manifest.json").read_text(encoding="utf-8")
    status = "matches" if digest in manifest else "DOES NOT MATCH (regenerate the PHP snapshots)"
    print(f"Wrote {target.relative_to(ROOT)} (component CSS sha256 {digest[:12]}…, {status} the snapshot manifest)")
    print(f"Copied snapshots to {fixtures.relative_to(ROOT)}")


def section(css: str, title: str) -> str:
    """One banner-delimited section, as ComponentPackageBuilder::cssSection reads it."""
    lines = css.split("\n")
    banners = [index for index, line in enumerate(lines) if BANNER.match(line)]
    title_line = next((index for index, line in enumerate(lines) if title in line and not BANNER.match(line)), None)

    if title_line is None:
        sys.exit(f"app.css section not found: {title}")

    before = [index for index in banners if index < title_line]
    after = [index for index in banners if index > title_line]
    if not before or not after:
        sys.exit(f"app.css section has no surrounding banners: {title}")

    start = before[-1]
    end = after[1] if len(after) > 1 else len(lines)

    return "\n".join(lines[start:end]).rstrip() + "\n"


def javascript_closure(root: Path) -> list[str]:
    """Every module the entries import, relative to resources/js (ComponentPackageBuilder::javascriptClosure)."""
    seen: set[str] = set()
    queue = list(JS_ENTRIES)
    bare: set[str] = set()
    while queue:
        relative = queue.pop()
        if relative in seen:
            continue
        path = root / relative
        if not path.is_file():
            sys.exit(f"JavaScript source missing: {path}")
        seen.add(relative)
        source = path.read_text(encoding="utf-8")
        source = re.sub(r"/\*.*?\*/", "", source, flags=re.S)
        source = re.sub(r"^\s*//.*$", "", source, flags=re.M)
        for specifier in dict.fromkeys(IMPORT.findall(source)):
            specifier = specifier.split("?", 1)[0]
            if not specifier.startswith("."):
                bare.add(specifier)
                continue
            queue.append(os.path.normpath(os.path.join(os.path.dirname(relative), specifier)))
    for specifier in bare:
        parts = specifier.split("/")
        name = "/".join(parts[:2]) if specifier.startswith("@") else parts[0]
        if name not in NPM_PEERS:
            sys.exit(f"JavaScript imports an undeclared npm package: {name}")
    return sorted(seen)


# Translation keys the JavaScript runtime reads: group -> sub-keys (None = the whole group).
TRANSLATIONS = {"linker": None, "view": ["notify", "validation"]}


def export_translations(lang: Path) -> dict:
    """{locale: {group: ...}} from the PHP lang files, as PHP's TranslationExporter would."""
    out: dict = {}
    for locale in sorted(path for path in lang.iterdir() if path.is_dir()):
        groups: dict = {}
        for group, keys in TRANSLATIONS.items():
            file = locale / f"{group}.php"
            if not file.is_file():
                continue
            data = json.loads(subprocess.check_output(
                ["php", "-r", "echo json_encode(require $argv[1], JSON_UNESCAPED_UNICODE);", str(file)]
            ))
            groups[group] = data if keys is None else {key: data[key] for key in keys if key in data}
        if groups:
            out[locale.name] = groups
    return out


def builtin_actions(source: str) -> str:
    """linker/actions.js up to the generator marker (ComponentPackageBuilder::builtinActions)."""
    marker = source.find(ACTIONS_MARKER)
    export = source.find("export default")
    if marker < 0 or export < 0 or export < marker:
        sys.exit("linker/actions.js: make:linker-action marker or export default not found")
    comment = source.rfind("/*", 0, marker)
    cut = marker if comment < 0 else comment
    return source[:cut].rstrip() + "\n\n" + source[export:]


def palette_fallback() -> str:
    lines = ["/* `primary` 色票預設對應 indigo；在專案的 @theme 定義 --color-primary-* 即可覆蓋 */", "@theme default {"]
    lines += [f"    --color-primary-{shade}: var(--color-indigo-{shade});" for shade in (50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950)]
    lines.append("}")
    return "\n".join(lines) + "\n"


def header(digest: str) -> str:
    return (
        "/* Generated by scripts/sync-php-assets.py from the PHP cg-component resources/css/app.css.\n"
        f" * Component section sha256: {digest}\n"
        " * Do not edit here: change the PHP repository and sync again. */\n\n"
    )


if __name__ == "__main__":
    main()
