//! Translations (EN / PL) with simple `{placeholder}` substitution.

use std::fmt::Display;

use crate::translations::{EN, PL};

pub const DEFAULT_LANG: &str = "en";

/// A named placeholder value: `("name", &value)`.
pub type Arg<'a> = (&'a str, &'a (dyn Display + Sync));

fn lookup(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// Returns the translated text for `lang` (falls back to English, then to the key itself).
///
/// Placeholders are substituted in a single pass, so a value that happens to contain
/// `{something}` (e.g. a role named "{mention}") is never expanded a second time.
pub fn t(lang: &str, key: &str, args: &[Arg]) -> String {
    let table = if lang == "pl" { PL } else { EN };
    let template = lookup(table, key)
        .or_else(|| lookup(EN, key))
        .unwrap_or(key);

    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) => {
                let name = &after[..end];
                match args.iter().find(|(k, _)| *k == name) {
                    Some((_, value)) => out.push_str(&value.to_string()),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_have_identical_keys() {
        let en: Vec<_> = EN.iter().map(|(k, _)| *k).collect();
        let pl: Vec<_> = PL.iter().map(|(k, _)| *k).collect();
        assert_eq!(en, pl);
    }

    #[test]
    fn substitutes_placeholders() {
        let s = t("en", "confirm_time_only", &[("duration", &"5m")]);
        assert_eq!(s, "Messages in this channel will be deleted after 5m.");
        let s = t("pl", "status_info", &[("time", &"1h0m0s"), ("count", &10)]);
        assert_eq!(s, "Czas: 1h0m0s, maks. liczba wiadomości: 10.");
    }

    #[test]
    fn values_are_not_expanded_twice() {
        let s = t("en", "admin_role_added", &[("name", &"{mention}")]);
        assert_eq!(s, "Role **{mention}** can now use bot commands.");
    }

    #[test]
    fn unknown_language_falls_back_to_english() {
        assert_eq!(
            t("xx", "unset_confirmation", &[]),
            t("en", "unset_confirmation", &[])
        );
    }

    #[test]
    fn missing_key_returns_key() {
        assert_eq!(t("en", "no_such_key", &[]), "no_such_key");
    }
}
