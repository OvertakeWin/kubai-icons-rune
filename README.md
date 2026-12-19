# kubai-icons-rune

Native [Rune](https://github.com/anomalyco/rune) icons from [Kubai](https://github.com/kubai087/kubai-icons). The Rust library is named `kubai_rune`. Match the Rune revision in `Cargo.toml` so the `El` and `Tx` types agree.

```rust
use kubai_rune::{Duotone, Icon, IconExt, Line, Motion};
use rune::{Color, El, el};

fn settings(icons: &Motion) -> El {
    let gear = Line::Settings.color(Color::srgba_u8(97, 188, 255, 255));
    el().key("settings").label("Settings").kubai(icons, gear, 22.)
}

let marker = Icon::Flask.render(16.);
let pose = Duotone::Send.at(32., 0.35);
```

Keep one `Motion::default()` per window. Read `icons.reduced.set(cx.is_reduced_motion())` during view construction. Call `icons.poll(tx)` on every poll and redraw when it returns true. Animated controls need distinct stable keys. The extension installs the hover-change handler. Label the parent control; the icon is decorative. Use `icons.control(key, |t| ...)` for compound controls and `.kubai_with(icons, |t| ...)` for custom children. `t` is continuous progress from 0 to 1.

## Catalog

Each namespace exposes the PascalCase names exported by its upstream family in Kubai 0.28.2. Not every family has every glyph. Use [the Rust catalog](src/catalog.rs) or autocomplete to find a symbol.

| Family | Rust namespaces | Icons per style |
| --- | --- | ---: |
| Layered | `Layered`, `Soft` | 3,166 |
| Duotone | `Duotone` | 814 |
| Line | `Line`, `LineDuo`, `Fill`, `SolidTint` | 1,450 |

`Icon` also exposes 33 curated presets with the original Studio colors and hover choices. `Fill::Disc`, `Fill::Heatmap`, `Fill::Protractor`, `Fill::Sticker` and `Fill::WeightScale` have no moving target in their filled geometry.

Each constant references one independently compressed `.kbi` definition, containing SVG geometry, typed numeric and discrete tracks and ordered draw layers. There is no runtime registry, so using `Line::Settings` does not pull the rest of the catalog into the executable. Cargo still fetches and compiles the complete source. The bounded per-thread cache decodes each symbol on demand. Rune handles rasterization at display scale and composites eligible transforms, opacity and circular badge cutouts. Non-separable effects keep their SVG rendering path.

Built-in and custom `.kubai()` icons redraw in a retained region. Keep polling `Motion` even when the rest of the view is idle: `false` means the parent does not need rebuilding, not that nothing changed. `control`, `kubai_with` and third-party glyphs without an owned painter use the parent redraw path. The retained adapter depends on the pinned Rune version's builder interface; recheck it when upgrading Rune.

## Custom icons

Use `Icon::custom` to load agent-authored or user-provided SVG at runtime. This uses Rune's restricted SVG validator, not the trusted catalog parser. Prefer a square viewBox, plain geometry and `currentColor`. Scripts, event handlers and external references are not allowed. Handle validation errors before presenting the icon and keep the resulting handle in application state.

```rust
use kubai_rune::{Hover, Icon, IconExt, Motion};
use rune::{El, SvgDiagnostic, el};

fn custom(icons: &Motion, svg: &str) -> Result<El, SvgDiagnostic> {
    let mark = Icon::custom("my-mark", svg)?.hover(Hover::Tilt);
    Ok(el().key("my-action").label("My action").kubai(icons, &mark, 24.))
}
```

`Hover::Lift`, `Hover::Tilt` and `Hover::Pulse` are optional. Custom icons can also be drawn directly with `render` or `at`.

## Updating the vectors

Only catalog maintainers need Node.js. Run `npm ci` in `tools/`, then `npm run generate` or `npm run generate -- --check`. The compiler evaluates the pinned upstream package to extract SVG geometry, color formulas and per-attribute motion keys. Rust interpolates numeric tracks and switches discrete attributes at the nearest key. This approximates the upstream effects; it is not a JavaScript interpreter. No browser, Node.js, PNG strips or generation step are needed to build or run a Rust app.

Include the [MIT license](LICENSE) in distributions (`kubai_rune::LICENSE`). The original icon attribution is in [assets/LICENSE](assets/LICENSE).
