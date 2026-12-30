# Liquid Glass preview, 2026-12-30

The real rust-glass frontend and isolated preview share `desktop/src/glass.rs`.
The continuous optical field is original procedural pixel data, generated once per
appearance/background variant and cached until GPU device loss. It is never a
screenshot, wallpaper, or user content. Curved GPU glass refracts that field on
navigation, the floating history surface, reading surface, image bearing, selected
row, category selection, tools, menus, quick settings, and deletion alert.

Reading glass has a narrower brightness range and more haze than controls. Text
and original image pixels are drawn above the glass. The selected history row keeps
a small green marker. Wide reading content starts at 93 points instead of 132;
the category controls occupy the space beside it. Minimum detail stays 460 × 440.

Quick settings expose session-only Reduce Transparency, Reduce Motion, and a
second optical-field arrangement. They do not write preferences or read system
accessibility preferences. Input, Core, database ownership and production routes
remain unchanged. The isolated preview initially selects the synthetic screenshot.

## Platform boundary

The local macOS SDK declares public NSVisualEffectView and BehindWindow blending.
The current rust-glass winit/Metal host does not expose a transparent-window option
or native material view; its GPU scene is opaque. No unverified native compositor
patch was introduced. All delivered glass optics refract application-owned content,
not the desktop behind the window. This is a custom rust-glass material inspired
by Liquid Glass, not Apple's NSGlassEffectView or a claim of system Liquid Glass.

## Adjacent production UI

Full settings and authorization, original history/tools, editor, translation,
screenshot selection, recording tools and sharing continue to use the existing
GPUI implementations. Their bridges and Core actions remain intact. These have
not been visually rewritten; isolated preview explains the production-only routes
without launching them. No production UI or user data was opened during testing.

## Validation

Use the isolated validation commands in [Glass.md](../desktop/Glass.md).
The package uses a new bundle identifier, local ad-hoc signing, and its own output
folder. The older preview and original release packaging are unchanged.

## macOS window integration follow-up

The shared GPU host now opts into winit's public transparent titlebar, hidden
visual title and full-size content view while retaining real native controls and
the accessible NSWindow title. A 96-point left inset protects those controls.
The wide toolbar combines branding, search, capture tools, appearance and settings
on one row. Narrow windows retain a compact second search row and a safe Back
button. Control-Command-F toggles native fullscreen through the host; the isolated
demo provides session-only standard/minimum window sizing for repeatable checks.

In production `--glass` mode only, adjacent GPUI settings, translation and editor
surfaces share neutral reading colors, softened borders and 9/18-point radii.
The default entry keeps its original themes. These GPUI pages keep their renderer
and system appearance behavior; they have not become GPU glass or been opened
against production state during validation.

Native material tests actually installed runtime-gated NSGlassEffectView and
NSVisualEffectView over app-owned synthetic backing, with transparent winit
windows, a transparent GPU header, alpha-preserving presentation and explicit
nonopaque native layers. Both initial tests produced a black header. The adapter
advertised Opaque/PostMultiplied; subsequent PostMultiplied Glass and VisualEffect tests still
produced the black band. Those experiments were reverted from delivered source;
the patch, isolated probe bundles, screenshots and logs remain only in the new
artifact directory's experiments folder. This establishes a limit of the tested
integration, not impossibility of native material integration generally. The
shipping result uses continuous opaque app-owned GPU backdrop, with a transparent
system titlebar; it does not reveal the desktop or claim native system glass.

Local experiments are excluded from distribution packages.
