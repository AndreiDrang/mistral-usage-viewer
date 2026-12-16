# mistral-usage-viewer

Linux desktop application built with [GPUI](https://gpui.rs/) that shows detailed Mistral token and spend usage per API key, with a tray/panel indicator and desktop notifications.

## Status

Early skeleton. The data layer targets the Mistral Admin API and Beta Billing endpoints; see the project notes for endpoint details and permission caveats (Admin API is Enterprise-oriented and not available to every plan).

## Planned features

- Main window with per-key usage table, charts and period filters.
- Background polling of usage endpoints with local caching.
- Desktop notifications via `org.freedesktop.Notifications` when thresholds are crossed.
- StatusNotifierItem tray icon (ksni) with a compact summary.
- Optional native Wayland panel applet via GPUI layer-shell where the compositor supports wlr-layer-shell.

## Linux build dependencies

Debian/Ubuntu:

```sh
sudo apt install build-essential pkg-config libfontconfig-dev \
  libwayland-dev libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libvulkan1
```

Then:

```sh
cargo run
```

On Linux enable the `wayland` and `x11` features of `gpui_platform`; GPUI picks Wayland when `WAYLAND_DISPLAY` is set, otherwise X11 when `DISPLAY` is set.

## License

Apache-2.0.
