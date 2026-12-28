//! The translation page: the recognized text beside its translation.
use super::{
    panel::{hint, Panel},
    theme::Icon,
};
use crate::{
    state::Action,
    translate::{Progress, LIMIT},
};
use gpui_kit::{
    base::SelectableText,
    component::{
        button::{Button, ButtonVariants as _},
        h_flex, v_flex, ActiveTheme as _, Disableable as _, StyledExt as _,
    },
    prelude::FluentBuilder as _,
    *,
};

impl Panel {
    pub(super) fn translate_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(translation) = &self.data.translation else {
            return div().into_any_element();
        };
        let muted = cx.theme().muted_foreground;
        let column = |id: &'static str, title: SharedString| {
            v_flex().flex_1().min_w_0().h_full().child(
                div()
                    .id(id)
                    .flex_none()
                    .px_3()
                    .pt_2p5()
                    .pb_1()
                    .text_xs()
                    .text_color(muted)
                    .child(title),
            )
        };
        let body = |id: &'static str| {
            div()
                .id(id)
                .flex_1()
                .min_h_0()
                .px_3()
                .pb_2()
                .overflow_y_scroll()
                .text_sm()
                .line_height(relative(1.65))
        };
        let act = |action| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| {
                this.act(action, window, cx)
            })
        };
        let note = |text: SharedString| {
            div()
                .text_color(muted)
                .line_height(relative(1.6))
                .child(text)
        };
        let result = body("translation");
        let result = match &translation.progress {
            Progress::Reading => result.child(note("正在本机识别文字…".into())),
            Progress::Working => result.child(note("正在翻译…".into())),
            Progress::Downloading => {
                result.child(note("正在下载翻译模型，约 45 MB。完成后自动翻译。".into()))
            }
            Progress::Missing => result.child(
                v_flex()
                    .gap_2()
                    .items_start()
                    .child(note(
                        format!(
                            "首次使用「{}」需要下载离线模型，约 45 MB。之后翻译全部在本机完成。",
                            translation.direction.label()
                        )
                        .into(),
                    ))
                    .child(
                        Button::new("download-translator")
                            .primary()
                            .label("下载并翻译")
                            .on_click(act(Action::DownloadTranslator)),
                    ),
            ),
            Progress::Failed(error) => result.child(
                v_flex()
                    .gap_2()
                    .items_start()
                    .child(note(error.clone().into()))
                    .when(!translation.source.is_empty(), |view| {
                        view.child(
                            h_flex()
                                .gap_2()
                                .child(
                                    Button::new("retry")
                                        .outline()
                                        .label("重试")
                                        .on_click(act(Action::Retry)),
                                )
                                .when(translation.online, |row| {
                                    row.child(
                                        Button::new("use-offline")
                                            .outline()
                                            .label("改用离线翻译")
                                            .on_click(act(Action::Offline)),
                                    )
                                }),
                        )
                    }),
            ),
            Progress::Done(text) => result.child(SelectableText::new("translated", text.clone())),
        };
        let engine: SharedString = match (&self.data.service, translation.online) {
            (Some(host), true) => format!("在线 · {host}").into(),
            _ => "离线 · 本机翻译".into(),
        };
        let title: SharedString = if translation.cut {
            format!("原文 · 只翻译前 {LIMIT} 字").into()
        } else {
            "原文".into()
        };
        let done = matches!(translation.progress, Progress::Done(_));
        let waiting = matches!(
            translation.progress,
            Progress::Reading | Progress::Downloading
        );
        v_flex()
            .flex_1()
            .min_h_0()
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(
                        column("source-title", title)
                            .border_r_1()
                            .border_color(cx.theme().border)
                            .child(body("source").child(SelectableText::new(
                                "source-text",
                                translation.source.clone(),
                            ))),
                    )
                    .child(column("engine", format!("译文 · {engine}").into()).child(result)),
            )
            .child(
                h_flex()
                    .h(px(44.))
                    .flex_none()
                    .px_2p5()
                    .gap_1()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(
                        Button::new("reverse")
                            .ghost()
                            .icon(Icon::ArrowRightLeft)
                            .label(translation.direction.label())
                            .tooltip("切换翻译方向")
                            .disabled(waiting || translation.source.is_empty())
                            .on_click(act(Action::Reverse)),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("copy-translation")
                            .primary()
                            .icon(Icon::Copy)
                            .label("复制译文")
                            .child(hint("↵", cx))
                            .disabled(!done)
                            .on_click(act(Action::CopyTranslation)),
                    ),
            )
            .font_normal()
            .into_any_element()
    }
}
