use reef_formats::{Place, places};
use reef_model::{CatalogFiles, FormatId, Project, Syntax};

/// The files of a catalog, and the language of each.
fn found(catalog: &CatalogFiles, files: &[&str]) -> Vec<Place> {
    let project = Project {
        source: "en".parse().expect("it is a tag"),
        locales: ["nl", "pt-BR", "he"]
            .map(|locale| locale.parse().expect("it is a tag"))
            .to_vec(),
        catalogs: vec![],
        roots: vec![],
    };
    let files: Vec<String> = files.iter().map(|file| (*file).to_owned()).collect();
    places(&project, catalog, &files)
}

fn catalog(format: FormatId, path: &str) -> CatalogFiles {
    CatalogFiles {
        format,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Plain,
        namespace: None,
        front_matter: vec![],
        states: None,
    }
}

fn written(places: &[Place]) -> Vec<String> {
    places
        .iter()
        .map(|place| format!("{} {}", place.locale, place.path))
        .collect()
}

#[test]
fn a_path_leads_to_the_files_of_the_projects_languages() {
    let laravel = catalog(
        FormatId::LaravelPhp,
        "Modules/*/Resources/lang/{locale}/*.php",
    );
    let files = [
        "Modules/Tax/Resources/lang/en/page.php",
        "Modules/Tax/Resources/lang/pt_BR/page.php",
        "Modules/Tax/Resources/lang/de/page.php",
        "Modules/Tax/Resources/lang/vendor/page.php",
        "Modules/Tax/Resources/lang/nl/deep/page.php",
        "Modules/Tax/Deep/Resources/lang/nl/page.php",
        "Modules/Tax/Resources/lang/nl/page.json",
        "app/Modules/Tax/Resources/lang/nl/page.php",
    ];
    assert_eq!(
        written(&found(&laravel, &files)),
        [
            "en Modules/Tax/Resources/lang/en/page.php",
            "pt-BR Modules/Tax/Resources/lang/pt_BR/page.php",
        ]
    );
}

#[test]
fn a_language_is_found_within_a_name() {
    let arb = catalog(FormatId::Arb, "lib/*_{locale}.arb");
    let files = ["lib/app_pt_BR.arb", "lib/app_en.arb", "lib/app.arb"];
    assert_eq!(
        written(&found(&arb, &files)),
        ["pt-BR lib/app_pt_BR.arb", "en lib/app_en.arb"]
    );
}

#[test]
fn two_stars_are_any_directories_or_none() {
    let markdown = catalog(FormatId::Markdown, "docs/{locale}/**/*.md");
    let files = [
        "docs/nl/a.md",
        "docs/nl/b/c/a.md",
        "docs/nl/a.txt",
        "docs/nla.md",
    ];
    assert_eq!(
        written(&found(&markdown, &files)),
        ["nl docs/nl/a.md", "nl docs/nl/b/c/a.md"]
    );
    let everything = catalog(FormatId::Markdown, "docs/{locale}/**");
    assert_eq!(
        written(&found(&everything, &["docs/nl/b/c/a.md"])),
        ["nl docs/nl/b/c/a.md"]
    );
    let before = catalog(FormatId::Markdown, "**/lang/{locale}.md");
    let files = ["lang/nl.md", "a/b/lang/nl.md", "a/slang/nl.md"];
    assert_eq!(
        written(&found(&before, &files)),
        ["nl lang/nl.md", "nl a/b/lang/nl.md"]
    );
}

#[test]
fn a_file_that_names_no_language_is_the_sources() {
    let strings = catalog(FormatId::Xcstrings, "*.xcstrings");
    assert_eq!(
        written(&found(&strings, &["Localizable.xcstrings"])),
        ["en Localizable.xcstrings"]
    );
}

#[test]
fn a_translation_is_beside_its_source() {
    let android = CatalogFiles {
        source: Some("*/res/values/strings.xml".to_owned()),
        ..catalog(FormatId::Android, "*/res/values-{locale}/strings.xml")
    };
    // `iw` is how Android has always spelled Hebrew.
    let files = [
        "app/res/values/strings.xml",
        "app/res/values-iw/strings.xml",
    ];
    let places = found(&android, &files);
    assert_eq!(
        written(&places),
        [
            "en app/res/values/strings.xml",
            "he app/res/values-iw/strings.xml",
        ]
    );
    let brazil = "pt-BR".parse().expect("it is a tag");
    for place in places {
        assert_eq!(
            place.translated(&android, &brazil).as_deref(),
            Some("app/res/values-pt-rBR/strings.xml")
        );
    }
}

#[test]
fn a_path_says_the_group_and_the_module() {
    let said = |path: &str| {
        let locale = "en".parse().expect("it is a tag");
        let pattern = path.replace("/en", "/{locale}");
        let places = found(&catalog(FormatId::LaravelPhp, &pattern), &[path]);
        let [place] = places.as_slice() else {
            panic!("{path} is one file");
        };
        assert_eq!(
            place
                .translated(&catalog(FormatId::I18next, &pattern), &locale)
                .as_deref(),
            Some(path)
        );
        (place.group().map(str::to_owned), place.module())
    };
    let both = |group: &str, module: &str| (Some(group.to_owned()), Some(module.to_owned()));
    let group = |group: &str| (Some(group.to_owned()), None);
    assert_eq!(said("lang/en/auth.php"), group("auth"));
    assert_eq!(said("lang/en/admin/auth.php"), group("admin/auth"));
    assert_eq!(said("lang/en/LICENSE"), group("LICENSE"));
    assert_eq!(said("backend/resources/lang/en/auth.php"), group("auth"));
    assert_eq!(said("lang/en.json"), (None, None));
    assert_eq!(
        said("Modules/OpenBanking/Resources/lang/en/page.php"),
        both("page", "openbanking")
    );
    assert_eq!(said("packages/tax/lang/en/page.php"), both("page", "tax"));
    assert_eq!(said("lang/vendor/courier/en/a.php"), both("a", "courier"));
    // Laravel looks for a package's own in the directory of its namespace, as
    // it is written.
    assert_eq!(said("lang/vendor/MailKit/en/a.php"), both("a", "MailKit"));
}

#[test]
fn a_path_that_names_the_language_twice_is_written_with_the_other_in_both() {
    let twice = catalog(FormatId::I18next, "{locale}/**/*.{locale}.json");
    let places = found(&twice, &["nl/a/b/app.nl.json", "nl/app.de.json"]);
    assert_eq!(written(&places), ["nl nl/a/b/app.nl.json"]);
    let hebrew = "he".parse().expect("it is a tag");
    assert_eq!(
        places[0].translated(&twice, &hebrew).as_deref(),
        Some("he/a/b/app.he.json")
    );
}

#[test]
fn a_path_no_wildcard_of_this_one_fits_leads_nowhere() {
    let deep = catalog(FormatId::Markdown, "docs/{locale}/**/*.md");
    let places = found(&deep, &["docs/nl/a/b.md"]);
    let flat = catalog(FormatId::Markdown, "docs/{locale}/*.md");
    let hebrew = "he".parse().expect("it is a tag");
    assert_eq!(places[0].translated(&flat, &hebrew), None);
}

#[test]
fn a_file_two_catalogs_lead_to_is_of_the_one_that_says_more_of_its_path() {
    let named = |path: &str, namespace: &str| CatalogFiles {
        namespace: Some(namespace.to_owned()),
        ..catalog(FormatId::LaravelPhp, path)
    };
    let every = catalog(FormatId::LaravelPhp, "Modules/*/lang/{locale}/*.php");
    let dev = named("Modules/DevMode/lang/{locale}/*.php", "dev");
    let page = named("Modules/DevMode/lang/{locale}/page.php", "page");
    // As much is left open by this one as by the first, so both have it.
    let twin = named("Modules/*/lang/{locale}/*.php", "twin");
    let files = [
        "Modules/DevMode/lang/en/logs.php",
        "Modules/DevMode/lang/pt_BR/page.php",
        "Modules/Tax/lang/en/page.php",
    ]
    .map(str::to_owned);
    let found = |catalog: &CatalogFiles, catalogs: &[&CatalogFiles]| {
        let project = Project {
            source: "en".parse().expect("it is a tag"),
            locales: vec!["pt-BR".parse().expect("it is a tag")],
            catalogs: catalogs.iter().map(|&catalog| catalog.clone()).collect(),
            roots: vec![],
        };
        written(&places(&project, catalog, &files))
    };
    let (logs, own, tax) = (
        "en Modules/DevMode/lang/en/logs.php",
        "pt-BR Modules/DevMode/lang/pt_BR/page.php",
        "en Modules/Tax/lang/en/page.php",
    );
    // In whichever order they are written.
    for all in [[&every, &dev, &page], [&page, &dev, &every]] {
        assert_eq!(found(&every, &all), [tax]);
        assert_eq!(found(&dev, &all), [logs]);
        assert_eq!(found(&page, &all), [own]);
    }
    assert_eq!(found(&every, &[&every, &twin]), [logs, own, tax]);
    assert_eq!(found(&twin, &[&every, &twin]), [logs, own, tax]);
}

#[test]
fn a_place_says_what_its_wildcards_stand_for() {
    let of = |path: &str, file: &str| {
        found(&catalog(FormatId::LaravelPhp, path), &[file])[0]
            .open()
            .to_vec()
    };
    assert_eq!(
        of(
            "Modules/*/lang/{locale}/*.php",
            "Modules/Tax/lang/nl/page.php"
        ),
        ["Tax", "page"]
    );
    assert_eq!(of("lang/{locale}.php", "lang/nl.php"), [""; 0]);
}
