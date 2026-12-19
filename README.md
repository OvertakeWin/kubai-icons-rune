# kubai-icons-rune

[Kubai Icons](https://github.com/kubai087/kubai-icons) for [Rune](https://github.com/anomalyco/rune). The Rust crate is `kubai_rune`. Match the Rune revision in `Cargo.toml` so both crates use the same `El` and `Tx` types.

```rust
use kubai_rune::{Icon, IconExt, Motion};
use rune::{El, el};

fn settings(icons: &Motion) -> El {
    el().key("settings").label("Settings").kubai(icons, Icon::Settings, 22.)
}

fn marker() -> El {
    Icon::Flask.render(16.)
}
```

Keep a `Motion::default()` in each window's state. Set `icons.reduced.set(cx.is_reduced_motion())` when rendering. Call `icons.poll(tx)` on every poll and redraw when it returns true. Give animated controls stable, distinct keys; the extension installs the control's hover-change handler. Keep labels, actions and tooltips on the parent. For compound controls, `icons.control(key, |frame| ...)` wraps the whole control; `.kubai_with(icons, |frame| ...)` appends a custom child. Use `Icon::Star.frame(size, frame)` to share a pose across several elements.

The [catalog](src/catalog.rs) contains static markers and reversible 81-pose animations. Each icon has its own lazy pixel cache. There is no runtime registry or build script: unused icons can be stripped at link time. The PNGs and their [MIT notice](assets/LICENSE) are checked in. Include the notice in distributions (`kubai_rune::LICENSE`).

## Adding icons

Only maintainers regenerating artwork need Node.js, Chromium and `rsvg-convert`. From `tools/`:

```sh
npm ci
npx playwright-core install chromium
npm run generate -- --check
```

Add a key matching an upstream line icon to `icons.json`, e.g. `"camera": {}` for `Icon::Camera`. Use `"static": true` for single poses, `"duotone": true` for duotone art, or set `color` and `variant`. Run `npm run generate` and review the PNGs and Rust catalog together. The renderer choices and motion overrides preserve the existing artwork. `--check` compares decoded pixels, not PNG compression. The original renderers were Chromium 156.0.8078.4, librsvg 2.63.5 and resvg-js 2.6.2; `CHROMIUM` can point to a matching local executable.
