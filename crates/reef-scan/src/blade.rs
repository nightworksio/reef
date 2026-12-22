//! Blade templates: what a view is called.

/// The name of the view at `path`, as Laravel names it: `checkout.summary`
/// for `resources/views/checkout/summary.blade.php`, and `tax::page` for a
/// module's.
pub(crate) fn view(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.split('/').collect();
    let views = parts.iter().rposition(|part| *part == "views")?;
    let name = parts.get(views + 1..)?.join(".");
    let name = name.strip_suffix(".blade.php")?;
    let module = match parts.as_slice() {
        ["Modules", module, ..] if views > 1 => Some(module.to_lowercase()),
        _ => None,
    };
    Some(match module {
        Some(module) => format!("{module}::{name}"),
        None => name.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_is_named_as_laravel_names_it() {
        assert_eq!(
            view("resources/views/checkout/summary.blade.php").as_deref(),
            Some("checkout.summary")
        );
        assert_eq!(
            view("Modules/Tax/resources/views/page.blade.php").as_deref(),
            Some("tax::page")
        );
        assert_eq!(view("views/a.blade.php").as_deref(), Some("a"));
        assert_eq!(view("Modules/views/a.blade.php").as_deref(), Some("a"));
        assert_eq!(view("resources/reviews/a.blade.php"), None);
        assert_eq!(view("resources/views/a.php"), None);
    }
}
