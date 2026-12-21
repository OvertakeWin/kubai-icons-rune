# Kubai Icons for Rune

Use [Kubai Icons](https://icons.kubai.design/) in native [Rune](https://github.com/anomalyco/rune) apps. Choose a style, set an accent color, and attach an icon to a control. Hover animations reverse from their current position and respect reduced motion.

The library ships vector geometry and motion data, not pre-rendered frames. Rune draws the icons at display scale. You don't need Node.js, a browser, or a runtime asset directory.

https://github.com/user-attachments/assets/4bf8bc4e-b4c1-4993-ad06-5635a309dc69

## Install

Add both dependencies to `Cargo.toml`. The package is `kubai-icons-rune`; import it as `kubai_rune` in Rust. Distribution is through Git, not crates.io.

```toml
[dependencies]
kubai-icons-rune = { git = "https://github.com/OvertakeWin/kubai-icons-rune", rev = "23d8352e0d6e96c92934c34f272d59c1e3410b1f" }
rune = { git = "https://github.com/anomalyco/rune", rev = "044d71e53e0b7ff075d46f36f97fd0e36a8cfa8c" }
```

The example pins a tested revision. For newer icons, replace `rev` on `kubai-icons-rune` with the desired commit from `main`. Match the Rune revision in that commit's `Cargo.toml`. Two Rune revisions can produce incompatible `El`, `Color`, and `Tx` types even when the version numbers match.

## Draw an icon

For a static icon, call `render` with a size in logical points. To drive an animation yourself, `at` takes a size and normalized progress from `0.0` to `1.0`.

```rust
use kubai_rune::{Duotone, Layered, Line};
use rune::Color;

let gear = Line::Settings.render(20.0);
let folder = Layered::Folder.color(Color::srgba_u8(70, 130, 255, 255)).render(36.0);
let send = Duotone::Send.at(24.0, 0.35);
```

## Add hover motion

This complete example animates a gear when the pointer enters its 48-point control. The control owns the hit area and accessible label; the icon is decorative.

```rust,no_run
use kubai_rune::{IconExt, Line, Motion};
use rune::{App, AppSpec, Cx, El, el};

#[derive(Default)]
struct State {
    icons: Motion,
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    state.icons.reduced.set(cx.is_reduced_motion());
    el().w_full().h_full().center().child(
        el().key("settings")
            .size(48.0, 48.0)
            .center()
            .label("Settings")
            .kubai(&state.icons, Line::Settings, 24.0),
    )
}

fn main() {
    App::new(AppSpec {
        poll: Some(|s: &mut State, _, tx| s.icons.poll(tx)),
        ..AppSpec::new("Kubai hover", (320.0, 200.0), State::default, view)
    }).run();
}
```

- Keep one `Motion` per window and give each animated control a stable, unique key **before** calling `.kubai()`. The extension installs the element's hover-change handler. Add your own press action, focus behavior, and tooltip as needed.
- Call `icons.poll(tx)` on every app poll. If you also poll other state, use `changed | icons.poll(tx)` rather than short-circuiting with `||`. A `false` result means the parent need not rebuild; the icon may still have scheduled its own redraw.
- Built-in and custom `.kubai()` icons redraw independently while mounted. For compound controls, `.kubai_with(&icons, |t| ...)` appends a child and `icons.control(key, |t| ...)` builds the whole control. These closures use the parent redraw path.

## Find an icon

The catalog follows the PascalCase exports of [kubai-icons 0.30.0](https://www.npmjs.com/package/kubai-icons/v/0.30.0). Use your editor's completions or search the [generated catalog](https://github.com/OvertakeWin/kubai-icons-rune/blob/main/src/catalog.rs). Each family has its own set of names.

| Family | Rust namespaces | Icons per style |
| --- | --- | ---: |
| Layered | `Layered`, `Soft` | 3,168 |
| Duotone | `Duotone` | 822 |
| Line | `Line`, `LineDuo`, `Fill`, `SolidTint` | 1,458 |

That's 12,990 style-specific entries. Use `is_animated()` to check for motion. The filled versions of `Disc`, `Heatmap`, `Protractor`, `Sticker`, and `WeightScale` have no moving geometry.

## Use your own SVG

For artwork supplied by a person or an agent, call `Icon::custom` once and keep the validated `CustomIcon` in state. Pass it by reference to `.kubai()`. No catalog rebuild is required.

```rust
use kubai_rune::{CustomIcon, Hover, Icon, IconExt, Motion};
use rune::{El, SvgDiagnostic, el};

fn load_mark() -> Result<CustomIcon, SvgDiagnostic> {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
        <path d="M12 2 22 12 12 22 2 12Z" fill="currentColor"/>
    </svg>"#;
    Ok(Icon::custom("diamond", svg)?.hover(Hover::Tilt))
}

fn mark(icons: &Motion, diamond: &CustomIcon) -> El {
    el().key("diamond").label("Diamond").kubai(icons, diamond, 24.0)
}

fn main() -> Result<(), SvgDiagnostic> {
    let diamond = load_mark()?;
    let icons = Motion::default();
    let _control = mark(&icons, &diamond);
    Ok(())
}
```

Rune's restricted SVG validator accepts a subset of SVG, not arbitrary web content. Prefer a square `viewBox`, plain paths, and `currentColor` for tinting. Scripts, event handlers, and external resources are rejected. Handle `SvgDiagnostic` at the input boundary. Choose `Hover::Lift`, `Hover::Tilt`, or `Hover::Pulse`, or omit `hover` for a static mark.

## Rendering and binary size

Each symbol references an independently compressed `.kbi` file. There is no global lookup table, so the linker can discard unused definitions. **Cargo still downloads and compiles the full catalog.** A runtime picker that references every symbol will retain them all.

The library decodes definitions on demand, interpolates numeric tracks in Rust, and switches discrete values at the nearest key. Rune composites eligible transforms, opacity changes, and badge cutouts. Its `rune-svg` renderer handles the vector artwork, including effects that cannot be isolated. The motion tracks approximate upstream animations; they don't execute upstream JavaScript.

## Update the catalog

Blacksmith checks the latest stable `kubai-icons` release at 00:17 and 12:17 UTC. Verified additions and updates to artwork or motion go directly to `main`. Removals, license changes, and unexpected dependency changes require a pull request. Releases with no relevant changes are skipped. Failed generation or verification stops publication. Run **Sync Kubai icons** manually from GitHub Actions to retry.

Only maintainers need Node.js and npm. From the repository root:

```sh
cd tools
npm ci
npm run generate -- --check  # verify checked-in output without writing
npm run generate            # regenerate after changing inputs
cd ..
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --doc
```

Change the pinned upstream dependency, not the generated Rust constants or binary files. The generator executes the pinned upstream modules, so review dependency updates before running it. When upgrading Rune, recheck isolated hover redraws: the adapter uses the pinned revision's retained-region builder interface.

## License

[MIT](https://github.com/OvertakeWin/kubai-icons-rune/blob/main/LICENSE), including the artwork by [Kubai087 and the Kubai Icons contributors](https://github.com/kubai087/kubai-icons).
