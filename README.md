<div align="center">
  <p><a href="README.ru.md">Русский</a> · <strong>English</strong></p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset=".github/logo-light.svg">
    <img alt="dc-lang" src=".github/logo-light.svg" width="420">
  </picture>
  <p>Update Discord messages and modals without rebuilding your Rust bot.</p>
</div>

<div align="center">

[![Version][version]][manifest] [![Rust][rust]][manifest] [![Apache 2.0][license]][license-file]

<a href="#quick-start">Quick start</a> · <a href="#install">Install</a> · <a href="docs/api.md">API (RU)</a> · <a href="#benchmarks">Benchmarks</a> · <a href="#modules">Modules</a>
</div>

---

## Why dc-lang?

A profile card might show a player's roles, a premium badge and a refresh button. Keep the layout in a `.dc` file and pass player data from a Rust command. Several commands can share the same template, and you can edit it while the bot is running.

## Features

- Change templates without restarting the bot. If compilation fails, the last working version stays available.
- Build Discord Components V2 messages and modals with menus, galleries, selects and buttons.
- Pass Serde structs, tuples, vectors or named arguments to the same set of macros.
- Define types, defaults, conditions, loops, colors and mentions in the template.
- Share cached templates across Tokio tasks or run independent engines for different bots.
- Get JSON for your own client or send it through the shared Serenity and Poise adapter.

<a id="quick-start"></a>
## Quick start

Run this example from the repository root. No Discord token is required.

```sh
cargo run --locked --example quickstart
```

The [example](examples/quickstart.rs) passes a Rust struct through Serde to [PlayerProfile](components/profile.dc#L56). The template displays the player's name, level and roles. You can also pass a nested object directly to the macro.

```rust
dcl::init("components").await?;
let data = dcl::render!("profile/PlayerProfile", {
    player: {
        name: "Alice", level: 25, is_premium: true,
        roles: ["Admin", "Moderator"],
    },
}).await?;
```

<a id="install"></a>
## Install

To install from [crates.io](https://crates.io/crates/dc-lang/0.3.0), run `cargo add dc-lang@0.3.0 --rename dcl`. The [Python binding](https://github.com/Discord-Components-Lang/dc-lang-python) uses the same dc-lang-core crate.

If the library and your bot are in sibling directories, add these dependencies to your bot's `Cargo.toml`. Use a Rust toolchain that supports edition 2024 and let chains. Tested with Rust 1.100.1.

```toml
[dependencies]
dcl = { package = "dc-lang", path = "../dc-lang-rust" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

Copy [components/profile.dc](components/profile.dc) into your bot's `components` directory. Relative paths start at the process working directory. To load files next to the executable, use [BaseDir::Executable](docs/api.md#paths).

The `watch` feature is on by default. To send messages through your existing SDK, add `features = ["discord"]` to the `dcl` dependency.

## Usage

The last segment of the path selects a declaration. For example, `profile/Inventory` selects `message Inventory` in `components/profile.dc`.

```rust
let name = "Alice";
let roles = vec!["Admin", "Moderator"];
let card = dcl::message!("profile/Profile", { name, level: 25, roles }).await?;
let reply = dcl::reply!(123456789, "profile/Profile", [name, 25, roles]).await?;
let empty = dcl::render!("profile/Inventory", [vec![]]).await?;
let modal = dcl::open_modal!("profile/Feedback").await?;
```

`[]` passes zero arguments. `[[]]` and `[vec![]]` pass a single empty list. Top-level macros return `serde_json::Value`. Macros under `dcl::discord` send network requests.

[Interaction responses, Poise, Serenity and caching (Russian)](docs/api.md) · [Language examples](tests/fixtures)

<a id="benchmarks"></a>
## Benchmarks

One render builds a complete message or modal payload. Each batch runs 1,000 sequential calls. The mixed batch rotates through the four templates, rendering each 250 times.

| Template | Content | 1 cached | 1,000 cached | 1,000 uncached |
| --- | --- | ---: | ---: | ---: |
| [NotFound](components/profile.dc#L36) | One text block | 3.29 µs | 1.05 ms | 116.96 ms |
| [Feedback](components/profile.dc#L40) | A modal with a label and a text input | 12.81 µs | 2.71 ms | 120.57 ms |
| [PlayerProfile](components/profile.dc#L56) | Player struct, condition, two roles and a button | 27.69 µs | 9.13 ms | 130.36 ms |
| [Expedition](components/expedition.dc) | Three quests, nested reward loops, a select, buttons and a menu | 79.25 µs | 36.03 ms | 173.37 ms |
| Mixed batch | 250 renders per template | — | **14.41 ms** | **144.60 ms** |

Median of 31 samples on a single Tokio thread with file watching disabled. The cached engine runs 100 warm-up calls per template. For the uncached column, a separate engine clears its template cache before each call. The reported total includes reading and compiling the entire file and building the JSON value. Cache clearing, byte encoding and network requests are excluded. The OS file cache stays enabled.

AMD Ryzen 5 5560U · Linux x86-64 · Rust 1.100.1 · Cargo `bench` profile.

```sh
cargo bench --bench render
```

[Benchmark code and inputs](benches/render.rs) · [All templates](components)

## Packages and diagnostics

The root package `dc-lang` retains the `dcl` import, functions and macros. [dc-lang-runtime](crates/runtime) handles files, caching and reloads through Tokio. Manual reloads remain available with `watch` disabled. For in-memory use without Tokio depend directly on [dc-lang-core](crates/core).

[dc-lang-lsp](crates/lsp/README.md) provides the shared server for IntelliJ Platform and VS Code. Run `cargo build --release --locked -p dc-lang-lsp` to build `target/release/dcl-lsp`. See the server guide for the stdio contract and preview examples.

```rust
let error = dc_lang_core::compile_detailed("message X { text(missing) }").unwrap_err();
assert_eq!(error.code, "DC003");
assert_eq!(error.start.character, 17);
```

`compile_detailed` returns the first compilation error. Ranges are half-open and zero-based. Use `byte` for UTF-8 offsets, `line` and `character` for UTF-16 LSP positions and `column` for Unicode scalar counts. The existing `compile` function displays one-based locations. Input and rendering errors remain textual.

## Development

`SPEC_VERSION` comes from the [bundled schema](crates/core/schema.json). The canonical specification lives in the sibling `.github/spec` and shared cases in `dc-lang-examples`. Builds use local snapshots. With an empty dependency cache run `cargo fetch --locked` online once before working offline.

```sh
python3 tools/spec.py
cargo test --workspace --locked --offline --all-features
cargo test --workspace --locked --offline --no-default-features
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo doc --workspace --all-features --no-deps
```

With sibling repositories run `python3 tools/spec.py --check`. After an intentional contract or fixture change run `python3 tools/spec.py --sync`, review the generated tables, file hashes in `spec.lock` and cases in `tests/shared`, then repeat the tests. Publication order is core, runtime, then facade.

## Import Discord JSON locally

Run `cargo run --locked --bin dc-import -- payload.json output.dc` or pipe JSON into `dc-import` (omitted paths and `-` mean standard streams). Use `dcl::import_json(raw)?` or `dcl::import_file(path)?` and render the generated `Imported` template with no arguments. See [sources](tests/import) and [payloads](tests/shared/expected).

Accepts UTF-8 Components V2 messages and modals up to 1 MiB, depth 32 and 512 nodes. Missing message flags default to 32768 and menu action style to 1. Numeric component IDs are optional, positive and unique when present, then regenerated. Routing, entity and emoji IDs are preserved. Other missing optional fields stay absent. The importer checks compilation and rendering, rejecting duplicate keys, extra fields and lossy conversions. Only literals can be recovered.

Editor exports may include empty content and embeds, tts=false and variables="expr". Emoji buttons can omit the label or use an empty one. Each action_set_id must reference a unique empty entry in actions and becomes custom_id on buttons and menu actions or value on select options. Nonempty actions, dangling references and conflicts are rejected. Only the routing IDs transfer. The bot must implement the handlers.

An editor string select with these options and no custom_id uses select_<id> from its numeric ID. Webhook username and avatar_url are retained in a source comment. Pass them separately when sending.


## Reusable message elements

```dc
component Greeting(user_name: String) {
    text("Hello, $user_name!")
}
message Welcome(first: String, second: String) {
    Greeting(user_name=first)
    Greeting(user_name=second)
}
```

Pass `{"first":"Ada","second":"Lin"}` to `Welcome` to produce two text elements. Components can call other components in the same file without recursion. Pass caller data explicitly. Only messages and modals appear as preview and render targets. Calls inside modals are invalid.

## Modules

```dc
import { BRAND, Player, Greeting } from "./lib/shared.dc"
message Modules(player: Player) { text(BRAND) Greeting(player) }
```

See [shared.dc](tests/shared/templates/lib/shared.dc). Use `dcl::compile_file(root, "Modules.dc")` for a directory, `compile_project(entry, &files)` for a map of UTF-8 sources or `compile_with` for a custom reader. Imports are relative to the importing file. Only directly declared constants, structures and components are importable. Cycles, collisions, absolute paths and escapes from the project root fail compilation. Follow `Diagnostic::cause` for each source range.

The engine watches the entire dependency graph. With watching disabled, use `reload("lib/shared")` to refresh dependents or `invalidate` to evict them. Failed reloads keep the last valid snapshot. A pinned CompiledTemplate retains its original version.

## License

[Apache License 2.0](LICENSE)

[version]: https://img.shields.io/badge/dc--lang-0.3.0-5865f2
[rust]: https://img.shields.io/badge/Rust-2024-374151
[manifest]: Cargo.toml
[license]: https://img.shields.io/badge/license-Apache--2.0-286a92
[license-file]: LICENSE
