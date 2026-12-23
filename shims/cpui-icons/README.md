# cpui-icons shim

This crate implements the cpui-icons 0.4.1 public API backed by Kubai Icons line
geometry, so Winc runs on NSH unmodified. The crate name and version stay
`cpui-icons` / `0.4.1` for the `[patch.crates-io]` entry in `.cargo/config.toml`;
the icon metadata, upstream extents and placement behavior remain sourced from
cpui-icons 0.4.0, whose public API and 313 icons are unchanged in 0.4.1.

## Files

- `api.json`: the 313 `IconName` variants with their categories, keywords and
  descriptions from cpui-icons 0.4.0 (Apache-2.0). Checked in so generation
  does not need the crates.io source.
- `mapping.json`: the semantic mapping from each cpui-icons variant to a Kubai
  line icon name, or to `{"kubai": "<name>", "layers": ["<key>", ...]}` when
  only some outline layers of an icon are wanted (the bare `>_` prompt and the
  bare `i` letter). Kept in the branch for review.
- `upstream-extents.json`: the ink bounding boxes of the real cpui-icons 0.4.0
  icons, sampled from its `shapes()` and used to normalize the Kubai geometry
  to cpui's icon extents.
- `generate.mjs`: converts the mapped Kubai icon paths (`icons-line/*.json`,
  stroke-width-2 outline paths) into `Shape::Line`, `Shape::Circle` and
  `Shape::Arc` data and writes `src/data.rs`.
- `src/data.rs`: generated geometry and metadata (checked in, do not edit by
  hand).
- `examples/contact_sheet.rs`: validates `IconName::ALL` and renders a contact
  sheet for visual comparison with Kubai's own SVGs.

## Regenerate

Run from the repository root:

```sh
git clone https://github.com/kubai087/kubai-icons /tmp/kubai-icons
git -C /tmp/kubai-icons checkout bf69105c8856fa7157192b088a6c6410e08fb282
node shims/cpui-icons/generate.mjs /tmp/kubai-icons
```

The converter parses SVG paths (absolute and relative `M L H V C S Q T A Z`),
turns circular SVG arcs into `Shape::Arc` or `Shape::Circle` (merging arcs that
share a circle), fits cubic curves to circular arcs when they are close enough
and otherwise flattens them with Ramer-Douglas-Peucker. It merges collinear
line segments and globally deduplicates overlapping strokes. Each icon's ink
bounding box is then scaled by the ratio of the larger dimensions and moved so
its center matches the upstream cpui-icons bound in `upstream-extents.json`;
an icon that cannot be normalized within the grid and shape limits is left
unnormalized. Every icon is verified to be non-empty, at most `MAX_SHAPES` (40)
shapes, finite and inside the 0..=24 grid.

## Licensing

The API metadata and placement behavior follow cpui-icons 0.4.0, Apache-2.0;
see `NOTICE` and `LICENSE-CPUI-ICONS` here. The geometry is generated from Kubai Icons' MIT-licensed icon
data (`licenses/LICENSE-KUBAI-ICONS` at the repository root); no code or text
from the Kubai skill or website is copied.
