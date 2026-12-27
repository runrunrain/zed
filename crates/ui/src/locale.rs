use gpui::{App, SharedString};
use settings::Settings;
use std::{collections::HashMap, sync::LazyLock};

static CHINESE: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    include_str!("../locales/zh-CN.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect()
});

pub fn translation(key: &str) -> Option<&'static str> {
    CHINESE.get(key).copied()
}

pub fn menu_label(value: SharedString, cx: &App) -> SharedString {
    if theme::ThemeSettings::try_get(cx)
        .is_some_and(|settings| settings.ui_language == settings::UiLanguage::SimplifiedChinese)
        && let Some(translated) = translation(value.as_str())
    {
        return translated.into();
    }
    value
}

pub fn text(key: &'static str, cx: &App) -> &'static str {
    if theme::ThemeSettings::try_get(cx)
        .is_some_and(|settings| settings.ui_language == settings::UiLanguage::SimplifiedChinese)
    {
        translation(key).unwrap_or(key)
    } else {
        key
    }
}

pub fn label(value: SharedString, cx: &App) -> SharedString {
    if let Some(key) = value.as_static_str() {
        text(key, cx).into()
    } else {
        value
    }
}
