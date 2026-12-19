# Bundled fonts

Winc on NSH bundles four desktop TTF files from their official upstream releases under the SIL Open Font License, Version 1.1. The binaries are unmodified; only two filenames were shortened to match the app's fixed asset names.

## Font files

| Bundled file | Internal family (name ID 1) | Style / PostScript name | Weight and axes | Bytes | SHA-256 |
| --- | --- | --- | --- | ---: | --- |
| `Inter.ttf` | `Inter Variable` | Regular / `InterVariable` | Variable: `opsz` 14–32 (default 14), `wght` 100–900 (default 400); OS/2 weight 400 | 879,708 | `4989b125924991b90d05b2d16e0e388c48f7d5bb8b30539bbf9c755278d0ccaf` |
| `NotoSansSC.ttf` | `Noto Sans SC Thin` (typographic family ID 16: `Noto Sans SC`) | Thin / `NotoSansSC-Thin` | Variable: `wght` 100–900, default 100 (Thin); named Regular at 400; OS/2 weight 100 | 17,772,300 | `a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da` |
| `MapleMono-CN-Regular.ttf` | `Maple Mono CN` | Regular / `MapleMono-CN-Regular` | Static, OS/2 weight 400; version 7.900 | 18,594,640 | `e6338c3dca9a3bed3fb81f43c8bb8feca3b6ad54829f5a3229527d030a321dbd` |
| `MapleMono-NF-CN-Regular.ttf` | `Maple Mono NF CN` | Regular / `MapleMono-NF-CN-Regular` | Static, OS/2 weight 400; version 7.900 (Nerd Fonts 3.4.0) | 20,649,812 | `bb8e8e8c263896f42555107202f1847f7a42c340a3e532df9c4d585c9794411c` |

Selection notes:

- Inter's internal family name is `Inter Variable`, not `Inter`. Use that family name and `wght=400` for Regular.
- Noto Sans SC's variable file defaults to Thin (`wght=100`), and its name ID 1, full name, and PostScript name all say Thin. The typographic family (ID 16) is `Noto Sans SC`, but the default instance is Thin. Callers must select the Regular named instance or set `wght=400` explicitly to render Regular.
- The two Maple files have distinct internal families (`Maple Mono CN` and `Maple Mono NF CN`), so both can be installed or loaded at the same time.

## Sources and versions

- **Inter 4.1** (released 2024-11-16; internal version `4.001;git-9221beed3`). Official release: <https://github.com/rsms/inter/releases/tag/v4.1>. Asset `Inter-4.1.zip`, SHA-256 `9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e`. Extracted `InterVariable.ttf` unchanged and renamed to `Inter.ttf`.
- **Noto Sans SC 2.004-H2** (Google Fonts commit `2894aab31764f10f29c421bdfd2340d3b382d384`, "Noto Sans SC hotfix2 (#5533)"; upstream Noto CJK 2.004). Official file: <https://github.com/google/fonts/blob/2894aab31764f10f29c421bdfd2340d3b382d384/ofl/notosanssc/NotoSansSC%5Bwght%5D.ttf>. Downloaded directly and renamed to `NotoSansSC.ttf`; the source file's SHA-256 is the bundled SHA-256 above.
- **Maple Mono 7.9** (released 2025-12-05; internal version 7.900). Official release: <https://github.com/subframe7536/maple-font/releases/tag/v7.9>. Asset `MapleMono-CN.zip`, SHA-256 `cb1e79b2c23dff772ae351784ef2b84454a61b3920e9b20bd5db4bf207e4472d`; asset `MapleMono-NF-CN.zip`, SHA-256 `af913b6322905348b3f50e4397fedc35b3a880db5effcce7969003051dcd3e94`. Both archive checksums match the release's official `.sha256` assets. Extracted `MapleMono-CN-Regular.ttf` and `MapleMono-NF-CN-Regular.ttf` unchanged.

The upstream license files are kept next to the fonts:

- `Inter-OFL.txt`: SIL OFL 1.1, Copyright 2016 The Inter Project Authors.
- `NotoSansSC-OFL.txt`: SIL OFL 1.1, Copyright 2014-2021 Adobe, with Reserved Font Name `Source`.
- `MapleMono-OFL.txt`: SIL OFL 1.1, Copyright 2022 The Maple Mono Project Authors; covers both Maple Mono CN and Maple Mono NF CN.

## Verification summary

Internal names, weights, and axes were read from the `name`, `OS/2`, `fvar`, and `head` tables with fontTools and cross-checked with `fc-scan`.

### Chinese coverage

| Font | GB2312 Hanzi | GBK Hanzi | U+4E00–9FFF | U+3400–4DBF (Ext A) | U+20000–2A6DF (Ext B) | Total cmap code points |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `NotoSansSC.ttf` | 6,763 / 6,763 | 20,902 / 20,902 | 20,976 / 20,992 | 6,582 / 6,592 | 54 / 42,720 | 30,890 |
| `MapleMono-CN-Regular.ttf` | 6,763 / 6,763 | 20,902 / 20,902 | 20,976 / 20,992 | 0 / 6,592 | 0 / 42,720 | 22,731 |
| `MapleMono-NF-CN-Regular.ttf` | 6,763 / 6,763 | 20,902 / 20,902 | 20,976 / 20,992 | 0 / 6,592 | 0 / 42,720 | 33,091 |

Both Maple files and Noto Sans SC cover all GB2312 and GBK Hanzi. The 16 unmapped points in U+4E00–9FFF are U+9FF0–U+9FFF; the 10 unmapped points in Ext A for Noto Sans SC are U+4DB6–U+4DBF.

### Maple Mono widths

Both Maple files use 1,000 units per em. All 95 printable ASCII code points U+0020–007E map to advance width 600 (0.6 em), and all 20,976 mapped U+4E00–9FFF Han characters have advance width 1,200 (1.2 em). Chinese and Latin advance widths therefore align at exactly 1:2. `MapleMono-CN-Regular.ttf` and `MapleMono-NF-CN-Regular.ttf` share 22,731 mapped code points with zero advance-width differences.

### Nerd Fonts symbols

Checked against the official Nerd Fonts 3.4.0 `glyphnames.json` (10,764 names covering 10,386 unique code points):

- `MapleMono-CN-Regular.ttf` already maps 26 of those code points: 23 BMP PUA and 3 non-PUA (including Powerline symbols).
- `MapleMono-NF-CN-Regular.ttf` maps all 10,386 unique Nerd Fonts 3.4.0 code points, 10,360 more than `MapleMono-CN-Regular.ttf`. They comprise 3,499 BMP PUA code points (U+E000–F8FF), 6,880 Supplementary Private Use Area-A code points (U+F0000–FFFFD), and 7 non-PUA code points.
- All 10,386 mapped Nerd Fonts code points have advance width 600. Every one has a non-empty glyph outline except `cod-blank` at U+EC03, which is intentionally empty.
- Representative symbols were checked for non-empty outlines and a 600-unit advance width: `fa-folder` U+F07B, `fa-terminal` U+F120, `dev-git_branch` U+E725, `cod-terminal` U+EA85, `oct-git_branch` U+F418, `md-home` U+F02DC, `weather-day_sunny` U+E30D, `linux-tux` U+F31A, and `iec-power` U+23FB. None of these are present in the non-NF `MapleMono-CN-Regular.ttf`.
