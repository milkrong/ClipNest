//! The settings page.
use super::{
    panel::{paste, shortcut, Page, Panel},
    theme::Icon,
};
use crate::{
    state::{Action, Event},
    translate::Online,
    updates,
};
use gpui_kit::{
    base::SelectableText,
    component::{
        button::{Button, ButtonVariants as _},
        collapsible::Collapsible,
        h_flex,
        input::{Input, InputState},
        scroll::ScrollableElement as _,
        switch::Switch,
        v_flex, ActiveTheme as _, Disableable as _, Icon as Glyph, Sizable as _, StyledExt as _,
    },
    prelude::FluentBuilder as _,
    *,
};

pub(super) enum Update {
    Idle,
    Checking,
    Current,
    Available(String),
    Failed(String),
}

impl Update {
    fn message(&self) -> SharedString {
        match self {
            Self::Idle => "手动检查稳定版，不会自动安装。".into(),
            Self::Checking => "正在检查更新…".into(),
            Self::Current => "已是最新版本。".into(),
            Self::Available(version) => format!("发现新版本 v{version}").into(),
            Self::Failed(error) => error.clone().into(),
        }
    }
}

/// The fields of the online translation service.
pub(super) struct Service {
    open: bool,
    url: Entity<InputState>,
    model: Entity<InputState>,
    key: Entity<InputState>,
    saved: bool,
}

impl Service {
    pub(super) fn new(online: Online, window: &mut Window, cx: &mut Context<Panel>) -> Self {
        let mut field = |hint: &'static str, value: String, masked: bool| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(hint)
                    .default_value(value)
                    .masked(masked)
            })
        };
        // The stored key is never shown again.
        let hint = if online.key.is_empty() {
            "接口密钥"
        } else {
            "密钥已保存，留空则不更改"
        };
        Self {
            open: false,
            url: field(
                "接口地址，例如 https://api.example.com/v1",
                online.url,
                false,
            ),
            model: field("模型名称", online.model, false),
            key: field(hint, String::new(), true),
            saved: false,
        }
    }
}

const MODEL_FILES: &str = "config.json\ntokenizer.json\nmodel.safetensors";

impl Panel {
    fn check_update(&mut self, cx: &mut Context<Self>) {
        self.update = Update::Checking;
        cx.notify();
        let check = cx.background_spawn(async { updates::check() });
        cx.spawn(async move |this, cx| {
            let result = check.await;
            this.update(cx, |this, cx| {
                this.update = match result {
                    Ok(Some(version)) => Update::Available(version),
                    Ok(None) => Update::Current,
                    Err(e) => Update::Failed(e),
                };
                cx.notify();
            })
        })
        .detach();
    }

    fn toggle(
        &self,
        id: &'static str,
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
        checked: bool,
        action: fn(bool) -> Action,
        cx: &mut Context<Self>,
    ) -> (Switch, Div) {
        let title = title.into();
        let switch = Switch::new(id)
            .checked(checked)
            .accessibility_label(title.clone())
            .on_change(cx.listener(move |this, on: &bool, window, cx| {
                this.act(action(*on), window, cx);
            }));
        (switch, describe(title, text.into(), cx))
    }

    fn model_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let step = |text: &'static str| div().line_height(relative(1.55)).child(text);
        let dir = self
            .data
            .model_dir
            .as_ref()
            .map(|dir| dir.display().to_string())
            .unwrap_or_default();
        v_flex()
            .gap_1p5()
            .items_start()
            .child(step(
                "1. 从指定版本（7999e1d）下载这三个文件，保留原文件名。",
            ))
            .child(code("model-files", MODEL_FILES, cx))
            .child(
                Button::new("model-source")
                    .small()
                    .outline()
                    .icon(Icon::ExternalLink)
                    .label("打开 Hugging Face 模型页")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.act(Action::ModelSource, window, cx);
                    })),
            )
            .child(code("model-url", self.data.model_url.clone(), cx))
            .child(step("2. 将三个文件直接放入下方目录，不要再套一层文件夹。"))
            .child(
                Button::new("model-folder")
                    .small()
                    .outline()
                    .icon(Icon::FolderOpen)
                    .label("打开模型目录")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.act(Action::ModelFolder, window, cx);
                    })),
            )
            .child(code("model-dir", dir, cx))
            .child(step(
                "3. 再次开启「本地语义检索」。只会下载缺失或校验失败的文件。关键词搜索无需模型。",
            ))
    }

    fn save_service(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = |field: &Entity<InputState>| field.read(cx).value().to_string();
        let online = Online {
            enabled: false,
            url: value(&self.service.url),
            model: value(&self.service.model),
            key: value(&self.service.key),
        };
        let result = self.core.save_online(online);
        self.service.saved = result.is_ok();
        self.error = result.err().unwrap_or_default();
        if self.service.saved {
            self.service.key.update(cx, |key, cx| {
                key.set_value("", window, cx);
                key.set_placeholder("密钥已保存，留空则不更改", window, cx);
            });
        }
        self.reload(window, cx);
    }

    fn translation_settings(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let data = &self.data;
        let models = data
            .translators
            .iter()
            .map(|(direction, present)| {
                format!(
                    "{} {}",
                    direction.label(),
                    if *present { "已下载" } else { "未下载" }
                )
            })
            .collect::<Vec<_>>()
            .join(" · ");
        let offline = setting(
            describe(
                "离线翻译模型".into(),
                format!("{models}。首次使用时询问下载，各约 45 MB。").into(),
                cx,
            ),
            Button::new("translator-folder")
                .outline()
                .icon(Icon::FolderOpen)
                .label("打开")
                .disabled(!data.storage_available)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.act(Action::TranslatorFolder, window, cx);
                })),
            cx,
        );
        let text: SharedString = match (&data.service, data.online) {
            (Some(host), true) => format!("识别出的文字会发送到 {host}，截图不会发送。").into(),
            (Some(host), false) => format!("已关闭，不联网。开启后文字会发送到 {host}。").into(),
            (None, _) => "默认只用离线翻译。先填写下方的服务，再开启。".into(),
        };
        let (switch, label) = self.toggle(
            "online",
            "使用在线翻译",
            text,
            data.online,
            Action::Online,
            cx,
        );
        let online = setting(
            label,
            switch.disabled(data.service.is_none() && !data.online),
            cx,
        );
        let fields = v_flex()
            .gap_1p5()
            .child(div().line_height(relative(1.55)).child(
                "支持兼容 OpenAI 对话接口的服务，费用由你的服务账号承担。密钥未加密保存在本机。",
            ))
            .child(Input::new(&self.service.url).id("service-url").small())
            .child(Input::new(&self.service.model).id("service-model").small())
            .child(Input::new(&self.service.key).id("service-key").small())
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("service-save")
                            .small()
                            .outline()
                            .label("保存")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.save_service(window, cx);
                            })),
                    )
                    .when(self.service.saved, |row| row.child("已保存")),
            );
        vec![
            offline,
            online,
            disclosure(
                "service",
                "在线翻译服务",
                self.service.open,
                fields,
                cx.listener(|this, _, _, cx| {
                    this.service.open = !this.service.open;
                    cx.notify();
                }),
            ),
        ]
    }

    fn storage_settings(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let data = &self.data;
        let storage = Switch::new("persist")
            .checked(data.persistent)
            .accessibility_label("本地保存历史")
            .disabled(!data.storage_available || data.installing)
            // Both directions ask first.
            .on_change(cx.listener(|this, _, window, cx| {
                this.open(Page::Storage, window, cx);
            }));
        let text = if !data.storage_available {
            "本次会话仅使用内存。"
        } else if data.persistent {
            "重启后恢复图文和收藏。数据库未加密。"
        } else {
            "默认退出即清空。开启后可使用语义检索和 MCP。"
        };
        let mut rows = vec![setting(
            describe("本地保存历史".into(), text.into(), cx),
            storage,
            cx,
        )];
        if !data.persistent {
            return rows;
        }
        let state: SharedString = if data.installing {
            "正在下载或校验模型…".into()
        } else if data.semantic && data.pending > 0 {
            format!("还有 {} 条待索引，关键词仍可用。", data.pending).into()
        } else if data.semantic {
            "已就绪 · 搜索时自动匹配相关内容。".into()
        } else if data.ready {
            "优先使用本机模型，校验失败时重新下载。".into()
        } else {
            "开启时从 Hugging Face 下载模型，约 96 MB。".into()
        };
        let (switch, label) = self.toggle(
            "semantic",
            "本地语义检索",
            state,
            data.semantic,
            Action::Semantic,
            cx,
        );
        rows.push(setting(label, switch.disabled(data.installing), cx));
        rows.push(disclosure(
            "model-help",
            "模型与离线安装 · BAAI/bge-small-zh-v1.5",
            self.model_help,
            self.model_page(cx),
            cx.listener(|this, _, _, cx| {
                this.model_help = !this.model_help;
                cx.notify();
            }),
        ));
        let shared = data.items.iter().filter(|e| e.shared).count();
        let title = if data.mcp {
            format!("MCP 只读检索 · 已共享 {shared} 条")
        } else {
            "MCP 只读检索".into()
        };
        let text = if data.mcp {
            "退出后共享仍有效。关闭会撤销全部授权。"
        } else {
            "开启后仍需逐条授权。仅提供文字和 OCR，收藏不会自动共享。"
        };
        let (switch, label) = self.toggle("mcp", title, text, data.mcp, Action::Mcp, cx);
        rows.push(setting(label, switch, cx));
        if data.mcp {
            let server = data
                .server
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "未找到同目录的 clipnest-mcp，请检查安装包。".into());
            let help = v_flex()
                .gap_1p5()
                .child(div().line_height(relative(1.55)).child(
                    "将下面的可执行文件设为本地 stdio 命令，无需参数。所有连接的客户端共用同一份授权，客户端可能将内容发往云端。",
                ))
                .child(code("mcp-server", server, cx));
            rows.push(disclosure(
                "mcp-help",
                "连接 MCP 客户端",
                self.mcp_help,
                help,
                cx.listener(|this, _, _, cx| {
                    this.mcp_help = !this.mcp_help;
                    cx.notify();
                }),
            ));
        }
        rows
    }

    fn update_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = describe(
            concat!("拾片 v", env!("CARGO_PKG_VERSION")).into(),
            self.update.message(),
            cx,
        );
        let button = match self.update {
            Update::Available(_) => Button::new("download")
                .primary()
                .label("前往下载")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.act(Action::Downloads, window, cx);
                })),
            _ => Button::new("check-update")
                .outline()
                .label(if matches!(self.update, Update::Failed(_)) {
                    "重新检查"
                } else {
                    "检查更新"
                })
                .disabled(matches!(self.update, Update::Checking))
                .on_click(cx.listener(|this, _, _, cx| this.check_update(cx))),
        };
        setting(label, button, cx)
    }

    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let data = &self.data;
        let login = {
            let place = if cfg!(target_os = "macos") {
                "菜单栏"
            } else {
                "系统托盘"
            };
            let (switch, label) = self.toggle(
                "login",
                "登录时自动启动",
                format!("登录后常驻{place}，不弹出历史面板。"),
                data.login,
                Action::Login,
                cx,
            );
            setting(label, switch.disabled(data.demo), cx)
        };
        let remember = {
            let (switch, label) = self.toggle(
                "remember",
                "记住上次记录状态",
                if data.remember && data.recording {
                    "下次启动会自动记录新复制的图文。"
                } else {
                    "只记住开启或暂停，关闭此项后下次启动默认暂停。"
                },
                data.remember,
                Action::Remember,
                cx,
            );
            setting(label, switch, cx)
        };
        let edit = {
            let (switch, label) = self.toggle(
                "edit-after-capture",
                "截图后打开编辑器",
                "确认后才复制和记录。关闭后截图直接复制。",
                data.edit_after_capture,
                Action::EditAfterCapture,
                cx,
            );
            setting(label, switch, cx)
        };
        let cast = [
            (
                "system-sound",
                "录屏包含系统声音",
                "录下电脑正在播放的声音。",
                data.sound.system,
                Action::SystemSound as fn(bool) -> Action,
            ),
            (
                "microphone",
                "录屏包含麦克风",
                "首次使用时，系统可能会询问权限。",
                data.sound.microphone,
                Action::Microphone,
            ),
        ]
        .map(|(id, title, text, on, action)| {
            let (switch, label) = self.toggle(id, title, text, on, action, cx);
            setting(label, switch, cx)
        });
        let folder = setting(
            describe(
                "录屏文件夹".into(),
                crate::cast::folder()
                    .map(|dir| dir.display().to_string())
                    .unwrap_or_else(|| "找不到视频文件夹".into())
                    .into(),
                cx,
            ),
            Button::new("cast-folder")
                .outline()
                .icon(Icon::FolderOpen)
                .label("打开")
                .disabled(data.demo)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.act(Action::CastFolder, window, cx);
                })),
            cx,
        );
        let clear = setting(
            describe(
                format!("历史记录 · {} / 50", data.items.len()).into(),
                "原始图文上限 64 MiB，收藏不自动淘汰。".into(),
                cx,
            ),
            Button::new("clear")
                .danger()
                .outline()
                .icon(Icon::Trash)
                .label("清空历史")
                .disabled(data.items.is_empty())
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open(Page::Clear, window, cx);
                })),
            cx,
        );
        let muted = cx.theme().muted_foreground;
        let keys: [String; 7] = [
            format!("{} 历史", shortcut("V")),
            format!("{} 截图", shortcut("A")),
            format!("{} 翻译", shortcut("F")),
            format!("{} 录屏", shortcut("R")),
            "↑↓ 选择".into(),
            "回车复制".into(),
            format!("{} 粘贴", paste()),
        ];
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                v_flex()
                    .id("settings-page")
                    .size_full()
                    .px(relative(0.05))
                    .py_3()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings)
                    .child(div().text_base().font_semibold().child("启动与记录"))
                    .child(login)
                    .child(remember)
                    .child(edit)
                    .children(self.translation_settings(cx))
                    .children(cast)
                    .child(folder)
                    .children(self.storage_settings(cx))
                    .child(clear)
                    .child(self.update_row(cx))
                    .child(
                        h_flex()
                            .flex_none()
                            .flex_wrap()
                            .justify_between()
                            .mt_2p5()
                            .gap_2()
                            .text_xs()
                            .text_color(muted)
                            .children(keys),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .mt_2p5()
                            .gap_2()
                            .text_xs()
                            .text_color(muted)
                            .child(Glyph::new(Icon::ShieldCheck).small())
                            .child("本机识别 · 无云端同步")
                            .child(div().flex_1())
                            .child(
                                Button::new("quit")
                                    .ghost()
                                    .icon(Icon::Power)
                                    .label("退出拾片")
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.core.send(Event::Quit);
                                    })),
                            ),
                    ),
            )
            .vertical_scrollbar(&self.settings)
    }
}

fn describe(title: SharedString, text: SharedString, cx: &App) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .child(div().font_semibold().child(title))
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(text),
        )
}

fn setting(label: Div, control: impl IntoElement, cx: &App) -> AnyElement {
    h_flex()
        .flex_none()
        .gap_2()
        .py_2p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(label)
        .child(control)
        .into_any_element()
}

fn disclosure(
    id: &'static str,
    title: &'static str,
    open: bool,
    content: impl IntoElement,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    Collapsible::new()
        .flex_none()
        .open(open)
        .my_2()
        .gap_1p5()
        .text_xs()
        .child(
            h_flex().child(
                Button::new(id)
                    .small()
                    .ghost()
                    .compact()
                    .icon(if open {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    })
                    .label(title)
                    .aria_expanded(open)
                    .on_click(toggle),
            ),
        )
        .content(content)
        .into_any_element()
}

/// A path or URL that can be selected and copied.
fn code(id: &'static str, text: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Label)
        .aria_value(text.clone())
        .test_support()
        .w_full()
        .p_2()
        .rounded(cx.theme().radius)
        .bg(cx.theme().muted)
        .font_family(cx.theme().mono_font_family.clone())
        .child(SelectableText::new("text", text))
}
