//! What SolidCraft leaves to the plugin: naming the field in an error message, and numbering a
//! body's name when the design already has it.

include!(concat!(env!("OUT_DIR"), "/titles.rs"));

/// A field's title in the dialog, without a closing hint such as "(0 = none)".
fn short(title: &str) -> &str {
    match title.rfind(" (") {
        Some(at) if at > 0 && title.ends_with(')') => &title[..at],
        _ => title,
    }
}

/// `reason` with the field's dialog title in front, and titles instead of parameter names inside.
/// SolidCraft shows the reason alone, so without this nobody sees which field is meant.
pub fn explain(entry: &str, field: &str, reason: &str) -> String {
    let mut fields: Vec<(&str, &str)> = TITLES
        .iter()
        .filter(|(e, _, _)| *e == entry)
        .map(|(_, key, title)| (*key, short(title)))
        .collect();
    // The longest names first: `cutout_1_face` holds `cutout_1`.
    fields.sort_by_key(|(key, _)| std::cmp::Reverse(key.len()));
    let mut text = reason.to_string();
    for (key, title) in fields.iter().filter(|(key, _)| key.contains('_')) {
        text = text.replace(key, title);
    }
    match fields.iter().find(|(key, _)| *key == field) {
        Some((_, title)) => format!("{title}: {text}"),
        None => text,
    }
}

/// `wanted`, or `wanted (2)`, `wanted (3)` and so on when the design has it already. SolidCraft
/// would otherwise name the new body `Body1`. `measured` is an `inspect.measure` reply.
pub fn free_name(wanted: &str, measured: &str) -> String {
    let taken = |name: &str| measured.contains(&serde_json::json!(name).to_string());
    if !taken(wanted) {
        return wanted.to_string();
    }
    (2..1000)
        .map(|n| format!("{wanted} ({n})"))
        .find(|name| !taken(name))
        .unwrap_or_else(|| wanted.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_name_the_field_as_the_dialog_does() {
        assert_eq!(
            explain("knurl", "depth", "too deep for this pitch"),
            "Depth: too deep for this pitch"
        );
    }

    #[test]
    fn a_field_without_a_title_keeps_the_plain_reason() {
        assert_eq!(explain("no-such-entry", "params", "must be an object"), "must be an object");
    }

    #[test]
    fn a_taken_name_gets_the_next_free_number() {
        let one = r#"{"bodies":[{"name":"Part"}]}"#;
        let two = r#"{"bodies":[{"name": "Part"},{"name": "Part (2)"}]}"#;
        assert_eq!(free_name("Part", r#"{"bodies":[]}"#), "Part");
        assert_eq!(free_name("Part", r#"{"bodies":[{"name":"Part lid"}]}"#), "Part");
        assert_eq!(free_name("Part", one), "Part (2)");
        assert_eq!(free_name("Part", two), "Part (3)");
    }
}
