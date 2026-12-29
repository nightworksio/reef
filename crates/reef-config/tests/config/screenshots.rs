//! `[screenshots]`, and its presets.

use crate::{LEAST, config};

fn mistakes(more: &str) -> Vec<String> {
    let text = format!("{LEAST}\n[screenshots]\n{more}\n");
    let errors = reef_config::read("reef.toml", &text).unwrap_err();
    let mistakes = errors.mistakes.iter();
    mistakes
        .map(|mistake| format!("{}; {}", mistake.what, mistake.fix))
        .collect()
}

#[test]
fn no_picture_goes_to_an_engine_unless_it_is_said() {
    let preset = config(LEAST).screenshots;
    assert!(!preset.send);
    assert_eq!(preset.base_url, None);
    assert_eq!(preset.pages, ["/"]);
    assert_eq!((preset.browser.as_str(), preset.margin), ("chrome", 48));
    assert_eq!(preset.viewport, "1280x800");
    let set = config(&format!(
        "{LEAST}\n[screenshots]\nbase_url = \"https://app.example\"\npages = [\"/a\"]\n\
         steps = \"steps.json\"\nbrowser = \"firefox\"\nviewport = \"390x844\"\n\
         margin = 1024\nsend = true\n"
    ))
    .screenshots;
    assert!(set.send);
    assert_eq!(set.steps.as_deref(), Some("steps.json"));
}

#[test]
fn a_value_the_browser_is_not_given_is_named() {
    for url in [
        "app.example",
        "https://",
        "http://a:b@app.example",
        "http://a/?b",
    ] {
        let said = mistakes(&format!("base_url = \"{url}\""));
        assert_eq!(
            said,
            ["it is not where an app runs; write its address alone, as `http://127.0.0.1:8000`"],
            "{url}"
        );
    }
    assert_eq!(
        mistakes("pages = [\"/\", \"login\"]"),
        ["`login` is no path of the app; start it with `/`"]
    );
    assert_eq!(
        mistakes("browser = \"safari\""),
        ["`safari` is no browser that is driven; write `chrome`, `chromium`, `edge` or `firefox`"]
    );
    for viewport in ["1280", "0x800", "1280x", "ax800"] {
        let said = mistakes(&format!("viewport = \"{viewport}\""));
        assert_eq!(
            said,
            [format!(
                "`{viewport}` is no width and height; write both in pixels, as `1280x800`"
            )]
        );
    }
    assert_eq!(
        mistakes("margin = 1025"),
        ["1025 pixels are more than a picture has; write 1024 at most"]
    );
}
