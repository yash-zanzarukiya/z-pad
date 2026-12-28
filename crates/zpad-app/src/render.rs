use crate::actions::*;
use crate::workspace::{PaletteKind, Workspace};
use gpui_kit::{
    Context, ExternalPaths, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
    component::{
        ActiveTheme as _, Icon, IconName, Sizable as _, TitleBar,
        button::{Button, ButtonVariants as _},
        input::{Editor, Input},
        menu::PopupMenuItem,
        tab::{Tab, TabBar},
        text::TextView,
    },
    div, prelude::*, px, relative,
};
use zpad_core::{FileEncoding, FileEol, TabId, ViewMode};

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let fg = theme.foreground;
        let border = theme.border;

        let root = div()
            .id("zpad-root")
            .track_focus(&self.focus_handle)
            .key_context("ZPad")
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(bg)
            .text_color(fg)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                for p in paths.paths() {
                    if p.is_file() {
                        this.open_file_path(p.clone(), window, cx);
                    }
                }
            }));

        let root = bind_actions(root, cx);

        let title_bar = self.render_title_bar(window, cx);
        let tab_bar = self.render_tab_bar(cx);
        let banner = self.render_banners(cx);
        let main_area = self.render_main_area(cx);
        let status_bar = self.render_status_bar(cx);
        let overlay = self.render_palette_overlay(cx);

        root.child(title_bar)
            .child(tab_bar)
            .when_some(banner, |el, b| el.child(b))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_hidden()
                    .bg(bg)
                    .child(main_area),
            )
            .child(
                div()
                    .w_full()
                    .border_t_1()
                    .border_color(border)
                    .child(status_bar),
            )
            .when_some(overlay, |el, o| el.child(o))
    }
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
        .on_action(cx.listener(|this, _: &ToggleNotesPalette, window, cx| {
            this.open_palette(PaletteKind::Notes, window, cx);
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
        .on_action(cx.listener(|this, _: &CycleTheme, window, cx| this.cycle_theme(window, cx)))
        .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.adjust_zoom(1.0, false, cx)))
        .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.adjust_zoom(-1.0, false, cx)))
        .on_action(cx.listener(|this, _: &ZoomReset, _, cx| this.adjust_zoom(0.0, true, cx)))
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
            }
        }))
        .on_action(cx.listener(|this, _: &Quit, window, cx| {
            this.save_window_bounds(window);
            this.flush_all_before_quit(cx);
            cx.quit();
        }))
}

impl Workspace {
    fn render_title_bar(&self, _window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let primary = theme.primary;
        let border = theme.border;
        let title_text = self
            .active_tab()
            .map(|t| t.display_title(cx))
            .unwrap_or_else(|| "Z Pad".to_string());

        let is_dark = theme.is_dark();
        let cmd_label = if cfg!(target_os = "macos") {
            "⌘K"
        } else {
            "Ctrl+K"
        };

        div()
            .w_full()
            .border_b_1()
            .border_color(border)
            .child(
                TitleBar::new()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(div().size(px(8.0)).rounded_full().bg(primary))
                            .child("Z Pad")
                            .child(div().text_color(border).child("/"))
                            .child(
                                div()
                                    .max_w(px(360.0))
                                    .truncate()
                                    .text_color(muted)
                                    .font_weight(FontWeight::NORMAL)
                                    .child(title_text),
                            ),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .pr(px(10.0))
                            .child(
                                Button::new("tb-open")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::FolderOpen)
                                    .tooltip("Open File (Ctrl+O)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_file_dialog(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("tb-notes")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Search)
                                    .tooltip("Notes Browser (Ctrl+P)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_palette(PaletteKind::Notes, window, cx);
                                    })),
                            )
                            .child(
                                Button::new("tb-theme")
                                    .ghost()
                                    .xsmall()
                                    .icon(if is_dark { IconName::Sun } else { IconName::Moon })
                                    .tooltip("Cycle Theme")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.cycle_theme(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("tb-cmd")
                                    .ghost()
                                    .xsmall()
                                    .label(cmd_label)
                                    .tooltip("Command Palette (Ctrl+K)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_palette(PaletteKind::Commands, window, cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_tab_bar(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme();
        let warning = theme.warning;
        let danger = theme.danger;
        let primary = theme.primary;
        let muted = theme.muted_foreground;
        let fg = theme.foreground;
        let hover_bg = theme.list_hover;
        let bar_bg = theme.tab_bar;
        let border = theme.border;

        struct TabRow {
            id: TabId,
            title: String,
            active: bool,
            pinned: bool,
            is_dirty: bool,
            conflict: bool,
            lossy: bool,
            is_file: bool,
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
            })
            .collect();

        let selected_idx = open_tabs.iter().position(|t| t.active).unwrap_or(0);

        let menu_tabs: std::rc::Rc<Vec<(TabId, bool, bool)>> = std::rc::Rc::new(
            open_tabs
                .iter()
                .map(|t| (t.id, t.pinned, t.is_file))
                .collect(),
        );

        let entity = cx.entity();
        let entity_reorder = entity.clone();
        let entity_menu = entity.clone();
        let mut bar = TabBar::new("zpad-tab-bar")
            .underline()
            .menu(true)
            .selected_index(selected_idx)
            .bg(bar_bg)
            .pl(px(12.0))
            .pr(px(6.0))
            .h(px(34.0))
            .border_b_1()
            .border_color(border)
            .on_click(cx.listener(|this, ix: &usize, window, cx| {
                let ids: Vec<TabId> = this.open_tabs().into_iter().map(|t| t.meta.id).collect();
                if let Some(&id) = ids.get(*ix) {
                    this.select_tab(id, window, cx);
                }
            }))
            .on_reorder(move |from, to, _window, cx| {
                entity_reorder.update(cx, |ws, cx| {
                    ws.reorder_open_tab(from, to);
                    cx.notify();
                });
            })
            .context_menu(move |ix, mut menu, _, _| {
                let Some(&(id, pinned, is_file)) = menu_tabs.get(ix) else {
                    return menu;
                };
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
                        PopupMenuItem::new(if pinned { "Unpin Tab" } else { "Pin Tab" }).on_click(
                            move |_, _, cx| {
                                e1.update(cx, |ws, cx| {
                                    ws.toggle_pin(id);
                                    cx.notify();
                                });
                            },
                        ),
                    )
                    .item(
                        PopupMenuItem::new("Rename & Tags").on_click(move |_, window, cx| {
                            e2.update(cx, |ws, cx| {
                                ws.select_tab(id, window, cx);
                                ws.open_palette(PaletteKind::RenameMeta, window, cx);
                            });
                        }),
                    );

                if is_file {
                    menu = menu
                        .item(PopupMenuItem::new("Copy File Path").on_click(move |_, _, cx| {
                            e3.update(cx, |ws, cx| {
                                ws.copy_tab_path(id, cx);
                                cx.notify();
                            });
                        }))
                        .item(
                            PopupMenuItem::new("Reveal in Explorer").on_click(move |_, _, cx| {
                                e4.update(cx, |ws, cx| {
                                    ws.reveal_tab_in_explorer(id);
                                    cx.notify();
                                });
                            }),
                        );
                }

                menu = menu
                    .separator()
                    .item(PopupMenuItem::new("Close").on_click(move |_, window, cx| {
                        e5.update(cx, |ws, cx| ws.close_tab(id, window, cx));
                    }))
                    .item(
                        PopupMenuItem::new("Close Others").on_click(move |_, window, cx| {
                            e6.update(cx, |ws, cx| {
                                ws.close_other_tabs_except(id, window, cx);
                            });
                        }),
                    )
                    .item(
                        PopupMenuItem::new("Close to the Right").on_click(move |_, window, cx| {
                            e7.update(cx, |ws, cx| {
                                ws.close_right_tabs(id, window, cx);
                            });
                        }),
                    );

                if !is_file {
                    menu = menu.separator().item(
                        PopupMenuItem::new("Move to Trash Bin").on_click(move |_, window, cx| {
                            e8.update(cx, |ws, cx| {
                                ws.delete_to_bin(id, window, cx);
                            });
                        }),
                    );
                }
                menu
            })
            .suffix(
                div().px(px(6.0)).flex().items_center().child(
                    Button::new("tab-new")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Plus)
                        .tooltip("New Note (Ctrl+N)")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.new_note(window, cx);
                        })),
                ),
            );

        for row in open_tabs {
            let dot_color = if row.conflict {
                Some(danger)
            } else if row.lossy || row.is_dirty {
                Some(warning)
            } else {
                None
            };
            let id = row.id;
            let entity_close = entity.clone();
            let entity_middle = entity.clone();

            let tab_item = Tab::new()
                .px(px(10.0))
                .label(row.title)
                .when(row.pinned, |el| {
                    el.prefix(div().size(px(6.0)).rounded_full().bg(primary).mr(px(4.0)))
                })
                .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                    cx.stop_propagation();
                    entity_middle.update(cx, |ws, cx| {
                        ws.close_tab(id, window, cx);
                    });
                })
                .suffix(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .when_some(dot_color, |el, c| {
                            el.child(div().size(px(6.0)).rounded_full().bg(c))
                        })
                        .child(
                            div()
                                .id(("tab-x", id.0.as_u128() as u64))
                                .p(px(2.0))
                                .rounded(px(3.0))
                                .cursor_pointer()
                                .text_color(muted)
                                .hover(move |s| s.bg(hover_bg).text_color(fg))
                                .child(Icon::new(IconName::Close).xsmall())
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    cx.stop_propagation();
                                    entity_close.update(cx, |ws, cx| {
                                        ws.close_tab(id, window, cx);
                                    });
                                }),
                        ),
                );

            bar = bar.child(tab_item);
        }

        bar.into_any_element()
    }

    fn render_banners(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let tab = self.active_tab()?;
        let theme = cx.theme();
        let border = theme.border;

        if tab.conflict {
            return Some(
                div()
                    .px(px(12.0))
                    .py(px(6.0))
                    .bg(theme.danger.opacity(0.14))
                    .border_b_1()
                    .border_color(border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .text_xs()
                    .child(
                        div()
                            .min_w(px(0.0))
                            .truncate()
                            .text_color(theme.danger)
                            .font_weight(FontWeight::MEDIUM)
                            .child("Conflict: file changed on disk while you have unsaved edits."),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .gap(px(6.0))
                            .child(
                                Button::new("bn-keep")
                                    .xsmall()
                                    .label("Keep mine")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(t) = this.active_tab_mut() {
                                            t.conflict = false;
                                            t.stale = false;
                                            if let Some(p) = t.meta.file_path.clone() {
                                                t.meta.synced_mtime = zpad_storage::file_mtime_ms(&p);
                                            }
                                        }
                                        this.save_active(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("bn-reload")
                                    .ghost()
                                    .xsmall()
                                    .label("Reload")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.reload_active_from_disk(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("bn-save-as")
                                    .ghost()
                                    .xsmall()
                                    .label("Save As")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_active_as(window, cx);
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
                    .bg(theme.warning.opacity(0.14))
                    .border_b_1()
                    .border_color(border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .text_xs()
                    .child(
                        div()
                            .min_w(px(0.0))
                            .truncate()
                            .text_color(theme.warning)
                            .child("Opened read-only: lossy byte decoding detected. In-place save blocked."),
                    )
                    .child(
                        div().flex_shrink_0().child(
                            Button::new("bn-lossy-save-as")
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

    fn render_main_area(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let Some(tab) = self.active_tab() else {
            return div().size_full().into_any_element();
        };

        if tab.meta.view_mode == ViewMode::Preview && tab.meta.can_preview() {
            let tab_id = tab.meta.id;
            let markdown = tab.editor.read(cx).value();
            let entity = cx.entity();
            let bg = cx.theme().background;
            return div()
                .id(("md-preview", tab_id.0.as_u128() as u64))
                .size_full()
                .bg(bg)
                .child(
                    TextView::markdown(("md-view", tab_id.0.as_u128() as u64), markdown)
                        .size_full()
                        .selectable(true)
                        .scrollable(true)
                        .px(px(48.0))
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

        let editor_bg = cx.theme().background;
        div()
            .size_full()
            .bg(editor_bg)
            .pt(px(6.0))
            .child(
                Editor::new(&tab.editor)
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

    fn render_status_bar(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme();
        let bg = theme.status_bar;
        let muted = theme.muted_foreground;
        let warning = theme.warning;

        let (cursor_text, words_text, mode_label, can_preview, lang_label, enc_label, eol_label, is_lossy, is_file) =
            if let Some(tab) = self.active_tab() {
                let state = tab.editor.read(cx);
                let pos = state.cursor_position();
                let wc = state.value().split_whitespace().count();
                let words_text = if wc == 1 {
                    "1 word".to_string()
                } else {
                    format!("{wc} words")
                };
                (
                    format!("Ln {}, Col {}", pos.line + 1, pos.character + 1),
                    words_text,
                    tab.meta.view_mode.label(),
                    tab.meta.can_preview(),
                    tab.meta.effective_language().display_name(),
                    tab.meta
                        .file_encoding
                        .unwrap_or(FileEncoding::Utf8)
                        .display_label(),
                    tab.meta.file_eol.unwrap_or(FileEol::Lf).display_label(),
                    tab.meta.decoded_lossy,
                    tab.meta.is_file_backed(),
                )
            } else {
                (
                    "Ln 1, Col 1".to_string(),
                    "0 words".to_string(),
                    "Raw",
                    false,
                    "Plain Text",
                    "UTF-8",
                    "LF",
                    false,
                    false,
                )
            };

        let status_msg = self.status_flash.clone().unwrap_or_default();

        div()
            .h(px(26.0))
            .w_full()
            .px(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .bg(bg)
            .text_xs()
            .text_color(muted)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .when(can_preview, |el| {
                        el.child(
                            Button::new("sb-mode")
                                .ghost()
                                .xsmall()
                                .label(mode_label)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_preview(window, cx);
                                })),
                        )
                    })
                    .child(cursor_text)
                    .child(words_text)
                    .when(!status_msg.is_empty(), |el| {
                        el.child(
                            div()
                                .min_w(px(0.0))
                                .truncate()
                                .text_color(theme.foreground)
                                .child(status_msg),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .when(is_lossy, |el| {
                        el.child(div().text_color(warning).pr(px(4.0)).child("READ-ONLY"))
                    })
                    .child(
                        Button::new("sb-wrap")
                            .ghost()
                            .xsmall()
                            .label(if self.settings.soft_wrap { "Wrap" } else { "No Wrap" })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.apply_editor_setting("wrap", window, cx);
                            })),
                    )
                    .when(is_file && !is_lossy, |el| {
                        el.child(
                            Button::new("sb-enc")
                                .ghost()
                                .xsmall()
                                .label(enc_label)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_palette(PaletteKind::Encodings, window, cx);
                                })),
                        )
                        .child(
                            Button::new("sb-eol")
                                .ghost()
                                .xsmall()
                                .label(eol_label)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_palette(PaletteKind::Eols, window, cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("sb-lang")
                            .ghost()
                            .xsmall()
                            .label(lang_label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_palette(PaletteKind::Languages, window, cx);
                            })),
                    )
                    .child(
                        Button::new("sb-theme")
                            .ghost()
                            .xsmall()
                            .label(self.settings.theme.display_label())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cycle_theme(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_palette_overlay(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let kind = self.palette?;
        let theme = cx.theme();
        let bg = theme.popover;
        let border = theme.border;
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let hover = theme.list_hover;
        let active = theme.list_active;

        if kind == PaletteKind::RenameMeta {
            return Some(
                div()
                    .absolute()
                    .inset_0()
                    .bg(gpui_kit::hsla(0.0, 0.0, 0.0, 0.40))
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
                            .w(px(440.0))
                            .max_w(relative(0.92))
                            .p(px(16.0))
                            .rounded(px(10.0))
                            .bg(bg)
                            .border_1()
                            .border_color(border)
                            .shadow_lg()
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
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
                            }))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Rename & Tags"),
                            )
                            .child(div().text_xs().text_color(muted).child("Title"))
                            .child(Input::new(&self.rename_title_input))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child("Tags (comma separated)"),
                            )
                            .child(Input::new(&self.rename_tags_input))
                            .child(
                                div()
                                    .flex()
                                    .justify_end()
                                    .gap(px(8.0))
                                    .pt(px(4.0))
                                    .child(
                                        Button::new("rm-cancel")
                                            .ghost()
                                            .small()
                                            .label("Cancel")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.palette = None;
                                                this.focus_active_editor(window, cx);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("rm-save")
                                            .primary()
                                            .small()
                                            .label("Save")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.apply_rename_meta(window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .into_any_element(),
            );
        }

        let items = self.filtered_palette_items(cx);
        let selected = self.palette_selected.min(items.len().saturating_sub(1));
        let heading = match kind {
            PaletteKind::Notes => "Notes & Open Files",
            PaletteKind::Commands => "Command Palette",
            PaletteKind::Recent => "Recent Files",
            PaletteKind::Bin => "Trash Bin (3-day recovery)",
            PaletteKind::Languages => "Select Language",
            PaletteKind::Encodings => "Select File Encoding",
            PaletteKind::Eols => "Select Line Ending",
            PaletteKind::RenameMeta => "Rename & Tags",
        };
        let count_label = format!("{} items", items.len());

        let mut list = div()
            .id("palette-list")
            .track_scroll(&self.palette_scroll)
            .max_h(px(360.0))
            .overflow_y_scroll()
            .p(px(6.0))
            .pb(px(8.0))
            .flex()
            .flex_col()
            .gap(px(2.0));

        if items.is_empty() {
            list = list.child(
                div()
                    .px(px(12.0))
                    .py(px(18.0))
                    .text_xs()
                    .text_color(muted)
                    .child("No matches"),
            );
        } else {
            for (idx, item) in items.into_iter().enumerate() {
                let is_sel = idx == selected;
                let item_id = item.id.clone();
                list = list.child(
                    div()
                        .id(("pal-item", idx))
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .cursor_pointer()
                        .bg(if is_sel { active } else { gpui_kit::transparent_black() })
                        .hover(move |s| s.bg(hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.execute_palette_item(&item_id, window, cx);
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .child(div().text_sm().text_color(fg).truncate().child(item.label))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .truncate()
                                        .child(item.subtitle),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .when_some(item.badge, |el, b| {
                                    el.child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.0))
                                            .rounded(px(4.0))
                                            .bg(theme.accent)
                                            .text_color(theme.accent_foreground)
                                            .text_xs()
                                            .child(b),
                                    )
                                })
                                .when_some(item.shortcut, |el, sc| {
                                    el.child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .bg(theme.secondary)
                                            .border_1()
                                            .border_color(border)
                                            .text_xs()
                                            .text_color(fg)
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
                .bg(gpui_kit::hsla(0.0, 0.0, 0.0, 0.35))
                .flex()
                .items_start()
                .justify_center()
                .pt(px(56.0))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                    this.palette = None;
                    this.focus_active_editor(window, cx);
                    cx.notify();
                }))
                .child(
                    div()
                        .id("palette-card")
                        .w(px(560.0))
                        .max_w(relative(0.92))
                        .rounded(px(10.0))
                        .bg(bg)
                        .border_1()
                        .border_color(border)
                        .shadow_lg()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            match event.keystroke.key.as_str() {
                                "up" => {
                                    cx.stop_propagation();
                                    this.palette_selected = this.palette_selected.saturating_sub(1);
                                    this.palette_scroll.scroll_to_item(this.palette_selected);
                                    cx.notify();
                                }
                                "down" => {
                                    cx.stop_propagation();
                                    let len = this.filtered_palette_items(cx).len();
                                    if len > 0 {
                                        this.palette_selected =
                                            (this.palette_selected + 1).min(len - 1);
                                        this.palette_scroll.scroll_to_item(this.palette_selected);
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
                        }))
                        .child(
                            div()
                                .px(px(12.0))
                                .pt(px(10.0))
                                .pb(px(4.0))
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .text_color(muted)
                                .child(div().font_weight(FontWeight::MEDIUM).child(heading))
                                .child(count_label),
                        )
                        .child(
                            div()
                                .px(px(8.0))
                                .pb(px(8.0))
                                .border_b_1()
                                .border_color(border)
                                .child(
                                    Input::new(&self.palette_input)
                                        .appearance(false)
                                        .bordered(false)
                                        .focus_bordered(false),
                                ),
                        )
                        .child(list),
                )
                .into_any_element(),
        )
    }
}
