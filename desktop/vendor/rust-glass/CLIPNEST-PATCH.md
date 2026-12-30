# ClipNest local patches to rust-glass 0.5.1

This is the crates.io rust-glass 0.5.1 source with its MIT and Apache licenses.
Original package checksum: `0351bf6c5b8454cd9c4e54423ceeab9462614cdce9e8539d3cdbec248994f3ef`.

Local changes:

- `src/app.rs`: `Options::allow_system_clipboard`, default true. False disables native arboard reads and writes; only isolated demos disable it.
- `src/app.rs`: opt-in `Options::unified_titlebar` uses public winit macOS titlebar/full-size-content options, preserving native window controls; default false.
- `src/context.rs`: public `Context::close_window()` exposes the existing `HostCommand::Close` for normal standalone app shutdown.
- `src/widgets/menu.rs`: optional `MenuItem::text_color()` supplies application contrast tokens. Its default is None, preserving upstream colors. ClipNest uses it for readable destructive menu text in light and dark themes.

No shaders, GPU pipeline, material, layout, network, or data-format changes are made. Production clipboard behavior remains the upstream default.
