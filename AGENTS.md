# AGENTS.md

## Repository overview

`mistral-usage-viewer` is a Linux desktop app built on GPUI, intended to show Mistral token and spend usage per API key with a tray icon and desktop notifications. It is an **early skeleton**: the crate opens one window that renders static text, and everything under "Planned features" in `README.md` is unimplemented.

- Single Rust binary crate (edition 2021, Apache-2.0). Not a workspace; no sub-crates, `build.rs`, `tests/`, CI, lint config, or `ARCHITECTURE.md`.
- `Cargo.lock` is not present or committed — the crate has never been built in this checkout.

## Where to work

```text
.
├── Cargo.toml      # The only manifest; its dependency list is effectively the product roadmap
├── README.md       # Product intent, planned features, Linux build deps, Mistral API caveats
└── src/
    └── main.rs     # The whole app: `RootView` (static text) + `main` (opens a 900×640 window)
```

## Architecture and boundaries

- UI is GPUI (`gpui` 0.3) via `gpui_platform` with **both** `wayland` and `x11` features. Per `README.md`, GPUI picks Wayland when `WAYLAND_DISPLAY` is set, else X11 when `DISPLAY` is set. Keep both features, write no backend-specific code, and treat the Wayland layer-shell applet as optional (only where the compositor supports wlr-layer-shell).
- `gpui` is the **only dependency currently imported**. `serde`, `serde_json`, `chrono`, `rust_decimal`, `reqwest`, `notify-rust`, and `ksni` are declared ahead of need for planned features (JSON models, HTTP client, spend amounts, notifications, tray icon). Do not remove them as "unused", and do not assume a subsystem exists because its dependency is listed.
- `default-features = false` choices are deliberate:
  - `reqwest` → `rustls-tls` + `json`: no `native-tls`/OpenSSL, which is absent from the README's apt list.
  - `ksni` → `async-io`: its default feature is `tokio`, so the crate currently pulls in no async runtime. Do not add tokio casually.
  - `chrono` → `clock` + `std` only.

  If you change any of these, update the system-dependency list in `README.md`.

## Context routing

Read only when relevant:

- Changing the window, rendering, or any GPUI call → `src/main.rs` is the only in-repo usage example; the GPUI 0.3 API docs live upstream (nothing is vendored).
- Starting the Mistral data layer (HTTP, auth, endpoints) → `README.md` "Status": the Admin API is Enterprise-oriented and not on every plan; Beta Billing endpoints are the other target. The "project notes" the README refers to are **not in this repository** — ask the user for endpoint details instead of searching.
- Adding system libraries or changing build requirements → `README.md` "Linux build dependencies"; keep it in sync with `Cargo.toml`.
- Handling spend amounts → `rust_decimal` is declared for this; do not use floats.

## Change rules

- Today almost every edit lands in `src/main.rs`. When introducing a subsystem (API client, models, polling, tray, notifications), give it its own module under `src/` and keep `main.rs` to app bootstrap.
- Adding a dependency is a design decision here: add one only when implementing the feature that needs it, keeping `default-features = false` with explicit features unless defaults are required.
- Adding persistence, config, or API-key storage means defining the convention — ask the user before choosing locations or formats.

## Validation

No CI and no test suite exist. Available checks are plain Cargo with default configuration (no `rustfmt.toml`, `clippy.toml`):

- `cargo check` — fastest compile check. Dependency build scripts still run, so the `-dev` packages from `README.md` may be required.
- `cargo build` — full build; needs the system libraries from `README.md` (fontconfig, wayland, xkbcommon, xcb, vulkan).
- `cargo run` — launches the window; needs a graphical session (`WAYLAND_DISPLAY` or `DISPLAY`).
- `cargo fmt` / `cargo clippy` — defaults; not enforced by anything.

GPUI is a large dependency tree: expect the first build to download and compile many crates and take minutes. It also creates `Cargo.lock`; for a binary crate the convention is to commit it.

## Repository-specific gotchas

- The dependency list overstates the code: every crate except `gpui` is unused, and rustc does not warn about unused dependencies, so "it compiles" says nothing about whether a planned feature exists.
- Nothing is persisted yet — no config file, API-key storage, cache, or on-disk state. Any "local caching" in `README.md` is planned, not implemented.
