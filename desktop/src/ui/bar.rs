//! The small floating control shown while the screen is recorded.
use super::theme::Icon;
use crate::{
    cast::{clock, Status},
    state::{Event, Shared},
};
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants as _},
        h_flex, ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
    },
    *,
};
use std::time::Duration;

pub struct Bar {
    core: Shared,
    _tick: Task<()>,
}

impl Bar {
    pub const SIZE: (f32, f32) = (164., 40.);

    pub fn new(core: Shared, cx: &mut Context<Self>) -> Self {
        let tick = cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        });
        Self { core, _tick: tick }
    }
}

impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.core.lock().cast.status();
        let (time, saving) = match status {
            Status::Running { since, .. } => (clock(since.elapsed()), false),
            _ => ("正在保存".into(), true),
        };
        h_flex()
            .size_full()
            .pl_3()
            .pr_1p5()
            .gap_2()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_size(px(13.))
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .size(px(9.))
                    .flex_none()
                    .rounded_full()
                    .bg(cx.theme().danger),
            )
            .child(div().flex_1().font_semibold().child(time))
            .child(
                Button::new("stop")
                    .danger()
                    .small()
                    .icon(Icon::Square)
                    .label("停止")
                    .disabled(saving)
                    .on_click(cx.listener(|this, _, _, _| this.core.send(Event::Cast))),
            )
    }
}
