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

pub fn is_chinese(cx: &App) -> bool {
    theme::ThemeSettings::try_get(cx)
        .is_some_and(|settings| settings.ui_language == settings::UiLanguage::SimplifiedChinese)
}

/// Translate messages at UI boundaries only. Captured values may be paths, errors or user input.
pub fn message(value: impl Into<SharedString>, cx: &App) -> SharedString {
    let value = value.into();
    if !is_chinese(cx) {
        return value;
    }
    if let Some(exact) = translation(value.as_str()) {
        return exact.into();
    }
    static TEMPLATES: LazyLock<Vec<(&str, &str, &str)>> = LazyLock::new(|| {
        let mut templates: Vec<_> = CHINESE
            .iter()
            .filter_map(|(&key, &translated)| {
                let (prefix, suffix) = key.split_once("{}")?;
                (!prefix.is_empty() && translated.contains("{}"))
                    .then_some((prefix, suffix, translated))
            })
            .collect();
        templates.sort_by_key(|(a, b, _)| std::cmp::Reverse(a.len() + b.len()));
        templates
    });
    for &(prefix, suffix, translated) in TEMPLATES.iter() {
        if let Some(variable) = value
            .strip_prefix(prefix)
            .and_then(|s| s.strip_suffix(suffix))
        {
            return translated.replacen("{}", variable, 1).into();
        }
    }
    value
}

pub fn menu_label(value: SharedString, cx: &App) -> SharedString {
    if is_chinese(cx)
        && let Some(translated) = translation(value.as_str())
    {
        return translated.into();
    }
    value
}

pub fn text(key: &'static str, cx: &App) -> &'static str {
    if is_chinese(cx) {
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
