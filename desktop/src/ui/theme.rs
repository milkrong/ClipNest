//! The ClipNest palette and icons.
use gpui_kit::{
    assets::{icon_assets, Assets, IconName},
    component::{Theme, ThemeConfig},
    App, AssetSource, SharedString, Window,
};
use std::{borrow::Cow, rc::Rc};

icon_assets!(
    AppIcons,
    [
        ArrowRightLeft,
        ArrowUpRight,
        Circle,
        CircleStop,
        ClipboardList,
        Crop,
        Languages,
        Link2,
        Pencil,
        Power,
        Scan,
        ScanText,
        Share2,
        ShieldCheck,
        Sparkles,
        Square,
        SquareDashed,
        Trash,
        Type,
        Video,
        X
    ]
);

/// Component icons plus the ones only this app draws.
pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        match AppIcons.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        let mut names = AppIcons.list(path)?;
        names.extend(Assets.list(path)?);
        Ok(names)
    }
}

pub type Icon = IconName;

pub(super) fn glass_mode() -> bool {
    crate::startup::glass_selected(&std::env::args().collect::<Vec<_>>())
}

fn config(json: &str) -> Rc<ThemeConfig> {
    configured(json, glass_mode())
}

fn configured(json: &str, glass: bool) -> Rc<ThemeConfig> {
    let mut value: serde_json::Value = serde_json::from_str(json).expect("bundled theme JSON");
    if glass {
        // The adjacent GPUI surfaces use the same neutral reading palette and
        // concentric radii as GPU glass; their business and default theme stay intact.
        value["radius"] = 9.into();
        value["radius.lg"] = 18.into();
        let dark = value["mode"] == "dark";
        let colors = value["colors"].as_object_mut().expect("theme colors");
        for (key, light, night) in [
            ("background", "#edf3f5", "#1a242e"),
            ("foreground", "#203b34", "#e9f1ee"),
            ("muted.background", "#e3ecef", "#24323c"),
            ("muted.foreground", "#526a60", "#aac0b6"),
            ("border", "#d2dfe3", "#35444f"),
            ("input.border", "#d2dfe3", "#35444f"),
            ("list.background", "#e6eff0", "#202f38"),
            ("popover.background", "#edf3f5", "#24323c"),
            ("secondary.background", "#e3ecef", "#24323c"),
            ("tab_bar.background", "#e3ecef", "#24323c"),
        ] {
            colors.insert(key.into(), if dark { night } else { light }.into());
        }
    }
    Rc::new(serde_json::from_value(value).expect("bundled themes are valid"))
}

pub fn init(cx: &mut App) {
    let theme = Theme::global_mut(cx);
    theme.light_theme = config(include_str!("light.json"));
    theme.dark_theme = config(include_str!("dark.json"));
    Theme::sync_system_appearance(None, cx);
}

/// Follows the system between light and dark.
pub fn sync(window: &mut Window, cx: &mut App) {
    Theme::sync_system_appearance(Some(window), cx);
}

#[cfg(test)]
mod tests {
    #[test]
    fn adjacent_glass_and_default_palettes_decode_in_both_appearances() {
        for json in [include_str!("light.json"), include_str!("dark.json")] {
            for glass in [false, true] {
                let _ = super::configured(json, glass);
            }
        }
    }
}
