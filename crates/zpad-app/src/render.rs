use crate::actions::*;
use crate::icons::{self, file_icon_spec, zed_icon};
use crate::workspace::{PaletteIcon, PaletteKind, Workspace};
use crate::zed_theme::ZedTokens;
use gpui_kit::{
    Anchor, Context, ExternalPaths, FontWeight, HighlightStyle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, StyleRefinement, Styled, TestSupportExt as _, Window,
    WindowControlArea,
    component::{
        ActiveTheme as _, Icon, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Editor, GutterStyle, Input},
        menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
        text::{TextView, TextViewStyle},
    },
    div, prelude::*, px, relative, rems, transparent_black,
};
use std::sync::Arc;
use zpad_core::{FileEncoding, FileEol, LanguageId, TabId, ThemeMode, ThemePreset, ViewMode};

#[derive(Clone)]
struct TabDrag {
    index: usize,
    title: SharedString,
    preset: ThemePreset,
}

struct TabDragPreview {
    title: SharedString,
    preset: ThemePreset,
}

impl Render for TabDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = ZedTokens::for_preset(self.preset, cx.theme().is_dark());
        div()
            .px(px(10.0))
            .h(px(28.0))
            .rounded(px(4.0))
            .bg(tokens.elevated_surface_bg)
            .border_1()
            .border_color(tokens.border)
            .shadow_md()
            .flex()
            .items_center()
            .text_size(px(12.0))
            .text_color(tokens.text)
            .child(self.title.clone())
    }
}

fn palette_icon_svg(icon: PaletteIcon) -> &'static [u8] {
    match icon {
        PaletteIcon::Note => icons::FILE_NOTE,
        PaletteIcon::File => icons::FILE_GENERIC,
        PaletteIcon::Plus => icons::PLUS,
        PaletteIcon::FolderOpen => icons::FOLDER_OPEN,
        PaletteIcon::Save => icons::SAVE,
        PaletteIcon::SaveAs => icons::COPY,
        PaletteIcon::Preview => icons::EYE,
        PaletteIcon::Search => icons::SEARCH,
        PaletteIcon::Pin => icons::PIN,
        PaletteIcon::Rename => icons::EDIT,
        PaletteIcon::Close => icons::CLOSE,
        PaletteIcon::Trash => icons::TRASH,
        PaletteIcon::Theme => icons::SUN,
        PaletteIcon::Wrap => icons::WRAP_TEXT,
        PaletteIcon::Lines => icons::HASH,
        PaletteIcon::Whitespace => icons::WHITESPACE,
        PaletteIcon::Language => icons::FILE_CODE,
        PaletteIcon::Encoding => icons::INFO,
        PaletteIcon::Eol => icons::REFRESH,
        PaletteIcon::Recent => icons::FOLDER,
        PaletteIcon::Reload => icons::REFRESH,
        PaletteIcon::ZoomIn => icons::PLUS,
        PaletteIcon::ZoomOut => icons::MINUS,
        PaletteIcon::ZoomReset => icons::HASH,
        PaletteIcon::Quit => icons::QUIT,
        PaletteIcon::Check => icons::CHECK,
    }
}

fn format_number_commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

#[allow(clippy::too_many_arguments)]
fn icon_btn(
    id: &'static str,
    svg: &'static [u8],
    size_px: f32,
    btn_px: f32,
    active: bool,
    wash_when_active: bool,
    tokens: ZedTokens,
    tooltip: &'static str,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let icon_color = if active {
        tokens.icon_accent
    } else {
        tokens.icon_muted
    };
    let hover_fg = tokens.icon;
    let hover_bg = tokens.ghost_hover;
    let active_bg = tokens.accent_wash;
    div()
        .id(id)
        .w(px(btn_px))
        .h(px(btn_px))
        .flex_shrink_0()
        .rounded(px(5.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(active && wash_when_active, |el| el.bg(active_bg))
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(tooltip).build(window, cx)
        })
        .child(zed_icon(svg, size_px, icon_color))
}

fn current_markdown_heading(text: &str, cursor_line: usize) -> Option<String> {
    let mut heading = None;
    for (ix, line) in text.lines().enumerate() {
        if ix > cursor_line {
            break;
        }
        let t = line.trim();
        if t.starts_with('#') && t.chars().find(|c| *c != '#') == Some(' ') {
            heading = Some(t.to_string());
        }
    }
    heading
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let tokens = ZedTokens::for_preset(self.settings.theme_preset, theme.is_dark());
        let win_w = f32::from(window.bounds().size.width);
        let s = self.ui_scale();
        let ui_font = SharedString::from(self.settings.ui_font_family.clone());

        let root = div()
            .id("zpad-root")
            .track_focus(&self.focus_handle)
            .key_context("ZPad")
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(tokens.editor_bg)
            .text_color(tokens.text)
            .font_family(ui_font)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                let mut opened_any = false;
                for p in paths.paths() {
                    if p.is_file() {
                        this.open_file_path(p.clone(), window, cx);
                        opened_any = true;
                    }
                }
                if !opened_any && !paths.paths().is_empty() {
                    this.flash("Only files can be opened");
                    cx.notify();
                }
            }));

        let root = bind_actions(root, cx);

        let show_title_bar = self.settings.show_title_bar;
        let title_bar = show_title_bar
            .then(|| self.render_title_bar(win_w, s, tokens, window, cx));
        let tab_bar = self.render_tab_bar(win_w, s, !show_title_bar, tokens, window, cx);
        let toolbar = self.render_toolbar(win_w, s, tokens, cx);
        let find_bar = self.render_find_bar(s, tokens, cx);
        let banner = self.render_banners(s, tokens, cx);
        let main_area = self.render_main_area(win_w, tokens, cx);
        let status_bar = self.render_status_bar(win_w, s, tokens, cx);
        let overlay = self.render_palette_overlay(s, tokens, cx);

        root.when_some(title_bar, |el, tb| el.child(tb))
            .child(tab_bar)
            .when_some(toolbar, |el, tb| el.child(tb))
            .when_some(find_bar, |el, fb| el.child(fb))
            .when_some(banner, |el, b| el.child(b))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_hidden()
                    .bg(tokens.editor_bg)
                    .child(main_area),
            )
            .child(status_bar)
            .when_some(overlay, |el, o| el.child(o))
    }
}

#[allow(clippy::too_many_arguments)]
fn build_app_menu_from_state(
    mut menu: PopupMenu,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    active_theme: ThemeMode,
    active_preset: ThemePreset,
    show_title_bar: bool,
    soft_wrap: bool,
    line_numbers: bool,
    show_whitespace: bool,
    can_preview: bool,
    is_preview: bool,
    is_pinned: bool,
    is_file: bool,
    has_tab: bool,
    workspace_entity: gpui_kit::Entity<Workspace>,
) -> PopupMenu {
    let ws_vd = workspace_entity.clone();
    let ws_vl = workspace_entity.clone();
    let ws_od = workspace_entity.clone();
    let ws_ol = workspace_entity.clone();
    let ws_sys = workspace_entity;

    menu = menu
        .item(
            PopupMenuItem::new("New Note")
                .icon(Icon::default().data(icons::PLUS))
                .action(Box::new(NewNote)),
        )
        .item(
            PopupMenuItem::new("Open File…")
                .icon(Icon::default().data(icons::FOLDER_OPEN))
                .action(Box::new(OpenFile)),
        )
        .item(
            PopupMenuItem::new("Save")
                .icon(Icon::default().data(icons::SAVE))
                .disabled(!has_tab)
                .action(Box::new(SaveFile)),
        )
        .item(
            PopupMenuItem::new("Save As…")
                .icon(Icon::default().data(icons::COPY))
                .disabled(!has_tab)
                .action(Box::new(SaveFileAs)),
        )
        .separator()
        .item(
            PopupMenuItem::new("Command Palette…")
                .icon(Icon::default().data(icons::COMMAND))
                .action(Box::new(ToggleCommandPalette)),
        )
        .submenu_with_icon(
            Some(Icon::default().data(icons::FOLDER)),
            "Go",
            window,
            cx,
            move |sub, _, _| {
                sub.item(
                    PopupMenuItem::new("Notes & Open Files…")
                        .icon(Icon::default().data(icons::FILE_NOTE))
                        .action(Box::new(ToggleNotesPalette)),
                )
                .item(
                    PopupMenuItem::new("Recent Files…")
                        .icon(Icon::default().data(icons::FOLDER_OPEN))
                        .action(Box::new(ToggleRecentPalette)),
                )
                .item(
                    PopupMenuItem::new("Trash Bin…")
                        .icon(Icon::default().data(icons::TRASH))
                        .action(Box::new(ToggleBinPalette)),
                )
            },
        )
        .submenu_with_icon(
            Some(Icon::default().data(icons::EYE)),
            "View",
            window,
            cx,
            move |sub, _, _| {
                sub.item(
                    PopupMenuItem::new(if is_preview {
                        "Raw Editor"
                    } else {
                        "Markdown Preview"
                    })
                    .icon(Icon::default().data(icons::EYE))
                    .disabled(!can_preview)
                    .action(Box::new(TogglePreview)),
                )
                .separator()
                .item(
                    PopupMenuItem::new("Title Bar")
                        .checked(show_title_bar)
                        .action(Box::new(ToggleTitleBar)),
                )
                .item(
                    PopupMenuItem::new("Soft Wrap")
                        .checked(soft_wrap)
                        .action(Box::new(ToggleSoftWrap)),
                )
                .item(
                    PopupMenuItem::new("Line Numbers")
                        .checked(line_numbers)
                        .action(Box::new(ToggleLineNumbers)),
                )
                .item(
                    PopupMenuItem::new("Show Invisibles")
                        .checked(show_whitespace)
                        .action(Box::new(ToggleWhitespace)),
                )
                .separator()
                .item(
                    PopupMenuItem::new("Zoom In")
                        .icon(Icon::default().data(icons::PLUS))
                        .action(Box::new(ZoomIn)),
                )
                .item(
                    PopupMenuItem::new("Zoom Out")
                        .icon(Icon::default().data(icons::MINUS))
                        .action(Box::new(ZoomOut)),
                )
                .item(
                    PopupMenuItem::new("Reset Editor Zoom")
                        .icon(Icon::default().data(icons::HASH))
                        .action(Box::new(ZoomReset)),
                )
                .separator()
                .item(
                    PopupMenuItem::new("Increase UI Size")
                        .icon(Icon::default().data(icons::PLUS))
                        .action(Box::new(UiZoomIn)),
                )
                .item(
                    PopupMenuItem::new("Decrease UI Size")
                        .icon(Icon::default().data(icons::MINUS))
                        .action(Box::new(UiZoomOut)),
                )
                .item(
                    PopupMenuItem::new("Reset UI Size")
                        .icon(Icon::default().data(icons::HASH))
                        .action(Box::new(UiZoomReset)),
                )
            },
        )
        .submenu_with_icon(
            Some(Icon::default().data(icons::EDIT)),
            "Note",
            window,
            cx,
            move |sub, _, _| {
                let mut m = sub
                    .item(
                        PopupMenuItem::new("Rename & Tags…")
                            .icon(Icon::default().data(icons::EDIT))
                            .disabled(!has_tab)
                            .action(Box::new(ToggleRenameModal)),
                    )
                    .item(
                        PopupMenuItem::new(if is_pinned { "Unpin Tab" } else { "Pin Tab" })
                            .icon(Icon::default().data(icons::PIN))
                            .disabled(!has_tab)
                            .action(Box::new(TogglePinTab)),
                    );
                if has_tab && !is_file {
                    m = m.separator().item(
                        PopupMenuItem::new("Move to Trash Bin")
                            .icon(Icon::default().data(icons::TRASH))
                            .danger()
                            .action(Box::new(DeleteNoteToBin)),
                    );
                }
                m
            },
        )
        .submenu_with_icon(
            Some(Icon::default().data(if active_theme == ThemeMode::Dark {
                icons::MOON
            } else {
                icons::SUN
            })),
            "Theme",
            window,
            cx,
            move |sub, _, _| {
                let e1 = ws_vd.clone();
                let e2 = ws_vl.clone();
                let e3 = ws_od.clone();
                let e4 = ws_ol.clone();
                let e5 = ws_sys.clone();
                sub.item(
                    PopupMenuItem::new("Vercel Dark")
                        .checked(active_preset == ThemePreset::Vercel && active_theme == ThemeMode::Dark)
                        .on_click(move |_, window, cx| {
                            e1.update(cx, |ws, cx| {
                                ws.set_theme_preset_and_mode(ThemePreset::Vercel, ThemeMode::Dark, window, cx)
                            });
                        }),
                )
                .item(
                    PopupMenuItem::new("Vercel Light")
                        .checked(active_preset == ThemePreset::Vercel && active_theme == ThemeMode::Light)
                        .on_click(move |_, window, cx| {
                            e2.update(cx, |ws, cx| {
                                ws.set_theme_preset_and_mode(ThemePreset::Vercel, ThemeMode::Light, window, cx)
                            });
                        }),
                )
                .separator()
                .item(
                    PopupMenuItem::new("One Dark")
                        .checked(active_preset == ThemePreset::ZedOne && active_theme == ThemeMode::Dark)
                        .on_click(move |_, window, cx| {
                            e3.update(cx, |ws, cx| {
                                ws.set_theme_preset_and_mode(ThemePreset::ZedOne, ThemeMode::Dark, window, cx)
                            });
                        }),
                )
                .item(
                    PopupMenuItem::new("One Light")
                        .checked(active_preset == ThemePreset::ZedOne && active_theme == ThemeMode::Light)
                        .on_click(move |_, window, cx| {
                            e4.update(cx, |ws, cx| {
                                ws.set_theme_preset_and_mode(ThemePreset::ZedOne, ThemeMode::Light, window, cx)
                            });
                        }),
                )
                .separator()
                .item(
                    PopupMenuItem::new("Follow System")
                        .checked(active_theme == ThemeMode::System)
                        .on_click(move |_, window, cx| {
                            e5.update(cx, |ws, cx| {
                                ws.set_theme_mode(ThemeMode::System, window, cx)
                            });
                        }),
                )
                .item(
                    PopupMenuItem::new("Theme Selector…")
                        .action(Box::new(ToggleThemePicker)),
                )
            },
        )
        .separator()
        .item(
            PopupMenuItem::new("Quit Z Pad")
                .icon(Icon::default().data(icons::QUIT))
                .danger()
                .action(Box::new(Quit)),
        );
    menu
}

fn bind_actions<E: InteractiveElement>(el: E, cx: &mut Context<Workspace>) -> E {
    el.on_action(cx.listener(|this, _: &NewNote, window, cx| this.new_note(window, cx)))
        .on_action(cx.listener(|this, _: &OpenFile, window, cx| this.open_file_dialog(window, cx)))
        .on_action(cx.listener(|this, _: &SaveFile, window, cx| this.save_active(window, cx)))
        .on_action(cx.listener(|this, _: &SaveFileAs, window, cx| this.save_active_as(window, cx)))
        .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
            if let Some(id) = this.active_tab_id {
                this.close_tab(id, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &CloseOtherTabs, window, cx| {
            if let Some(id) = this.active_tab_id {
                this.close_other_tabs_except(id, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &TogglePinTab, _, cx| {
            if let Some(id) = this.active_tab_id {
                this.toggle_pin(id);
                cx.notify();
            }
        }))
        .on_action(cx.listener(|this, _: &NextTab, window, cx| this.cycle_tab(1, window, cx)))
        .on_action(cx.listener(|this, _: &PrevTab, window, cx| this.cycle_tab(-1, window, cx)))
        .on_action(
            cx.listener(|this, _: &TogglePreview, window, cx| this.toggle_preview(window, cx)),
        )
        .on_action(cx.listener(|this, _: &ToggleFindBar, window, cx| {
            this.open_find_bar(false, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleReplaceBar, window, cx| {
            this.open_find_bar(true, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleNotesPalette, window, cx| {
            this.open_palette(PaletteKind::Notes, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleThemePicker, window, cx| {
            this.open_palette(PaletteKind::Themes, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleCommandPalette, window, cx| {
            this.open_palette(PaletteKind::Commands, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleRecentPalette, window, cx| {
            this.open_palette(PaletteKind::Recent, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleBinPalette, window, cx| {
            this.open_palette(PaletteKind::Bin, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleRenameModal, window, cx| {
            this.open_palette(PaletteKind::RenameMeta, window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleSoftWrap, window, cx| {
            this.apply_editor_setting("wrap", window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleLineNumbers, window, cx| {
            this.apply_editor_setting("numbers", window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleWhitespace, window, cx| {
            this.apply_editor_setting("whitespace", window, cx);
        }))
        .on_action(cx.listener(|this, _: &ToggleTitleBar, window, cx| {
            this.apply_editor_setting("title_bar", window, cx);
        }))
        .on_action(cx.listener(|this, _: &CycleTheme, window, cx| this.cycle_theme(window, cx)))
        .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.adjust_zoom(1.0, false, cx)))
        .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.adjust_zoom(-1.0, false, cx)))
        .on_action(cx.listener(|this, _: &ZoomReset, _, cx| this.adjust_zoom(0.0, true, cx)))
        .on_action(cx.listener(|this, _: &UiZoomIn, _, cx| this.adjust_ui_zoom(1.0, false, cx)))
        .on_action(cx.listener(|this, _: &UiZoomOut, _, cx| this.adjust_ui_zoom(-1.0, false, cx)))
        .on_action(cx.listener(|this, _: &UiZoomReset, _, cx| this.adjust_ui_zoom(0.0, true, cx)))
        .on_action(cx.listener(|this, _: &DeleteNoteToBin, window, cx| {
            if let Some(id) = this.active_tab_id {
                this.delete_to_bin(id, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &Dismiss, window, cx| {
            if this.palette.is_some() {
                this.palette = None;
                this.focus_active_editor(window, cx);
                cx.notify();
            } else if this.find_open {
                this.close_find_bar(window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &Quit, window, cx| {
            this.save_window_bounds(window);
            this.flush_all_before_quit(cx);
            cx.quit();
        }))
}

fn render_logo_menu_button(
    entity_menu: gpui_kit::Entity<Workspace>,
    btn_w: f32,
    btn_h: f32,
    icon_sz: f32,
    tokens: ZedTokens,
) -> gpui_kit::AnyElement {
    Button::new("tb-menu")
        .ghost()
        .small()
        .w(px(btn_w))
        .h(px(btn_h))
        .icon(zed_icon(icons::ZPAD_MARK, icon_sz, tokens.icon))
        .tooltip("Z Pad Menu")
        .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, window, cx| {
            let snapshot = entity_menu.read(cx);
            let active_theme = snapshot.settings.theme;
            let active_preset = snapshot.settings.theme_preset;
            let show_title_bar = snapshot.settings.show_title_bar;
            let soft_wrap = snapshot.settings.soft_wrap;
            let line_numbers = snapshot.settings.line_numbers;
            let show_whitespace = snapshot.settings.show_whitespace;
            let active_tab = snapshot.active_tab();
            let can_preview = active_tab.is_some_and(|t| t.meta.can_preview());
            let is_preview = active_tab.is_some_and(|t| t.meta.view_mode == ViewMode::Preview);
            let is_pinned = active_tab.is_some_and(|t| t.meta.pinned);
            let is_file = active_tab.is_some_and(|t| t.meta.is_file_backed());
            let has_tab = active_tab.is_some();
            let ws = entity_menu.clone();
            build_app_menu_from_state(
                menu,
                window,
                cx,
                active_theme,
                active_preset,
                show_title_bar,
                soft_wrap,
                line_numbers,
                show_whitespace,
                can_preview,
                is_preview,
                is_pinned,
                is_file,
                has_tab,
                ws,
            )
        })
        .into_any_element()
}

fn render_window_controls(
    is_max: bool,
    ctrl_w: f32,
    icon_sz: f32,
    tokens: ZedTokens,
    cx: &gpui_kit::App,
) -> gpui_kit::AnyElement {
    let win_ctrl = |id: &'static str,
                    label: &'static str,
                    icon: IconName,
                    area: WindowControlArea,
                    is_close: bool| {
        let hover_bg = if is_close {
            cx.theme().danger
        } else {
            tokens.ghost_hover
        };
        let hover_fg = if is_close {
            cx.theme().danger_foreground
        } else {
            tokens.icon
        };
        div()
            .id(id)
            .test_support()
            .role(Role::Button)
            .aria_label(label)
            .w(px(ctrl_w))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .text_color(tokens.icon_muted)
            .hover(move |st| st.bg(hover_bg).text_color(hover_fg))
            .window_control_area(area)
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                window.prevent_default();
            })
            .child(Icon::new(icon).size(px(icon_sz)))
    };

    div()
        .flex_shrink_0()
        .h_full()
        .flex()
        .items_stretch()
        .child(win_ctrl(
            "minimize",
            "Minimize",
            IconName::WindowMinimize,
            WindowControlArea::Min,
            false,
        ))
        .child(win_ctrl(
            "maximize",
            if is_max { "Restore" } else { "Maximize" },
            if is_max {
                IconName::WindowRestore
            } else {
                IconName::WindowMaximize
            },
            WindowControlArea::Max,
            false,
        ))
        .child(win_ctrl(
            "close",
            "Close",
            IconName::WindowClose,
            WindowControlArea::Close,
            true,
        ))
        .into_any_element()
}

impl Workspace {
    /// Thin, clean title bar modeled after Zed / VS Code:
    /// - Left: Z Pad logo dropdown button (all app/file/view/note/theme/quit actions)
    /// - Center: quiet centered note info text inside native OS drag region (`WindowControlArea::Drag`)
    /// - Right: Notes, Command Palette, and Trash Bin icon buttons (outside `Drag` so clicks always fire!)
    ///   plus native Windows Minimize / Maximize / Close controls.
    fn render_title_bar(
        &self,
        win_w: f32,
        s: f32,
        tokens: ZedTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let bar_h = 34.0 * s;
        let btn_sz = 26.0 * s;
        let ic_sz = 15.0 * s;
        let ctrl_w = 40.0 * s;
        let is_max = window.is_maximized();
        let bin_count = self.bin_entries.len();
        let show_title = win_w >= 460.0;
        let entity_menu = cx.entity();

        let title_text = if let Some(tab) = self.active_tab() {
            let name = tab.display_title(cx);
            if let Some(folder) = tab
                .meta
                .file_path
                .as_ref()
                .and_then(|p| p.parent())
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
            {
                if win_w >= 720.0 {
                    format!("{name} - {folder} - Z Pad")
                } else {
                    name
                }
            } else if win_w >= 640.0 {
                format!("{name} - Z Pad")
            } else {
                name
            }
        } else {
            "Z Pad".to_string()
        };

        div()
            .id("zpad-title-bar")
            .w_full()
            .h(px(bar_h))
            .flex_shrink_0()
            .flex()
            .items_center()
            .bg(tokens.title_bar_bg)
            .border_b_1()
            .border_color(tokens.border_variant)
            .pl(px(6.0 * s))
            .child(
                // Left: Z logo menu (outside Drag area)
                div().flex_shrink_0().flex().items_center().child(
                    render_logo_menu_button(entity_menu, 28.0 * s, 26.0 * s, 16.5 * s, tokens),
                ),
            )
            .child(
                // Center: quiet note info text + native window drag/snap/double-click maximize
                div()
                    .id("tb-drag-title")
                    .flex_1()
                    .min_w(px(16.0))
                    .h_full()
                    .px(px(12.0 * s))
                    .window_control_area(WindowControlArea::Drag)
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(show_title, |el| {
                        el.child(
                            div()
                                .min_w(px(0.0))
                                .truncate()
                                .text_size(px(13.0 * s))
                                .text_color(tokens.text_muted)
                                .child(title_text),
                        )
                    }),
            )
            .child(
                // Right: Notes, Command Palette, Trash Bin (all outside Drag so clicks always work!)
                div()
                    .flex_shrink_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(2.0 * s))
                    .pr(px(4.0 * s))
                    .child(
                        icon_btn(
                            "tb-notes",
                            icons::SIDEBAR_LIST,
                            ic_sz,
                            btn_sz,
                            false,
                            false,
                            tokens,
                            "Notes & Files (Ctrl+P)",
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_palette(PaletteKind::Notes, window, cx);
                        }))
                        .test_support(),
                    )
                    .child(
                        icon_btn(
                            "tb-cmd",
                            icons::COMMAND,
                            ic_sz,
                            btn_sz,
                            false,
                            false,
                            tokens,
                            "Command Palette (Ctrl+K)",
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_palette(PaletteKind::Commands, window, cx);
                        }))
                        .test_support(),
                    )
                    .child(
                        div()
                            .id("tb-bin")
                            .test_support()
                            .h(px(btn_sz))
                            .px(px(5.0 * s))
                            .rounded(px(5.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(3.0 * s))
                            .cursor_pointer()
                            .hover(move |st| st.bg(tokens.ghost_hover))
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(
                                    "Trash Bin (Ctrl+Shift+D)",
                                )
                                .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_palette(PaletteKind::Bin, window, cx);
                            }))
                            .child(zed_icon(icons::TRASH, 14.5 * s, tokens.icon_muted))
                            .when(bin_count > 0, |el| {
                                el.child(
                                    div()
                                        .text_size(px(11.5 * s))
                                        .text_color(tokens.text_muted)
                                        .child(bin_count.to_string()),
                                )
                            }),
                    ),
            )
            .when(!cfg!(target_os = "macos"), |el| {
                el.child(render_window_controls(is_max, ctrl_w, 13.5 * s, tokens, cx))
            })
            .into_any_element()
    }

    /// Seamless tab strip. When `as_title_bar` is true (title bar hidden), hosts the Z logo
    /// menu on the left, native window drag on the empty spacer, and window controls on the right.
    fn render_tab_bar(
        &self,
        win_w: f32,
        s: f32,
        as_title_bar: bool,
        tokens: ZedTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        struct TabRow {
            id: TabId,
            title: String,
            active: bool,
            pinned: bool,
            is_dirty: bool,
            conflict: bool,
            lossy: bool,
            is_file: bool,
            lang: LanguageId,
        }

        let open_tabs: Vec<TabRow> = self
            .open_tabs()
            .into_iter()
            .map(|t| TabRow {
                id: t.meta.id,
                title: t.display_title(cx),
                active: Some(t.meta.id) == self.active_tab_id,
                pinned: t.meta.pinned,
                is_dirty: t.meta.is_dirty,
                conflict: t.conflict,
                lossy: t.meta.decoded_lossy,
                is_file: t.meta.is_file_backed(),
                lang: t.meta.effective_language(),
            })
            .collect();

        let tab_max_w = if win_w < 600.0 { 130.0 } else { 230.0 * s };
        let bar_h = if as_title_bar { 40.0 * s } else { 38.0 * s };
        let entity = cx.entity();
        let entity_menu = entity.clone();
        let entity_overflow = entity.clone();
        let overflow_items: Vec<(TabId, String, bool, LanguageId, bool)> = open_tabs
            .iter()
            .map(|t| (t.id, t.title.clone(), t.active, t.lang, t.is_file))
            .collect();

        let mut bar = div()
            .id("zpad-tab-bar")
            .test_support()
            .w_full()
            .h(px(bar_h))
            .flex_shrink_0()
            .flex()
            .items_stretch()
            .bg(tokens.tab_bar_bg)
            .overflow_hidden();

        if as_title_bar {
            bar = bar.child(
                div()
                    .flex_shrink_0()
                    .h_full()
                    .px(px(6.0 * s))
                    .flex()
                    .items_center()
                    .border_r_1()
                    .border_b_1()
                    .border_color(tokens.border_variant)
                    .child(render_logo_menu_button(
                        entity_menu,
                        30.0 * s,
                        30.0 * s,
                        17.5 * s,
                        tokens,
                    )),
            );
        }

        // Scrollable/shrinking tab strip keeps Z menu, +, overflow, drag spacer, and window controls pinned
        let mut tab_strip = div()
            .id("tab-strip")
            .flex_initial()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .items_stretch()
            .overflow_hidden();

        for (ix, row) in open_tabs.into_iter().enumerate() {
            let id = row.id;
            let active = row.active;
            let pinned = row.pinned;
            let is_file = row.is_file;
            let title_for_drag = SharedString::from(row.title.clone());
            let (icon_svg, icon_tint) = file_icon_spec(row.lang, row.is_file, tokens);
            let icon_color = if active {
                icon_tint
            } else {
                tokens.icon_muted
            };

            let dot_color = if row.conflict {
                Some(tokens.error)
            } else if row.lossy || row.is_dirty {
                Some(tokens.modified)
            } else {
                None
            };

            let entity_select = entity.clone();
            let entity_close = entity.clone();
            let entity_middle = entity.clone();
            let entity_drop = entity.clone();
            let entity_menu = entity.clone();

            let right_border_color = if active {
                tokens.border
            } else {
                tokens.border_variant
            };

            let tab_el = div()
                .id(("tab-item", id.0.as_u128() as u64))
                .h_full()
                .max_w(px(tab_max_w))
                .min_w(px(48.0))
                .flex_shrink(1.0)
                .pl(px(12.0 * s))
                .pr(px(8.0 * s))
                .flex()
                .items_center()
                .gap(px(7.0 * s))
                .cursor_pointer()
                .bg(if active {
                    tokens.editor_bg
                } else {
                    tokens.tab_inactive_bg
                })
                .text_color(if active {
                    tokens.text
                } else {
                    tokens.text_muted
                })
                .border_r_1()
                .border_color(right_border_color)
                .when(active && ix > 0, |el| {
                    el.border_l_1().border_color(tokens.border)
                })
                .when(!active, |el| {
                    el.border_b_1()
                        .border_color(tokens.border)
                        .hover(move |s| {
                            s.bg(tokens.element_hover).text_color(tokens.text)
                        })
                })
                .on_click(move |_, window, cx| {
                    entity_select.update(cx, |ws, cx| ws.select_tab(id, window, cx));
                })
                .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                    cx.stop_propagation();
                    entity_middle.update(cx, |ws, cx| ws.close_tab(id, window, cx));
                })
                .on_drag(
                    TabDrag {
                        index: ix,
                        title: title_for_drag,
                        preset: self.settings.theme_preset,
                    },
                    |drag, _, _, cx| {
                        let title = drag.title.clone();
                        let preset = drag.preset;
                        cx.new(|_| TabDragPreview { title, preset })
                    },
                )
                .drag_over::<TabDrag>(move |style, _, _, _| {
                    style.border_l_2().border_color(tokens.border_focused)
                })
                .on_drop::<TabDrag>(move |drag, _, cx| {
                    let from = drag.index;
                    entity_drop.update(cx, |ws, cx| {
                        ws.reorder_open_tab(from, ix);
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .child(zed_icon(
                            if pinned { icons::PIN } else { icon_svg },
                            if pinned { 12.5 * s } else { 15.0 * s },
                            if pinned {
                                tokens.text_muted
                            } else {
                                icon_color
                            },
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_size(px(13.5 * s))
                        .line_height(px(18.0 * s))
                        .font_weight(if active {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .child(row.title),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(3.0 * s))
                        .when_some(dot_color, |el, c| {
                            el.child(div().size(px(7.0 * s)).mr(px(2.0)).rounded_full().bg(c))
                        })
                        .child(
                            div()
                                .id(("tab-x", id.0.as_u128() as u64))
                                .w(px(22.0 * s))
                                .h(px(22.0 * s))
                                .rounded(px(4.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |st| {
                                    st.bg(tokens.ghost_hover).text_color(tokens.icon)
                                })
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    cx.stop_propagation();
                                    entity_close.update(cx, |ws, cx| {
                                        ws.close_tab(id, window, cx);
                                    });
                                })
                                .child(zed_icon(
                                    icons::CLOSE,
                                    12.5 * s,
                                    if active {
                                        tokens.icon_muted
                                    } else {
                                        tokens.icon_muted.opacity(0.55)
                                    },
                                )),
                        ),
                )
                .context_menu(move |mut menu, _, _| {
                    let e1 = entity_menu.clone();
                    let e2 = entity_menu.clone();
                    let e3 = entity_menu.clone();
                    let e4 = entity_menu.clone();
                    let e5 = entity_menu.clone();
                    let e6 = entity_menu.clone();
                    let e7 = entity_menu.clone();
                    let e8 = entity_menu.clone();

                    menu = menu
                        .item(
                            PopupMenuItem::new(if pinned { "Unpin Tab" } else { "Pin Tab" })
                                .icon(Icon::default().data(icons::PIN))
                                .on_click(move |_, _, cx| {
                                    e1.update(cx, |ws, cx| {
                                        ws.toggle_pin(id);
                                        cx.notify();
                                    });
                                }),
                        )
                        .item(
                            PopupMenuItem::new("Rename & Tags…")
                                .icon(Icon::default().data(icons::EDIT))
                                .on_click(move |_, window, cx| {
                                    e2.update(cx, |ws, cx| {
                                        ws.select_tab(id, window, cx);
                                        ws.open_palette(PaletteKind::RenameMeta, window, cx);
                                    });
                                }),
                        );

                    if is_file {
                        menu = menu
                            .separator()
                            .item(
                                PopupMenuItem::new("Copy Path")
                                    .icon(Icon::default().data(icons::COPY))
                                    .on_click(move |_, _, cx| {
                                        e3.update(cx, |ws, cx| {
                                            ws.copy_tab_path(id, cx);
                                            cx.notify();
                                        });
                                    }),
                            )
                            .item(
                                PopupMenuItem::new("Reveal in Explorer")
                                    .icon(Icon::default().data(icons::FOLDER_OPEN))
                                    .on_click(move |_, _, cx| {
                                        e4.update(cx, |ws, cx| {
                                            ws.reveal_tab_in_explorer(id);
                                            cx.notify();
                                        });
                                    }),
                            );
                    }

                    menu = menu
                        .separator()
                        .item(
                            PopupMenuItem::new("Close")
                                .icon(Icon::default().data(icons::CLOSE))
                                .on_click(move |_, window, cx| {
                                    e5.update(cx, |ws, cx| ws.close_tab(id, window, cx));
                                }),
                        )
                        .item(
                            PopupMenuItem::new("Close Others").on_click(move |_, window, cx| {
                                e6.update(cx, |ws, cx| {
                                    ws.close_other_tabs_except(id, window, cx);
                                });
                            }),
                        )
                        .item(
                            PopupMenuItem::new("Close to the Right").on_click(
                                move |_, window, cx| {
                                    e7.update(cx, |ws, cx| {
                                        ws.close_right_tabs(id, window, cx);
                                    });
                                },
                            ),
                        );

                    if !is_file {
                        menu = menu.separator().item(
                            PopupMenuItem::new("Move to Trash Bin")
                                .icon(Icon::default().data(icons::TRASH))
                                .danger()
                                .on_click(move |_, window, cx| {
                                    e8.update(cx, |ws, cx| {
                                        ws.delete_to_bin(id, window, cx);
                                    });
                                }),
                        );
                    }
                    menu
                });

            tab_strip = tab_strip.child(tab_el);
        }

        // Middle region: shrinking tabs + trailing empty spacer carrying bottom hairline
        bar = bar.child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .flex()
                .items_stretch()
                .overflow_hidden()
                .child(tab_strip)
                .child(
                    div()
                        .id("tab-drag-space")
                        .flex_1()
                        .min_w(px(if as_title_bar { 24.0 } else { 12.0 }))
                        .h_full()
                        .when(as_title_bar, |el| {
                            el.window_control_area(WindowControlArea::Drag)
                        })
                        .border_b_1()
                        .border_color(tokens.border),
                ),
        );

        // Right-aligned tab bar actions (`+` and overflow list)
        bar = bar.child(
            div()
                .flex_shrink_0()
                .h_full()
                .px(px(6.0 * s))
                .flex()
                .items_center()
                .gap(px(2.0 * s))
                .border_b_1()
                .border_color(tokens.border)
                .child(
                    icon_btn(
                        "tab-new",
                        icons::PLUS,
                        15.0 * s,
                        26.0 * s,
                        false,
                        false,
                        tokens,
                        "New Note (Ctrl+N)",
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.new_note(window, cx);
                    }))
                    .test_support(),
                )
                .child(
                    Button::new("tab-overflow")
                        .ghost()
                        .small()
                        .w(px(26.0 * s))
                        .h(px(26.0 * s))
                        .icon(zed_icon(icons::CHEVRON_DOWN, 13.0 * s, tokens.icon_muted))
                        .tooltip("Open Tabs")
                        .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                            for (tid, title, is_active, lang, is_f) in &overflow_items {
                                let (svg, _) = file_icon_spec(*lang, *is_f, tokens);
                                let tid = *tid;
                                let e = entity_overflow.clone();
                                menu = menu.item(
                                    PopupMenuItem::new(title.clone())
                                        .icon(Icon::default().data(svg))
                                        .checked(*is_active)
                                        .on_click(move |_, window, cx| {
                                            e.update(cx, |ws, cx| ws.select_tab(tid, window, cx));
                                        }),
                                );
                            }
                            menu
                        }),
                ),
        );

        if as_title_bar && !cfg!(target_os = "macos") {
            bar = bar.child(
                div()
                    .flex_shrink_0()
                    .h_full()
                    .flex()
                    .items_stretch()
                    .border_b_1()
                    .border_color(tokens.border)
                    .child(render_window_controls(
                        window.is_maximized(),
                        40.0 * s,
                        13.5 * s,
                        tokens,
                        cx,
                    )),
            );
        }

        bar.into_any_element()
    }

    /// Signature Zed pane toolbar / breadcrumb row sitting seamlessly beneath the active tab.
    fn render_toolbar(
        &self,
        win_w: f32,
        s: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let tab = self.active_tab()?;
        let compact = win_w < 600.0;
        let is_file = tab.meta.is_file_backed();
        let lang = tab.meta.effective_language();
        let can_preview = tab.meta.can_preview();
        let is_preview = tab.meta.view_mode == ViewMode::Preview;
        let is_lossy = tab.meta.decoded_lossy;
        let is_dirty = tab.meta.is_dirty;
        let conflict = tab.conflict;
        let title = tab.display_title(cx);
        let tags = tab.meta.tags.clone();

        let parent_dir = tab
            .meta
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(str::to_string);

        let (file_svg, file_tint) = file_icon_spec(lang, is_file, tokens);
        let active_heading = if !compact && lang == LanguageId::Markdown {
            let state = tab.editor.read(cx);
            let cursor_line = state.cursor_position().line as usize;
            let text = state.value();
            current_markdown_heading(text.as_ref(), cursor_line)
        } else {
            None
        };
        let entity_menu = cx.entity();
        let tab_id = tab.meta.id;
        let is_pinned = tab.meta.pinned;

        let tb_btn = 28.0 * s;
        let tb_ic = 15.5 * s;

        Some(
            div()
                .id("zpad-toolbar")
                .w_full()
                .h(px(34.0 * s))
                .flex_shrink_0()
                .px(px(12.0 * s))
                .bg(tokens.toolbar_bg)
                .border_b_1()
                .border_color(tokens.border_variant)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0 * s))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0 * s))
                        .child(zed_icon(file_svg, 15.0 * s, file_tint))
                        .when_some(
                            if compact {
                                None
                            } else {
                                Some(parent_dir.unwrap_or_else(|| "notes".to_string()))
                            },
                            |el, seg| {
                                el.child(
                                    div()
                                        .id("bc-scope")
                                        .px(px(4.0))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .text_size(px(13.0 * s))
                                        .text_color(tokens.text_muted)
                                        .hover(move |st| {
                                            st.bg(tokens.ghost_hover).text_color(tokens.text)
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.open_palette(PaletteKind::Notes, window, cx);
                                        }))
                                        .child(seg),
                                )
                                .child(zed_icon(icons::CHEVRON_RIGHT, 12.0 * s, tokens.text_placeholder))
                            },
                        )
                        .child(
                            div()
                                .id("bc-title")
                                .flex_shrink_0()
                                .max_w(px(280.0 * s))
                                .px(px(4.0))
                                .rounded(px(4.0))
                                .truncate()
                                .cursor_pointer()
                                .text_size(px(13.0 * s))
                                .text_color(tokens.text)
                                .hover(move |st| st.bg(tokens.ghost_hover))
                                .tooltip(|window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(
                                        "Rename & Tags (F2)",
                                    )
                                    .build(window, cx)
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_palette(PaletteKind::RenameMeta, window, cx);
                                }))
                                .child(title),
                        )
                        .when_some(active_heading, |el, h| {
                            el.child(zed_icon(icons::CHEVRON_RIGHT, 12.0 * s, tokens.text_placeholder))
                                .child(
                                    div()
                                        .min_w(px(0.0))
                                        .truncate()
                                        .text_size(px(13.0 * s))
                                        .text_color(tokens.text_accent)
                                        .child(h),
                                )
                        })
                        .when(!compact && !tags.is_empty(), |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .ml(px(6.0))
                                    .children(tags.into_iter().take(3).map(|tag| {
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.5))
                                            .rounded(px(4.0))
                                            .bg(tokens.element_hover)
                                            .text_size(px(11.5 * s))
                                            .text_color(tokens.text_muted)
                                            .child(format!("#{tag}"))
                                    })),
                            )
                        })
                        .when(conflict, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .ml(px(5.0))
                                    .text_size(px(12.0 * s))
                                    .text_color(tokens.error)
                                    .child("· conflict"),
                            )
                        })
                        .when(!conflict && is_lossy, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .ml(px(5.0))
                                    .text_size(px(12.0 * s))
                                    .text_color(tokens.warning)
                                    .child("· read-only"),
                            )
                        })
                        .when(!conflict && !is_lossy && is_dirty, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .ml(px(5.0))
                                    .text_size(px(12.0 * s))
                                    .text_color(tokens.modified)
                                    .child("· modified"),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(3.0 * s))
                        .when(can_preview, |el| {
                            el.child(
                                icon_btn(
                                    "vm-preview",
                                    if is_preview {
                                        icons::FILE_CODE
                                    } else {
                                        icons::EYE
                                    },
                                    tb_ic,
                                    tb_btn,
                                    is_preview,
                                    true,
                                    tokens,
                                    if is_preview {
                                        "Show Source (Ctrl+M)"
                                    } else {
                                        "Markdown Preview (Ctrl+M)"
                                    },
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_preview(window, cx);
                                }))
                                .test_support(),
                            )
                        })
                        .child(
                            icon_btn(
                                "tb-find",
                                icons::SEARCH,
                                tb_ic,
                                tb_btn,
                                self.find_open,
                                false,
                                tokens,
                                "Find in File (Ctrl+F)",
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.find_open {
                                    this.close_find_bar(window, cx);
                                } else {
                                    this.open_find_bar(false, window, cx);
                                }
                            }))
                            .test_support(),
                        )
                        .when(!compact, |el| {
                            el.child(
                                icon_btn(
                                    "tb-wrap",
                                    icons::WRAP_TEXT,
                                    tb_ic,
                                    tb_btn,
                                    self.settings.soft_wrap,
                                    false,
                                    tokens,
                                    "Toggle Soft Wrap",
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply_editor_setting("wrap", window, cx);
                                }))
                                .test_support(),
                            )
                            .child(
                                icon_btn(
                                    "tb-lines",
                                    icons::HASH,
                                    14.5 * s,
                                    tb_btn,
                                    self.settings.line_numbers,
                                    false,
                                    tokens,
                                    "Toggle Line Numbers",
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply_editor_setting("numbers", window, cx);
                                }))
                                .test_support(),
                            )
                        })
                        .child(
                            Button::new("tb-note-menu")
                                .ghost()
                                .small()
                                .w(px(tb_btn))
                                .h(px(tb_btn))
                                .icon(zed_icon(icons::MORE, tb_ic, tokens.icon_muted))
                                .tooltip("Item Actions")
                                .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                                    let e1 = entity_menu.clone();
                                    let e2 = entity_menu.clone();
                                    let e3 = entity_menu.clone();
                                    let e4 = entity_menu.clone();
                                    let e5 = entity_menu.clone();
                                    menu = menu
                                        .item(
                                            PopupMenuItem::new("Rename & Tags…")
                                                .icon(Icon::default().data(icons::EDIT))
                                                .on_click(move |_, window, cx| {
                                                    e1.update(cx, |ws, cx| {
                                                        ws.open_palette(
                                                            PaletteKind::RenameMeta,
                                                            window,
                                                            cx,
                                                        );
                                                    });
                                                }),
                                        )
                                        .item(
                                            PopupMenuItem::new(if is_pinned {
                                                "Unpin Tab"
                                            } else {
                                                "Pin Tab"
                                            })
                                            .icon(Icon::default().data(icons::PIN))
                                            .on_click(move |_, _, cx| {
                                                e2.update(cx, |ws, cx| {
                                                    ws.toggle_pin(tab_id);
                                                    cx.notify();
                                                });
                                            }),
                                        )
                                        .separator()
                                        .item(
                                            PopupMenuItem::new("Save")
                                                .icon(Icon::default().data(icons::SAVE))
                                                .action(Box::new(SaveFile)),
                                        )
                                        .item(
                                            PopupMenuItem::new("Save As…")
                                                .icon(Icon::default().data(icons::COPY))
                                                .action(Box::new(SaveFileAs)),
                                        );
                                    if is_file {
                                        menu = menu
                                            .separator()
                                            .item(
                                                PopupMenuItem::new("Copy Path")
                                                    .icon(Icon::default().data(icons::COPY))
                                                    .on_click(move |_, _, cx| {
                                                        e3.update(cx, |ws, cx| {
                                                            ws.copy_tab_path(tab_id, cx);
                                                            cx.notify();
                                                        });
                                                    }),
                                            )
                                            .item(
                                                PopupMenuItem::new("Reveal in Explorer")
                                                    .icon(Icon::default().data(icons::FOLDER_OPEN))
                                                    .on_click(move |_, _, cx| {
                                                        e4.update(cx, |ws, cx| {
                                                            ws.reveal_tab_in_explorer(tab_id);
                                                            cx.notify();
                                                        });
                                                    }),
                                            );
                                    } else {
                                        menu = menu.separator().item(
                                            PopupMenuItem::new("Move to Trash Bin")
                                                .icon(Icon::default().data(icons::TRASH))
                                                .danger()
                                                .on_click(move |_, window, cx| {
                                                    e5.update(cx, |ws, cx| {
                                                        ws.delete_to_bin(tab_id, window, cx);
                                                    });
                                                }),
                                        );
                                    }
                                    menu
                                }),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Custom 1:1 Zed Find & Replace Bar matching Zed's native buffer search layout:
    /// Row 1: bordered `Search...` input with inline `Aa` / `wd` / `.*` toggles, replace toggle, `<` `>`, `0/0`, and `×`.
    /// Row 2 (when open): matching bordered `Replace with...` input with icon-only Replace Next / Replace All buttons.
    fn render_find_bar(
        &self,
        s: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !self.find_open {
            return None;
        }
        let (current, total, invalid) = self.find_stats(cx);
        let has_query = !self.find_input.read(cx).value().is_empty();
        let count_text = if invalid {
            "!".to_string()
        } else {
            format!("{current}/{total}")
        };
        let count_color = if invalid || (has_query && total == 0) {
            tokens.error
        } else {
            tokens.text_muted
        };
        let mono_font = SharedString::from(self.settings.mono_font_family.clone());
        let search_border = if !self.find_focus_replace {
            if invalid {
                tokens.error
            } else {
                tokens.border_focused
            }
        } else {
            tokens.border
        };
        let replace_border = if self.find_focus_replace {
            tokens.border_focused
        } else {
            tokens.border
        };

        let f_btn = 28.0 * s;
        let f_ic = 15.5 * s;
        let inline_opt = |id: &'static str,
                          svg: &'static [u8],
                          size_px: f32,
                          active: bool,
                          tooltip: &'static str| {
            div()
                .id(id)
                .w(px(24.0 * s))
                .h(px(24.0 * s))
                .flex_shrink_0()
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(active, |el| el.bg(tokens.accent_wash))
                .hover(move |st| st.bg(tokens.ghost_hover))
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tooltip).build(window, cx)
                })
                .child(zed_icon(
                    svg,
                    size_px,
                    if active {
                        tokens.icon_accent
                    } else {
                        tokens.icon_muted
                    },
                ))
        };

        Some(
            div()
                .id("zpad-find-bar")
                .test_support()
                .w_full()
                .flex_shrink_0()
                .px(px(12.0 * s))
                .py(px(8.0 * s))
                .bg(tokens.toolbar_bg)
                .border_b_1()
                .border_color(tokens.border_variant)
                .flex()
                .flex_col()
                .gap(px(6.0 * s))
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "escape" => {
                            cx.stop_propagation();
                            this.close_find_bar(window, cx);
                        }
                        "tab" if this.find_replace_open => {
                            cx.stop_propagation();
                            this.toggle_find_field_focus(window, cx);
                        }
                        _ => {}
                    }
                }))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .max_w(px(620.0 * s))
                                .h(px(34.0 * s))
                                .px(px(10.0 * s))
                                .rounded(px(6.0))
                                .bg(tokens.editor_bg)
                                .border_1()
                                .border_color(search_border)
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.find_focus_replace = false;
                                        this.find_input
                                            .update(cx, |inp, cx| inp.focus(window, cx));
                                    }),
                                )
                                .child(
                                    div().flex_1().min_w(px(0.0)).child(
                                        Input::new(&self.find_input)
                                            .appearance(false)
                                            .bordered(false)
                                            .focus_bordered(false),
                                    ),
                                )
                                .child(
                                    inline_opt(
                                        "find-case",
                                        icons::CASE_SENSITIVE,
                                        15.5 * s,
                                        self.find_case_sensitive,
                                        "Match Case",
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.find_case_sensitive = !this.find_case_sensitive;
                                        this.sync_active_find_query(cx);
                                        cx.notify();
                                    }))
                                    .test_support(),
                                )
                                .child(
                                    inline_opt(
                                        "find-word",
                                        icons::WHOLE_WORD,
                                        15.5 * s,
                                        self.find_whole_word,
                                        "Whole Word",
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.find_whole_word = !this.find_whole_word;
                                        this.sync_active_find_query(cx);
                                        cx.notify();
                                    }))
                                    .test_support(),
                                )
                                .child(
                                    inline_opt(
                                        "find-regex",
                                        icons::REGEX,
                                        15.5 * s,
                                        self.find_regex,
                                        "Regular Expression",
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.find_regex = !this.find_regex;
                                        this.sync_active_find_query(cx);
                                        cx.notify();
                                    }))
                                    .test_support(),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(3.0 * s))
                                .child(
                                    icon_btn(
                                        "find-replace-toggle",
                                        icons::REPLACE,
                                        f_ic,
                                        f_btn,
                                        self.find_replace_open,
                                        true,
                                        tokens,
                                        "Toggle Replace (Ctrl+H)",
                                    )
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_find_replace_row(window, cx);
                                    }))
                                    .test_support(),
                                )
                                .child(
                                    div()
                                        .w(px(1.0))
                                        .h(px(18.0 * s))
                                        .mx(px(4.0))
                                        .bg(tokens.border_variant),
                                )
                                .child(
                                    icon_btn(
                                        "find-prev",
                                        icons::CHEVRON_LEFT,
                                        f_ic,
                                        f_btn,
                                        false,
                                        false,
                                        tokens,
                                        "Previous Match (Shift+Enter)",
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.find_prev(cx);
                                    }))
                                    .test_support(),
                                )
                                .child(
                                    icon_btn(
                                        "find-next",
                                        icons::CHEVRON_RIGHT,
                                        f_ic,
                                        f_btn,
                                        false,
                                        false,
                                        tokens,
                                        "Next Match (Enter)",
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.find_next(cx);
                                    }))
                                    .test_support(),
                                )
                                .child(
                                    div()
                                        .min_w(px(42.0 * s))
                                        .pl(px(4.0))
                                        .font_family(mono_font)
                                        .text_size(px(12.5 * s))
                                        .text_color(count_color)
                                        .child(count_text),
                                ),
                        )
                        .child(div().flex_1())
                        .child(
                            icon_btn(
                                "find-close",
                                icons::CLOSE,
                                15.0 * s,
                                f_btn,
                                false,
                                false,
                                tokens,
                                "Close Find Bar (Esc)",
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_find_bar(window, cx);
                            }))
                            .test_support(),
                        ),
                )
                .when(self.find_replace_open, |el| {
                    el.child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(px(8.0 * s))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(180.0))
                                    .max_w(px(620.0 * s))
                                    .h(px(34.0 * s))
                                    .px(px(10.0 * s))
                                    .rounded(px(6.0))
                                    .bg(tokens.editor_bg)
                                    .border_1()
                                    .border_color(replace_border)
                                    .flex()
                                    .items_center()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            this.find_focus_replace = true;
                                            this.replace_input
                                                .update(cx, |inp, cx| inp.focus(window, cx));
                                        }),
                                    )
                                    .child(
                                        div().flex_1().min_w(px(0.0)).child(
                                            Input::new(&self.replace_input)
                                                .appearance(false)
                                                .bordered(false)
                                                .focus_bordered(false),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(3.0 * s))
                                    .child(
                                        icon_btn(
                                            "find-replace-next",
                                            icons::REPLACE_NEXT,
                                            f_ic,
                                            f_btn,
                                            false,
                                            false,
                                            tokens,
                                            "Replace Next (Enter)",
                                        )
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.replace_current_match(window, cx);
                                        }))
                                        .test_support(),
                                    )
                                    .child(
                                        icon_btn(
                                            "find-replace-all",
                                            icons::REPLACE_ALL,
                                            f_ic,
                                            f_btn,
                                            false,
                                            false,
                                            tokens,
                                            "Replace All",
                                        )
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.replace_all_matches(window, cx);
                                        }))
                                        .test_support(),
                                    ),
                            )
                            .child(div().flex_1()),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_banners(
        &self,
        s: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let tab = self.active_tab()?;

        if tab.conflict {
            return Some(
                div()
                    .px(px(14.0 * s))
                    .py(px(8.0 * s))
                    .bg(tokens.error_bg)
                    .border_b_1()
                    .border_color(tokens.error_border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .min_w(px(0.0))
                            .child(zed_icon(icons::ALERT, 13.5, tokens.error))
                            .child(
                                div()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(tokens.text)
                                    .child("File modified on disk with unsaved local edits."),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                Button::new("bn-reload")
                                    .outline()
                                    .xsmall()
                                    .label("Reload")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.reload_active_from_disk(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("bn-save-as")
                                    .outline()
                                    .xsmall()
                                    .label("Save As")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_active_as(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("bn-keep")
                                    .primary()
                                    .xsmall()
                                    .label("Keep Mine")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(t) = this.active_tab_mut() {
                                            t.conflict = false;
                                            t.stale = false;
                                            if let Some(p) = t.meta.file_path.clone() {
                                                t.meta.synced_mtime =
                                                    zpad_storage::file_mtime_ms(&p);
                                            }
                                        }
                                        this.save_active(window, cx);
                                    })),
                            ),
                    )
                    .into_any_element(),
            );
        }

        if tab.meta.decoded_lossy {
            return Some(
                div()
                    .px(px(12.0))
                    .py(px(6.0))
                    .bg(tokens.warning_bg)
                    .border_b_1()
                    .border_color(tokens.warning_border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .min_w(px(0.0))
                            .child(zed_icon(icons::INFO, 13.5, tokens.warning))
                            .child(
                                div()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(tokens.text)
                                    .child("Read-only: lossy byte decoding detected. Use Save As to re-encode."),
                            ),
                    )
                    .child(
                        div().flex_shrink_0().child(
                            Button::new("bn-lossy-save-as")
                                .primary()
                                .xsmall()
                                .label("Save As…")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.save_active_as(window, cx);
                                })),
                        ),
                    )
                    .into_any_element(),
            );
        }

        None
    }

    fn render_main_area(
        &self,
        win_w: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(tab) = self.active_tab() else {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .bg(tokens.editor_bg)
                .child(zed_icon(icons::ZPAD_MARK, 32.0, tokens.border))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(tokens.text_muted)
                        .child("No open item"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .pt(px(4.0))
                        .child(
                            div()
                                .id("empty-new")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .text_color(tokens.text_accent)
                                .hover(move |s| s.bg(tokens.ghost_hover))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.new_note(window, cx);
                                }))
                                .child("New Note  Ctrl+N"),
                        )
                        .child(
                            div()
                                .id("empty-open")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .text_color(tokens.text_muted)
                                .hover(move |s| s.bg(tokens.ghost_hover).text_color(tokens.text))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_file_dialog(window, cx);
                                }))
                                .child("Open File  Ctrl+O"),
                        ),
                )
                .into_any_element();
        };

        if tab.meta.view_mode == ViewMode::Preview && tab.meta.can_preview() {
            let tab_id = tab.meta.id;
            let markdown = tab.editor.read(cx).value();
            let entity = cx.entity();
            let horizontal_pad = if win_w > 980.0 {
                ((win_w - 760.0) * 0.5).max(40.0)
            } else if win_w > 640.0 {
                36.0
            } else {
                20.0
            };

            let mut code_block = StyleRefinement::default()
                .bg(tokens.code_block_bg)
                .border_1()
                .border_color(tokens.border_variant)
                .rounded(px(6.0))
                .px(px(14.0))
                .py(px(12.0));
            code_block.overflow.x = Some(gpui_kit::Overflow::Scroll);

            let mut table = StyleRefinement::default()
                .border_1()
                .border_color(tokens.border_variant)
                .rounded(px(4.0));
            table.overflow.x = Some(gpui_kit::Overflow::Scroll);

            let table_head = StyleRefinement::default()
                .bg(tokens.elevated_surface_bg)
                .text_color(tokens.text_muted);

            let tv_style = TextViewStyle {
                paragraph_gap: rems(0.75),
                heading_base_font_size: px(14.0),
                heading_font_size: Some(Arc::new(|level, _| match level {
                    1 => px(26.0),
                    2 => px(20.0),
                    3 => px(16.0),
                    4 => px(14.5),
                    5 => px(13.5),
                    _ => px(12.5),
                })),
                highlight_theme: cx.theme().highlight_theme.clone(),
                code_block,
                table,
                table_head,
                table_cell: StyleRefinement::default(),
                inline_code: HighlightStyle {
                    background_color: Some(tokens.inline_code_bg),
                    color: Some(tokens.text),
                    ..Default::default()
                },
                is_dark: tokens.is_dark,
            };

            return div()
                .id(("md-preview", tab_id.0.as_u128() as u64))
                .size_full()
                .bg(tokens.editor_bg)
                .child(
                    TextView::markdown(("md-view", tab_id.0.as_u128() as u64), markdown)
                        .size_full()
                        .selectable(true)
                        .scrollable(true)
                        .style(tv_style)
                        .px(px(horizontal_pad))
                        .py(px(28.0))
                        .on_task_toggle(move |ev, window, cx| {
                            let marker = ev.marker_range();
                            let checked = ev.checked();
                            entity.update(cx, |ws, cx| {
                                ws.toggle_preview_task(tab_id, marker, checked, window, cx);
                            });
                        }),
                )
                .into_any_element();
        }

        let gutter = GutterStyle::default()
            .with_gap(px(16.0))
            .with_line_number_color(tokens.line_number)
            .with_active_line_number_color(tokens.active_line_number)
            .with_line_number_font_size(px((self.settings.font_size - 1.0).max(10.0)));

        div()
            .size_full()
            .bg(tokens.editor_bg)
            .pt(px(4.0))
            .child(
                Editor::new(&tab.editor)
                    .gutter_style(gutter)
                    .w_full()
                    .h_full()
                    .appearance(false)
                    .bordered(false)
                    .text_size(px(self.settings.font_size))
                    .font_family(SharedString::from(self.settings.mono_font_family.clone()))
                    .readonly(tab.meta.decoded_lossy),
            )
            .into_any_element()
    }

    /// Redesigned VS Code / Zed hybrid StatusBar:
    /// Comfortable `30px * s` height, crisp `12.5px * s` labels, `14–15px * s` icons.
    /// Left: Workspace actions (Notes, Trash Bin, Commands) + save state + flash text.
    /// Right: Zoom badge (if modified), `Ln X, Col Y`, words, encoding, EOL, mode, wrap, `{icon} Language`, `{icon} Theme`.
    fn render_status_bar(
        &self,
        win_w: f32,
        s: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let compact = win_w < 700.0;
        let show_words = win_w >= 820.0;
        let show_wrap = win_w >= 920.0;

        let (
            cursor_text,
            words_text,
            mode_label,
            can_preview,
            lang_id,
            lang_label,
            enc_label,
            eol_label,
            is_lossy,
            is_file,
            is_dirty,
            conflict,
        ) = if let Some(tab) = self.active_tab() {
            let state = tab.editor.read(cx);
            let pos = state.cursor_position();
            let val = state.value();
            let wc = val.split_whitespace().count();
            let words_text = if wc == 1 {
                "1 word".to_string()
            } else {
                format!("{} words", format_number_commas(wc))
            };
            let lang = tab.meta.effective_language();
            (
                format!("Ln {}, Col {}", pos.line + 1, pos.character + 1),
                words_text,
                tab.meta.view_mode.label(),
                tab.meta.can_preview(),
                lang,
                lang.display_name(),
                tab.meta
                    .file_encoding
                    .unwrap_or(FileEncoding::Utf8)
                    .display_label(),
                tab.meta.file_eol.unwrap_or(FileEol::Lf).display_label(),
                tab.meta.decoded_lossy,
                tab.meta.is_file_backed(),
                tab.meta.is_dirty,
                tab.conflict,
            )
        } else {
            (
                "Ln 1, Col 1".to_string(),
                "0 words".to_string(),
                "Raw",
                false,
                LanguageId::PlainText,
                "Plain Text",
                "UTF-8",
                "LF",
                false,
                false,
                false,
                false,
            )
        };

        let (dot_color, status_text, status_color) = if conflict {
            (tokens.error, "Conflict", tokens.error)
        } else if is_lossy {
            (tokens.warning, "Read-only", tokens.warning)
        } else if is_dirty {
            (tokens.modified, "Modified", tokens.modified)
        } else if is_file {
            (tokens.created, "Saved", tokens.text_muted)
        } else {
            (tokens.text_placeholder, "Local", tokens.text_muted)
        };

        let status_msg = self.status_flash.clone().unwrap_or_default();
        let default_font_size = zpad_core::Settings::default().font_size;
        let show_zoom = (self.settings.font_size - default_font_size).abs() > 0.1;
        let default_ui_size = zpad_core::Settings::default().ui_font_size;
        let show_ui_zoom = (self.settings.ui_font_size - default_ui_size).abs() > 0.1;
        let (lang_svg, _) = file_icon_spec(lang_id, true, tokens);
        let item_h = 22.0 * s;
        let text_sz = 12.5 * s;

        let sb_item = |id: &'static str, label: String, color: gpui_kit::Hsla| {
            div()
                .id(id)
                .h(px(item_h))
                .px(px(7.0 * s))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .gap(px(5.0 * s))
                .cursor_pointer()
                .text_size(px(text_sz))
                .line_height(px(16.0 * s))
                .text_color(color)
                .hover(move |st| st.bg(tokens.ghost_hover).text_color(tokens.text))
                .child(label)
        };

        let sep = || {
            div()
                .w(px(1.0))
                .h(px(14.0 * s))
                .mx(px(4.0 * s))
                .bg(tokens.border)
        };

        div()
            .id("zpad-status-bar")
            .h(px(28.0 * s))
            .w_full()
            .flex_shrink_0()
            .px(px(10.0 * s))
            .bg(tokens.status_bar_bg)
            .border_t_1()
            .border_color(tokens.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0 * s))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0 * s))
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(6.0 * s))
                            .px(px(2.0 * s))
                            .child(div().size(px(7.0 * s)).rounded_full().bg(dot_color))
                            .child(
                                div()
                                    .text_size(px(text_sz))
                                    .line_height(px(16.0 * s))
                                    .text_color(status_color)
                                    .child(status_text),
                            ),
                    )
                    .when(!status_msg.is_empty(), |el| {
                        el.child(
                            div()
                                .min_w(px(0.0))
                                .ml(px(8.0 * s))
                                .truncate()
                                .text_size(px(text_sz))
                                .line_height(px(16.0 * s))
                                .text_color(tokens.text)
                                .child(status_msg),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(2.0 * s))
                    .when(show_ui_zoom && !compact, |el| {
                        el.child(
                            sb_item(
                                "sb-ui-zoom",
                                format!("UI {:.0}px", self.settings.ui_font_size),
                                tokens.text_accent,
                            )
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(
                                    "Reset UI Size (Ctrl+Shift+0)",
                                )
                                .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.adjust_ui_zoom(0.0, true, cx);
                            }))
                            .test_support(),
                        )
                    })
                    .when(show_zoom && !compact, |el| {
                        el.child(
                            sb_item(
                                "sb-zoom",
                                format!("{:.1}px", self.settings.font_size),
                                tokens.text_accent,
                            )
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(
                                    "Reset Editor Zoom (Ctrl+0)",
                                )
                                .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.adjust_zoom(0.0, true, cx);
                            })),
                        )
                    })
                    .child(
                        div()
                            .id("sb-cursor")
                            .h(px(item_h))
                            .px(px(7.0 * s))
                            .rounded(px(4.0))
                            .flex()
                            .items_center()
                            .text_size(px(text_sz))
                            .line_height(px(16.0 * s))
                            .text_color(tokens.text_muted)
                            .child(cursor_text),
                    )
                    .when(show_words, |el| {
                        el.child(
                            div()
                                .px(px(6.0 * s))
                                .text_size(px(text_sz))
                                .line_height(px(16.0 * s))
                                .text_color(tokens.text_muted)
                                .child(words_text),
                        )
                    })
                    .when(!compact, |el| el.child(sep()))
                    .when(is_file && !is_lossy, |el| {
                        el.child(
                            sb_item("sb-enc", enc_label.to_string(), tokens.text_muted)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_palette(PaletteKind::Encodings, window, cx);
                                }))
                                .test_support(),
                        )
                        .child(
                            sb_item("sb-eol", eol_label.to_string(), tokens.text_muted)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_palette(PaletteKind::Eols, window, cx);
                                }))
                                .test_support(),
                        )
                    })
                    .when(can_preview, |el| {
                        el.child(
                            div()
                                .id("sb-mode")
                                .test_support()
                                .h(px(item_h))
                                .px(px(7.0 * s))
                                .rounded(px(4.0))
                                .flex()
                                .items_center()
                                .gap(px(5.0 * s))
                                .cursor_pointer()
                                .text_size(px(text_sz))
                                .text_color(if mode_label == "Preview" {
                                    tokens.text_accent
                                } else {
                                    tokens.text_muted
                                })
                                .hover(move |st| st.bg(tokens.ghost_hover).text_color(tokens.text))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_preview(window, cx);
                                }))
                                .child(zed_icon(
                                    if mode_label == "Preview" {
                                        icons::EYE
                                    } else {
                                        icons::FILE_CODE
                                    },
                                    13.0 * s,
                                    if mode_label == "Preview" {
                                        tokens.icon_accent
                                    } else {
                                        tokens.icon_muted
                                    },
                                ))
                                .child(mode_label),
                        )
                    })
                    .when(show_wrap, |el| {
                        el.child(
                            sb_item(
                                "sb-wrap",
                                if self.settings.soft_wrap {
                                    "Wrap".to_string()
                                } else {
                                    "No wrap".to_string()
                                },
                                tokens.text_muted,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.apply_editor_setting("wrap", window, cx);
                            }))
                            .test_support(),
                        )
                    })
                    .child(
                        div()
                            .id("sb-lang")
                            .test_support()
                            .h(px(item_h))
                            .px(px(7.0 * s))
                            .rounded(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(5.0 * s))
                            .cursor_pointer()
                            .text_size(px(text_sz))
                            .text_color(tokens.text_muted)
                            .hover(move |st| st.bg(tokens.ghost_hover).text_color(tokens.text))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_palette(PaletteKind::Languages, window, cx);
                            }))
                            .child(zed_icon(lang_svg, 13.0 * s, tokens.icon_muted))
                            .child(lang_label),
                    ),
            )
            .into_any_element()
    }

    /// Authentic 1:1 Zed floating command palette / file finder / pickers:
    /// - Minimal dim backdrop so editor context stays visible
    /// - `elevated_surface_bg` + crisp 1px `border` + subtle elevation shadow
    /// - Tight single-line rows (`30px`) with flat `element_selected` highlight (no bordered cards)
    /// - Clean lowercase keybinding hints aligned right
    fn render_palette_overlay(
        &self,
        s: f32,
        tokens: ZedTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let kind = self.palette?;
        let mono_font = SharedString::from(self.settings.mono_font_family.clone());

        if kind == PaletteKind::RenameMeta {
            let live_tags: Vec<String> = self
                .rename_tags_input
                .read(cx)
                .value()
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            let has_tags = !live_tags.is_empty();
            let note_kind = if self.active_tab().is_some_and(|t| t.meta.is_file_backed()) {
                "Display title and tags for file tab"
            } else {
                "Title and tags for internal note"
            };

            return Some(
                div()
                    .absolute()
                    .inset_0()
                    .bg(tokens.overlay_bg)
                    .flex()
                    .items_start()
                    .justify_center()
                    .pt(px(84.0))
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                        this.palette = None;
                        this.focus_active_editor(window, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id("rename-modal")
                            .test_support()
                            .w(px(480.0 * s))
                            .max_w(relative(0.92))
                            .rounded(px(8.0))
                            .bg(tokens.elevated_surface_bg)
                            .border_1()
                            .border_color(tokens.border)
                            .shadow_lg()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .capture_key_down(cx.listener(
                                |this, event: &KeyDownEvent, window, cx| {
                                    match event.keystroke.key.as_str() {
                                        "tab" => {
                                            cx.stop_propagation();
                                            this.toggle_rename_field_focus(window, cx);
                                        }
                                        "escape" => {
                                            cx.stop_propagation();
                                            this.palette = None;
                                            this.focus_active_editor(window, cx);
                                            cx.notify();
                                        }
                                        _ => {}
                                    }
                                },
                            ))
                            .child(
                                div()
                                    .px(px(14.0))
                                    .py(px(10.0))
                                    .border_b_1()
                                    .border_color(tokens.border_variant)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(1.0))
                                            .child(
                                                div()
                                                    .text_size(px(13.0))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(tokens.text)
                                                    .child("Rename & Tags"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(tokens.text_muted)
                                                    .child(note_kind),
                                            ),
                                    )
                                    .child(
                                        icon_btn(
                                            "rm-close",
                                            icons::CLOSE,
                                            15.0 * s,
                                            26.0 * s,
                                            false,
                                            false,
                                            tokens,
                                            "Close (Esc)",
                                        )
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.palette = None;
                                            this.focus_active_editor(window, cx);
                                            cx.notify();
                                        })),
                                    ),
                            )
                            .child(
                                div()
                                    .p(px(14.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(tokens.text_muted)
                                                    .child("Title"),
                                            )
                                            .child(Input::new(&self.rename_title_input)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(tokens.text_muted)
                                                    .child("Tags"),
                                            )
                                            .child(Input::new(&self.rename_tags_input))
                                            .when(has_tags, |el| {
                                                el.child(
                                                    div()
                                                        .flex()
                                                        .flex_wrap()
                                                        .gap(px(4.0))
                                                        .pt(px(2.0))
                                                        .children(live_tags.into_iter().map(
                                                            |tag| {
                                                                div()
                                                                    .px(px(6.0))
                                                                    .py(px(1.5))
                                                                    .rounded(px(3.0))
                                                                    .bg(tokens.element_hover)
                                                                    .text_size(px(11.0))
                                                                    .text_color(tokens.text_muted)
                                                                    .child(format!("#{tag}"))
                                                            },
                                                        )),
                                                )
                                            })
                                            .when(!has_tags, |el| {
                                                el.child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(tokens.text_placeholder)
                                                        .child("Comma-separated tags (e.g. work, notes)"),
                                                )
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(14.0))
                                    .py(px(9.0))
                                    .border_t_1()
                                    .border_color(tokens.border_variant)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .font_family(mono_font)
                                            .text_size(px(11.0))
                                            .text_color(tokens.text_placeholder)
                                            .child("tab switch  ·  enter save"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                Button::new("rm-cancel")
                                                    .outline()
                                                    .small()
                                                    .border_1()
                                                    .border_color(tokens.border)
                                                    .label("Cancel")
                                                    .on_click(cx.listener(
                                                        |this, _, window, cx| {
                                                            this.palette = None;
                                                            this.focus_active_editor(window, cx);
                                                            cx.notify();
                                                        },
                                                    )),
                                            )
                                            .child(
                                                Button::new("rm-save")
                                                    .primary()
                                                    .small()
                                                    .label("Save")
                                                    .on_click(cx.listener(
                                                        |this, _, window, cx| {
                                                            this.apply_rename_meta(window, cx);
                                                        },
                                                    )),
                                            ),
                                    ),
                            ),
                    )
                    .into_any_element(),
            );
        }

        let items = self.filtered_palette_items(cx);
        let selected = self.palette_selected.min(items.len().saturating_sub(1));
        let (heading, prefix_glyph) = match kind {
            PaletteKind::Notes => ("Notes & Open Files", icons::FILE_NOTE),
            PaletteKind::Commands => ("Command Palette", icons::COMMAND),
            PaletteKind::Recent => ("Recent Files", icons::FOLDER),
            PaletteKind::Bin => ("Trash Bin · 3-day recovery", icons::TRASH),
            PaletteKind::Languages => ("Select Language", icons::FILE_CODE),
            PaletteKind::Encodings => ("Select Encoding", icons::INFO),
            PaletteKind::Eols => ("Select Line Ending", icons::REFRESH),
            PaletteKind::Themes => ("Theme Selector", icons::SETTINGS),
            PaletteKind::RenameMeta => ("Rename & Tags", icons::EDIT),
        };
        let count_label = if items.len() == 1 {
            "1 item".to_string()
        } else {
            format!("{} items", items.len())
        };

        let mut list = div()
            .id("palette-list")
            .test_support()
            .track_scroll(&self.palette_scroll)
            .max_h(px(400.0 * s))
            .overflow_y_scroll()
            .p(px(5.0 * s))
            .flex()
            .flex_col()
            .gap(px(1.0));

        if items.is_empty() {
            list = list.child(
                div()
                    .px(px(14.0))
                    .py(px(22.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.5))
                    .text_color(tokens.text_muted)
                    .child("No matches found"),
            );
        } else {
            for (idx, item) in items.into_iter().enumerate() {
                let is_sel = idx == selected;
                let item_id = item.id.clone();

                let (svg_bytes, svg_color) = if let Some(lang) = item.language
                    && matches!(kind, PaletteKind::Notes | PaletteKind::Recent)
                {
                    let is_file = matches!(item.icon, PaletteIcon::File);
                    let (s, tint) = file_icon_spec(lang, is_file, tokens);
                    (s, if is_sel || item.active { tint } else { tokens.icon_muted })
                } else {
                    (
                        palette_icon_svg(item.icon),
                        if item.active {
                            tokens.icon_accent
                        } else if is_sel {
                            tokens.icon
                        } else {
                            tokens.icon_muted
                        },
                    )
                };

                list = list.child(
                    div()
                        .id(("pal-item", idx))
                        .h(px(34.0 * s))
                        .px(px(10.0 * s))
                        .rounded(px(5.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0 * s))
                        .cursor_pointer()
                        .bg(if is_sel {
                            tokens.element_selected
                        } else {
                            transparent_black()
                        })
                        .hover(move |st| {
                            if !is_sel {
                                st.bg(tokens.element_hover)
                            } else {
                                st
                            }
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.execute_palette_item(&item_id, window, cx);
                        }))
                        .child(
                            div()
                                .w(px(18.0 * s))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(zed_icon(svg_bytes, 15.0 * s, svg_color)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0 * s))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .max_w(px(360.0 * s))
                                        .truncate()
                                        .text_size(px(13.5 * s))
                                        .font_weight(if is_sel {
                                            FontWeight::MEDIUM
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(tokens.text)
                                        .child(item.label),
                                )
                                .when(!item.subtitle.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .truncate()
                                            .text_size(px(12.5 * s))
                                            .text_color(tokens.text_muted)
                                            .child(item.subtitle),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(6.0 * s))
                                .when_some(item.badge, |el, b| {
                                    el.child(
                                        div()
                                            .text_size(px(11.5 * s))
                                            .text_color(if item.active {
                                                tokens.text_accent
                                            } else {
                                                tokens.text_placeholder
                                            })
                                            .child(b),
                                    )
                                })
                                .when_some(item.shortcut, |el, sc| {
                                    el.child(
                                        div()
                                            .font_family(mono_font.clone())
                                            .text_size(px(11.5 * s))
                                            .text_color(if is_sel {
                                                tokens.text
                                            } else {
                                                tokens.text_muted
                                            })
                                            .child(sc),
                                    )
                                }),
                        ),
                );
            }
        }

        Some(
            div()
                .absolute()
                .inset_0()
                .bg(tokens.overlay_bg)
                .flex()
                .items_start()
                .justify_center()
                .pt(px(52.0))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                    this.palette = None;
                    this.focus_active_editor(window, cx);
                    cx.notify();
                }))
                .child(
                    div()
                        .id("palette-card")
                        .w(px(620.0 * s))
                        .max_w(relative(0.92))
                        .rounded(px(8.0))
                        .bg(tokens.elevated_surface_bg)
                        .border_1()
                        .border_color(tokens.border)
                        .shadow_lg()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .capture_key_down(cx.listener(
                            |this, event: &KeyDownEvent, window, cx| {
                                match event.keystroke.key.as_str() {
                                    "up" => {
                                        cx.stop_propagation();
                                        this.palette_selected =
                                            this.palette_selected.saturating_sub(1);
                                        this.palette_scroll.scroll_to_item(this.palette_selected);
                                        cx.notify();
                                    }
                                    "down" => {
                                        cx.stop_propagation();
                                        let len = this.filtered_palette_items(cx).len();
                                        if len > 0 {
                                            this.palette_selected =
                                                (this.palette_selected + 1).min(len - 1);
                                            this.palette_scroll
                                                .scroll_to_item(this.palette_selected);
                                        }
                                        cx.notify();
                                    }
                                    "escape" => {
                                        cx.stop_propagation();
                                        this.palette = None;
                                        this.focus_active_editor(window, cx);
                                        cx.notify();
                                    }
                                    _ => {}
                                }
                            },
                        ))
                        .child(
                            div()
                                .h(px(44.0 * s))
                                .px(px(14.0 * s))
                                .border_b_1()
                                .border_color(tokens.border_variant)
                                .flex()
                                .items_center()
                                .gap(px(10.0 * s))
                                .child(zed_icon(prefix_glyph, 15.5 * s, tokens.icon_muted))
                                .child(
                                    div().flex_1().min_w(px(0.0)).child(
                                        Input::new(&self.palette_input)
                                            .appearance(false)
                                            .bordered(false)
                                            .focus_bordered(false),
                                    ),
                                ),
                        )
                        .child(list)
                        .child(
                            div()
                                .px(px(12.0 * s))
                                .py(px(7.0 * s))
                                .border_t_1()
                                .border_color(tokens.border_variant)
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(12.0 * s))
                                .text_color(tokens.text_placeholder)
                                .child(format!("{heading}  ·  {count_label}"))
                                .child(
                                    div()
                                        .font_family(mono_font)
                                        .child("↑↓ move  ·  enter select  ·  esc"),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}
