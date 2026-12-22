//! Safe substitution for the small subset of release positional resource placeholders we use.
use gpui::App;
use std::fmt::Write as _;

pub(crate) enum Arg<'a> {
    Number(i32),
    Text(&'a str),
}

pub(crate) fn text(cx: &App, key: &str, english: &'static str, args: &[Arg<'_>]) -> String {
    format_pattern(crate::locale::tr(cx, key, english), args)
        .or_else(|| format_pattern(english, args))
        .unwrap_or_else(|| english.to_owned())
}

fn format_pattern(pattern: &str, args: &[Arg<'_>]) -> Option<String> {
    let mut result = String::new();
    let mut remaining = pattern;
    let mut used = vec![false; args.len()];
    while let Some(percent) = remaining.find('%') {
        result.push_str(&remaining[..percent]);
        remaining = &remaining[percent + 1..];
        if let Some(rest) = remaining.strip_prefix('%') {
            result.push('%');
            remaining = rest;
            continue;
        }
        let (position, rest) = remaining.split_once('$')?;
        let index = position.parse::<usize>().ok()?.checked_sub(1)?;
        match (args.get(index)?, rest.as_bytes().first()?) {
            (Arg::Number(value), b'd') => write!(&mut result, "{value}").ok()?,
            (Arg::Text(value), b's') => result.push_str(value),
            _ => return None,
        }
        used[index] = true;
        remaining = &rest[1..];
    }
    result.push_str(remaining);
    used.iter().all(|value| *value).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_caption_templates_reorder_but_do_not_reparse_provider_content() {
        let args = [Arg::Number(1), Arg::Number(42), Arg::Text("Provider title %1$d")];
        assert_eq!(
            format_pattern("%3$s — E%2$d/S%1$d", &args).as_deref(),
            Some("Provider title %1$d — E42/S1"),
        );
        assert!(format_pattern("%3$s — E%3$d/S%1$d", &args).is_none());
        assert!(format_pattern("E%2$d/S%1$d", &args).is_none());
        assert!(format_pattern("E%0$d", &args).is_none());
        assert_eq!(format_pattern("100%%", &[]).as_deref(), Some("100%"));
    }
}
