//! Font fallback (docs/04 §3.4). macOS and Windows choose CJK fonts from the person's language
//! by themselves; Linux needs one fix: cosmic-text picks the CJK font only for the bare locales
//! `ja`, `ko`, `zh-TW` and `zh-HK`, so the kit puts the right family first itself.

use gpui::FontFallbacks;

/// The CJK family a locale's Han characters should come from on Linux, if any:
/// `ja*` → JP, `ko*` → KR, `zh-TW` or `zh-Hant*` → TC, `zh-HK` → HK, anything else none.
/// Takes POSIX (`ja_JP.UTF-8`) and BCP 47 (`zh-Hant-TW`) forms.
#[must_use]
pub fn cjk_fallback(locale: &str) -> Option<&'static str> {
    let tag = locale
        .split(['.', '@'])
        .next()
        .unwrap_or_default()
        .replace('_', "-")
        .to_ascii_lowercase();
    let mut parts = tag.split('-');
    match parts.next()? {
        "ja" => Some("Noto Sans CJK JP"),
        "ko" => Some("Noto Sans CJK KR"),
        "zh" => match parts.next() {
            Some("tw" | "hant") => Some("Noto Sans CJK TC"),
            Some("hk") => Some("Noto Sans CJK HK"),
            _ => None,
        },
        _ => None,
    }
}

/// The fallback list every text style carries on this platform: on Linux the CJK family for
/// the locale (`LC_ALL`, then `LC_CTYPE`, then `LANG`), elsewhere none.
#[must_use]
pub fn platform_fallbacks() -> Option<FontFallbacks> {
    if !cfg!(any(target_os = "linux", target_os = "freebsd")) {
        return None;
    }
    let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())?;
    let family = cjk_fallback(&locale)?;
    Some(FontFallbacks::from_fonts(vec![family.to_owned()]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_pick_the_documented_cjk_family() {
        let cases = [
            ("ja_JP.UTF-8", Some("Noto Sans CJK JP")),
            ("ja", Some("Noto Sans CJK JP")),
            ("ko_KR.UTF-8", Some("Noto Sans CJK KR")),
            ("zh_TW.UTF-8", Some("Noto Sans CJK TC")),
            ("zh-Hant-HK", Some("Noto Sans CJK TC")),
            ("zh_HK", Some("Noto Sans CJK HK")),
            ("zh_CN.UTF-8", None),
            ("zh-Hans", None),
            ("en_US.UTF-8", None),
            ("C", None),
            ("de_DE@euro", None),
        ];
        for (locale, family) in cases {
            assert_eq!(cjk_fallback(locale), family, "{locale}");
        }
    }
}
