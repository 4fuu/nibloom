"""Materialize the pinned editor sources in an isolated, generated checkout."""

import re
import subprocess
import tomllib
from pathlib import Path

root = Path(__file__).resolve().parents[1]
package = tomllib.loads((root / "Cargo.toml").read_text())["package"]
source = package["metadata"]["upstream"]
checkout = root / ".upstream"
rev = source["rev"]


def git(*args):
    subprocess.run(["git", "-C", checkout, *args], check=True)


if not checkout.exists():
    checkout.mkdir()
    git("init", "-q")
    (checkout / ".git/nibloom-generated").touch()
if checkout.is_symlink() or not (checkout / ".git/nibloom-generated").is_file():
    raise SystemExit("Expected a generated Git checkout in .upstream")
if subprocess.run(["git", "-C", checkout, "cat-file", "-e", rev]).returncode:
    git("fetch", "--depth=1", source["git"], rev)
git("config", "core.autocrlf", "false")
git("checkout", "-qf", "--detach", rev)
git("apply", "--index", root / "scripts/nibloom.patch")
git("apply", "--index", root / "scripts/zh-Hant.patch")
git("apply", "--index", root / "scripts/window-privacy.patch")
git("apply", "--index", root / "scripts/pinyin.patch")

for crate in ("winc-app", "winc-layout"):
    manifest = checkout / "crates" / crate / "Cargo.toml"
    metadata = manifest.read_text(encoding="utf-8")
    metadata = metadata.replace('[package]', f'[package]\nversion = "{package["version"]}"')
    for key in ("repository", "homepage"):
        metadata = metadata.replace(f'{key}.workspace = true', f'{key} = "{package["repository"]}"')
    manifest.write_text(metadata, encoding="utf-8")

app = checkout / "crates/winc-app"
for target, icon in [("icon.svg", "icon.svg"), ("winc.ico", "icon.ico")]:
    (app / "assets" / target).write_bytes((root / "assets" / icon).read_bytes())

descriptions = {
    "en-US": "Check for new versions when Nibloom starts",
    "zh-CN": "启动 Nibloom 时检查新版本",
    "zh-Hant": "啟動 Nibloom 時檢查新版本",
}
# The catalog and the plugin compatibility version still belong to upstream.
upstream_labels = (
    "settings-plugin-community-prompt =", "settings-plugin-community-consent-title =",
    "settings-plugin-registry-missing =", "settings-plugin-requires-winc =",
    "settings-plugin-update-incompatible =",
)
for path in (checkout / "crates/winc-i18n/locales").glob("*/*.ftl"):
    lines = path.read_text(encoding="utf-8").splitlines(keepends=True)
    text = "".join(line if line.startswith(upstream_labels) else line.replace("Winc", "Nibloom")
                   for line in lines)
    # Keep project paths, plugin keys, Fluent variables and winc:// links intact.
    text = re.sub(r"(?<![\w.$-])winc(?=\s|$|…)", "nibloom", text, flags=re.M)
    if path.name == "settings.ftl":
        text = re.sub(r"^(settings-legal = © 2026 )Chenyme (?:and|和) DEEIX AI",
                      r"\g<1>4fu", text, flags=re.M)
        text = re.sub(r"^settings-check-updates-desc = .*",
                      "settings-check-updates-desc = " + descriptions[path.parent.name],
                      text, flags=re.M)
    path.write_text(text, encoding="utf-8")
