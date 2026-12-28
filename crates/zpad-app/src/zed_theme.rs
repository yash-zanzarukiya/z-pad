//! Authentic Zed-inspired One Dark & One Light themes for GPUI Kit.

use gpui_kit::{
    App, SharedString, Window,
    component::{Theme, ThemeConfig, ThemeMode as KitThemeMode},
    px,
};
use std::rc::Rc;
use zpad_core::ThemeMode;

const ZED_ONE_DARK_JSON: &str = r##"{
  "name": "Zed One Dark",
  "mode": "dark",
  "radius": 6,
  "radius.lg": 8,
  "shadow": true,
  "colors": {
    "background": "#282c33",
    "foreground": "#dce0e5",
    "border": "#363c46",
    "window.border": "#363c46",
    "input.border": "#464d59",
    "ring": "#74ade8",
    "caret": "#74ade8",
    "primary.background": "#74ade8",
    "primary.foreground": "#1e2227",
    "primary.hover.background": "#86b9ee",
    "primary.active.background": "#5f9cde",
    "secondary.background": "#343a44",
    "secondary.foreground": "#dce0e5",
    "secondary.hover.background": "#3e4551",
    "secondary.active.background": "#2d323b",
    "accent.background": "#323842",
    "accent.foreground": "#dce0e5",
    "muted.background": "#30353e",
    "muted.foreground": "#878f9c",
    "popover.background": "#242830",
    "popover.foreground": "#dce0e5",
    "list.background": "#242830",
    "list.hover.background": "#2f3540",
    "list.active.background": "#32455e",
    "list.active.border": "#4f7eb3",
    "list.highlight.foreground": "#74ade8",
    "selection.background": "#324d73",
    "title_bar.background": "#21252b",
    "title_bar.border": "#363c46",
    "tab_bar.background": "#21252b",
    "tab_bar.segmented.background": "#21252b",
    "tab.background": "#00000000",
    "tab.foreground": "#9aa1ac",
    "tab.active.background": "#282c33",
    "tab.active.foreground": "#e6eaef",
    "status_bar.background": "#21252b",
    "status_bar.border": "#363c46",
    "scrollbar.background": "#282c3300",
    "scrollbar.thumb.background": "#5c657380",
    "scrollbar.thumb.hover.background": "#737e90cc",
    "danger.background": "#d07277",
    "danger.foreground": "#1e2227",
    "warning.background": "#dec184",
    "warning.foreground": "#1e2227",
    "success.background": "#a1c181",
    "success.foreground": "#1e2227",
    "info.background": "#74ade8",
    "info.foreground": "#1e2227",
    "link": "#74ade8",
    "link.hover": "#96c2f0",
    "link.active": "#5f9cde",
    "table.head.background": "#23272e",
    "table.head.foreground": "#b8c0cc",
    "table.even.background": "#252930",
    "table.hover.background": "#2f343e",
    "table.row.border": "#363c46",
    "overlay": "#00000066"
  },
  "highlight": {
    "editor.foreground": "#dce0e5",
    "editor.background": "#282c33",
    "editor.active_line.background": "#2f343e",
    "editor.line_number": "#5c6470",
    "editor.active_line_number": "#c8cfd8",
    "editor.invisible": "#4b5263",
    "conflict": "#dec184",
    "created": "#a1c181",
    "deleted": "#d07277",
    "hidden": "#6d7684",
    "hint": "#788ca6",
    "modified": "#dec184",
    "predictive": "#5c6370",
    "warning": "#dec184",
    "syntax": {
      "attribute": { "color": "#74ade8" },
      "boolean": { "color": "#bf956a" },
      "comment": { "color": "#6d7684", "font_style": "italic" },
      "comment.doc": { "color": "#7f8896", "font_style": "italic" },
      "constant": { "color": "#dfc184" },
      "constructor": { "color": "#73ade9" },
      "embedded": { "color": "#dce0e5" },
      "emphasis": { "font_style": "italic" },
      "emphasis.strong": { "font_weight": 700 },
      "function": { "color": "#73ade9" },
      "keyword": { "color": "#b477cf" },
      "link_text": { "color": "#73ade9", "font_style": "normal" },
      "link_uri": { "color": "#6eb4bf", "font_style": "italic" },
      "number": { "color": "#bf956a" },
      "operator": { "color": "#6eb4bf" },
      "property": { "color": "#d17277" },
      "punctuation": { "color": "#acb2be" },
      "punctuation.bracket": { "color": "#b2b9c6" },
      "punctuation.special": { "color": "#b1574b" },
      "string": { "color": "#a1c181" },
      "string.escape": { "color": "#6eb4bf" },
      "string.regex": { "color": "#6eb4bf" },
      "string.special": { "color": "#bf956a" },
      "string.special.symbol": { "color": "#bf956a" },
      "tag": { "color": "#74ade8" },
      "text.literal": { "color": "#a1c181" },
      "text.code.span": { "color": "#a1c181" },
      "title": { "color": "#d07277", "font_weight": 700 },
      "type": { "color": "#6eb4bf" },
      "variable": { "color": "#dce0e5" },
      "variable.special": { "color": "#bf956a" }
    }
  }
}"##;

const ZED_ONE_LIGHT_JSON: &str = r##"{
  "name": "Zed One Light",
  "mode": "light",
  "radius": 6,
  "radius.lg": 8,
  "shadow": true,
  "colors": {
    "background": "#fafafa",
    "foreground": "#242529",
    "border": "#d6d8dd",
    "window.border": "#cfd2d8",
    "input.border": "#c6c9d1",
    "ring": "#5c78e2",
    "caret": "#5c78e2",
    "primary.background": "#5c78e2",
    "primary.foreground": "#ffffff",
    "primary.hover.background": "#4a67d6",
    "primary.active.background": "#3e58be",
    "secondary.background": "#e4e6ea",
    "secondary.foreground": "#242529",
    "secondary.hover.background": "#d9dce2",
    "secondary.active.background": "#cdd0d8",
    "accent.background": "#e5e7ec",
    "accent.foreground": "#242529",
    "muted.background": "#eff0f2",
    "muted.foreground": "#6d7078",
    "popover.background": "#ffffff",
    "popover.foreground": "#242529",
    "list.background": "#ffffff",
    "list.hover.background": "#f1f2f5",
    "list.active.background": "#e2e8fa",
    "list.active.border": "#5c78e2",
    "list.highlight.foreground": "#4762cc",
    "selection.background": "#cfdcf9",
    "title_bar.background": "#ebebee",
    "title_bar.border": "#d6d8dd",
    "tab_bar.background": "#ebebee",
    "tab_bar.segmented.background": "#ebebee",
    "tab.background": "#00000000",
    "tab.foreground": "#5d6068",
    "tab.active.background": "#fafafa",
    "tab.active.foreground": "#1e1f24",
    "status_bar.background": "#ebebee",
    "status_bar.border": "#d6d8dd",
    "scrollbar.background": "#fafafa00",
    "scrollbar.thumb.background": "#9aa0aa80",
    "scrollbar.thumb.hover.background": "#737a86cc",
    "danger.background": "#d36151",
    "danger.foreground": "#ffffff",
    "warning.background": "#c18401",
    "warning.foreground": "#ffffff",
    "success.background": "#50a14f",
    "success.foreground": "#ffffff",
    "info.background": "#5c78e2",
    "info.foreground": "#ffffff",
    "link": "#4762cc",
    "link.hover": "#364fa8",
    "link.active": "#2c418c",
    "table.head.background": "#f0f1f4",
    "table.head.foreground": "#383a42",
    "table.even.background": "#f5f6f8",
    "table.hover.background": "#eceef2",
    "table.row.border": "#dcdfe5",
    "overlay": "#00000028"
  },
  "highlight": {
    "editor.foreground": "#242529",
    "editor.background": "#fafafa",
    "editor.active_line.background": "#f0f1f4",
    "editor.line_number": "#a2a5ad",
    "editor.active_line_number": "#383a42",
    "editor.invisible": "#c8cbd2",
    "conflict": "#a48819",
    "created": "#50a14f",
    "deleted": "#d36151",
    "hidden": "#8e929b",
    "hint": "#5c78e2",
    "modified": "#a48819",
    "predictive": "#9b9ea6",
    "warning": "#c18401",
    "syntax": {
      "attribute": { "color": "#5c78e2" },
      "boolean": { "color": "#986801" },
      "comment": { "color": "#8e929b", "font_style": "italic" },
      "comment.doc": { "color": "#7b7f88", "font_style": "italic" },
      "constant": { "color": "#986801" },
      "constructor": { "color": "#4078f2" },
      "embedded": { "color": "#242529" },
      "emphasis": { "font_style": "italic" },
      "emphasis.strong": { "font_weight": 700 },
      "function": { "color": "#4078f2" },
      "keyword": { "color": "#a626a4" },
      "link_text": { "color": "#4078f2", "font_style": "normal" },
      "link_uri": { "color": "#0184bc", "font_style": "italic" },
      "number": { "color": "#986801" },
      "operator": { "color": "#0184bc" },
      "property": { "color": "#d36151" },
      "punctuation": { "color": "#5d6068" },
      "punctuation.bracket": { "color": "#383a42" },
      "punctuation.special": { "color": "#b92b46" },
      "string": { "color": "#50a14f" },
      "string.escape": { "color": "#0184bc" },
      "string.regex": { "color": "#0184bc" },
      "string.special": { "color": "#986801" },
      "string.special.symbol": { "color": "#986801" },
      "tag": { "color": "#5c78e2" },
      "text.literal": { "color": "#50a14f" },
      "text.code.span": { "color": "#50a14f" },
      "title": { "color": "#d36151", "font_weight": 700 },
      "type": { "color": "#0184bc" },
      "variable": { "color": "#242529" },
      "variable.special": { "color": "#986801" }
    }
  }
}"##;

pub fn install_and_apply(
    mode: ThemeMode,
    ui_font: &str,
    mono_font: &str,
    mono_font_size: f32,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    let dark_cfg: ThemeConfig =
        serde_json::from_str(ZED_ONE_DARK_JSON).expect("valid Zed One Dark theme JSON");
    let light_cfg: ThemeConfig =
        serde_json::from_str(ZED_ONE_LIGHT_JSON).expect("valid Zed One Light theme JSON");

    let dark_rc = Rc::new(dark_cfg);
    let light_rc = Rc::new(light_cfg);

    let want_dark = match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => {
            if let Some(w) = window.as_deref() {
                matches!(
                    w.appearance(),
                    gpui_kit::WindowAppearance::Dark | gpui_kit::WindowAppearance::VibrantDark
                )
            } else {
                zpad_platform::detect_os_is_dark()
            }
        }
    };

    let theme = Theme::global_mut(cx);
    theme.dark_theme = dark_rc.clone();
    theme.light_theme = light_rc.clone();
    if want_dark {
        theme.apply_config(&dark_rc);
    } else {
        theme.apply_config(&light_rc);
    }
    theme.font_family = SharedString::from(ui_font.to_string());
    theme.mono_font_family = SharedString::from(mono_font.to_string());
    theme.mono_font_size = px(mono_font_size);
    theme.focus_ring = false;

    let kit_mode = if want_dark {
        KitThemeMode::Dark
    } else {
        KitThemeMode::Light
    };
    Theme::change(kit_mode, window, cx);
}
