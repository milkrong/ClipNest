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

fn config(json: &str) -> Rc<ThemeConfig> {
    Rc::new(serde_json::from_str(json).expect("bundled themes are valid"))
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
