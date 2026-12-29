use std::collections::BTreeMap;

use super::*;

const REEF: &str = r#"[project]
source = "en"
locales = ["nl"]

[[catalog]]
format = "laravel-php"
path = "lang/{locale}/*.php"
source = "lang/en/*.php"

[screenshots]
base_url = "http://127.0.0.1:8000/"
pages = ["/login", "/pay"]
steps = "steps.json"
"#;

const ENGLISH: &str = "<?php\n\nreturn [\n    'save' => 'Save',\n    'pay' => 'Pay :amount',\n];\n";

/// A project of one test, removed with it.
struct Made(PathBuf);

impl Made {
    fn new(test: &str, reef: &str) -> Self {
        let name = format!("reef-shots-{test}-{}", std::process::id());
        let root = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("lang/en")).unwrap();
        fs::write(root.join("reef.toml"), reef).unwrap();
        fs::write(root.join("lang/en/app.php"), ENGLISH).unwrap();
        Self(root)
    }

    fn run(&self, arguments: &[&str], browse: &Browse) -> Result<String, String> {
        let said = screenshots(&self.0, arguments, &Environment::default(), browse);
        said.map_err(|stopped| stopped.to_string())
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A browser that is not to be started.
fn none(_: &[String], _: &Environment) -> Browsed {
    panic!("no browser is started");
}

/// A run that writes `manifest` and a picture, and ends with `code`.
fn shooting(manifest: &'static str, code: u8) -> impl Fn(&[String], &Environment) -> Browsed {
    move |arguments, _| {
        let out = Path::new(&arguments[1]);
        fs::write(out.join(MANIFEST), manifest).unwrap();
        fs::write(out.join("page-0-text-0.png"), "png").unwrap();
        (code, "failed 1 /pay: too late".to_owned())
    }
}

/// Two texts of the first page: the second has no picture, and a third is of
/// no number here.
const SHOT: &str = r#"{"pages":[{"index":0,"texts":[
    {"name":"1","whole":true,"file":"page-0-text-0.png"},
    {"name":"2","whole":false,"skipped":"hidden"},
    {"name":"0","whole":true,"file":"x"},
    {"name":"other","whole":true,"file":"x"}]},{"index":1}]}"#;

#[test]
fn the_marked_texts_say_what_they_did_and_go_with_the_test_language() {
    let made = Made::new("mark", REEF);
    let said = made.run(&["--mark"], &none).unwrap();
    assert!(said.contains("Wrote lang/en_XA/app.php"), "{said}");
    assert!(
        said.contains("2 texts are marked. Run the app in `en-XA`"),
        "{said}"
    );
    assert!(said.contains("/.reef/screens/marks.json"), "{said}");
    let marked = fs::read_to_string(made.0.join("lang/en_XA/app.php")).unwrap();
    assert_ne!(marked, ENGLISH);
    let reading = lunarlight_textmark::read(&marked);
    assert_eq!(reading.plain(), ENGLISH);
    let names: Vec<&str> = reading
        .marks()
        .iter()
        .map(lunarlight_textmark::Mark::name)
        .collect();
    assert_eq!(names, ["1", "2"]);

    crate::pseudo::pseudo(&made.0, &["--remove"]).unwrap_or_else(|why| panic!("{why}"));
    assert!(!made.0.join("lang/en_XA/app.php").exists());
    assert!(!made.0.join(".reef/screens/marks.json").exists());
}

#[test]
fn each_text_a_page_shows_gets_its_picture() {
    let made = Made::new("shoot", REEF);
    made.run(&["--mark"], &none).unwrap();
    let said = made.run(&[], &shooting(SHOT, 0)).unwrap();
    assert_eq!(
        said,
        "1 of 2 texts have a picture. On no page that was visited:\n  app.pay"
    );
    let index = fs::read_to_string(made.0.join(".reef/screens/index.json")).unwrap();
    let index: BTreeMap<String, serde_json::Value> = serde_json::from_str(&index).unwrap();
    assert_eq!(index["app.save"]["page"], "/login");
    // A page that failed takes no picture away.
    let nothing = r#"{"pages":[]}"#;
    let why = made.run(&[], &shooting(nothing, 1)).unwrap_err();
    assert!(
        why.starts_with("not every page was shot.\nfailed 1 /pay"),
        "{why}"
    );
    assert!(why.contains("1 of 2 texts have a picture."), "{why}");
}

#[test]
fn the_browser_is_told_what_reef_toml_says() {
    let made = Made::new("told", REEF);
    made.run(&["--mark"], &none).unwrap();
    let root = made.0.clone();
    let told = move |arguments: &[String], environment: &Environment| {
        assert_eq!(arguments[0], "--out");
        assert_eq!(
            arguments[2..],
            [
                "--browser",
                "chrome",
                "--viewport",
                "1280x800",
                "--texts",
                "48",
                "--steps",
                &root.join("steps.json").to_string_lossy(),
                "--binary",
                "/opt/browser",
                "http://127.0.0.1:8000/login",
                "http://127.0.0.1:8000/pay",
            ]
        );
        let steps = r##"[{"go":"http://127.0.0.1:8000/"},{"fill":"#a","with":"APP_EMAIL"}]"##;
        fs::write(root.join("steps.json"), steps).unwrap();
        browse(arguments, environment)
    };
    let why = made.run(&["--binary", "/opt/browser"], &told).unwrap_err();
    // What is filled in is asked of the environment.
    let unset = "step 1 is filled with the variable APP_EMAIL, which is not set";
    let said = format!("no page was shot\nlunarlight-shots: {unset}");
    assert!(why.starts_with(&said), "{why}");
}

#[test]
fn what_stops_it_is_said() {
    let made = Made::new("stops", REEF);
    let why = made.run(&[], &none).unwrap_err();
    assert!(why.starts_with("no text is marked; run"), "{why}");
    let why = made.run(&["--all"], &none).unwrap_err();
    assert!(why.contains("usage: reef screenshots"), "{why}");
    made.run(&["--mark"], &none).unwrap();
    let why = made.run(&[], &shooting("{", 0)).unwrap_err();
    assert!(why.starts_with("what was shot cannot be read: "), "{why}");
    let gone = r#"{"pages":[{"index":0,"texts":[{"name":"1","whole":true,"file":"gone.png"}]}]}"#;
    let why = made.run(&[], &shooting(gone, 0)).unwrap_err();
    assert!(why.starts_with("gone.png cannot be read: "), "{why}");
    let out = r#"{"pages":[{"index":0,"texts":[{"name":"1","whole":true,"file":"../a.png"}]}]}"#;
    let why = made.run(&[], &shooting(out, 0)).unwrap_err();
    assert!(
        why.starts_with("../a.png is no picture of this run"),
        "{why}"
    );
    let bare = REEF.split("[screenshots]").next().unwrap();
    fs::write(made.0.join("reef.toml"), bare).unwrap();
    let why = made.run(&[], &none).unwrap_err();
    assert!(
        why.starts_with("it is not said where the app runs"),
        "{why}"
    );
}

#[test]
fn what_the_browser_writes_is_its_owners_alone_and_goes_with_the_run() {
    let shots = Shots::new().unwrap();
    let path = shots.0.clone();
    assert_ne!(path, Shots::new().unwrap().0);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
    // One that stands there is somebody else's, and is left as it is.
    let why = Shots::at(path.clone()).err().unwrap();
    assert!(
        why.starts_with("the pictures have no place to go: "),
        "{why}"
    );
    assert!(path.exists());
    drop(shots);
    assert!(!path.exists());
}

#[test]
fn a_long_list_of_texts_without_a_picture_is_cut() {
    let keys: Vec<Key> = (0..22).map(|key| Key::new(format!("k{key}"))).collect();
    let said = report(&Pictures::default(), &keys);
    assert!(said.starts_with("0 of 22 texts have a picture."), "{said}");
    assert!(said.ends_with("\n  k19\n  and 2 more"), "{said}");
    let said = report(&Pictures::default(), &keys[..20]);
    assert!(said.ends_with("\n  k19"), "{said}");
    assert_eq!(
        report(&Pictures::default(), &[]),
        "0 of 0 texts have a picture."
    );
}
