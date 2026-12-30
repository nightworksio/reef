use lunarlight_files::{Below, Kept};
use lunarlight_testkit::{FakeFiles, answered};

use super::*;
use crate::project::Asked;

fn files(held: &[(&str, &str)]) -> FakeFiles {
    let files = FakeFiles::new();
    for (path, text) in held {
        let path = Below::new(path).unwrap();
        let written = files.write(&path, text.as_bytes().to_vec(), Kept::SHARED);
        answered(written).unwrap().unwrap();
    }
    files
}

fn taken(key: &str, whole: bool, png: &str) -> Taken {
    Taken {
        key: Key::new(key),
        page: "/login".to_owned(),
        whole,
        png: png.as_bytes().to_vec(),
    }
}

fn keep(files: &FakeFiles, taken: Vec<Taken>, every: bool) -> Pictures {
    answered(Pictures::keep(files, taken, every))
        .unwrap()
        .unwrap()
}

/// The pictures there are, but for the index.
fn pngs(files: &FakeFiles) -> usize {
    let paths = files.paths();
    paths.iter().filter(|path| path.as_str() != INDEX).count()
}

#[test]
fn the_best_picture_of_a_text_is_kept_by_its_digest() {
    let files = files(&[]);
    let kept = keep(
        &files,
        vec![
            taken("a", false, "cut"),
            taken("a", true, "whole"),
            taken("a", true, "later"),
            taken("b", false, "cut"),
        ],
        true,
    );
    assert_eq!((kept.len(), kept.is_empty()), (2, false));
    let digest = Digest::of("whole").hex();
    let picture = kept.of(&Key::new("a")).unwrap();
    assert_eq!((picture.digest.as_str(), picture.whole), (&*digest, true));
    assert_eq!(picture.page, "/login");
    assert!(
        files
            .paths()
            .contains(&format!(".reef/screens/{digest}.png"))
    );

    // Their bytes are read only where they are asked for.
    let locale: Locale = "nl".parse().unwrap();
    for (whole, bytes) in [(false, None), (true, Some(b"whole".as_slice()))] {
        let read = answered(Pictures::read(&files, whole)).unwrap().unwrap();
        let shot = read.screenshot(&Key::new("a"), &locale).unwrap();
        assert_eq!(shot.media_type, "image/png");
        assert_eq!(shot.digest, digest);
        assert_eq!(shot.bytes.as_deref(), bytes);
        assert_eq!(read.screenshot(&Key::new("c"), &locale), None);
    }
}

#[test]
fn a_picture_is_read_by_its_digest_where_the_index_names_it() {
    let png = |files: &FakeFiles, digest: &str| answered(Pictures::png(files, digest)).unwrap();
    let kept = files(&[("secret.png", "s"), (".reef/screens/abc.png", "unnamed")]);
    let digest = Digest::of("whole").hex();
    assert_eq!(png(&kept, &digest), Ok(None));
    keep(&kept, vec![taken("a", true, "whole")], true);
    assert_eq!(png(&kept, &digest), Ok(Some(b"whole".to_vec())));
    // One the index does not name is none, there or not.
    assert_eq!(png(&kept, "abc"), Ok(None));
    assert_eq!(png(&kept, "../../secret"), Ok(None));
    // The index is a file anybody edits: what it names is no path either.
    let named = |digest: &str| {
        let index = format!(r#"{{"a":{{"digest":"{digest}","page":"/","whole":true}}}}"#);
        files(&[(INDEX, &index), ("secret.png", "s")])
    };
    let outside = "../../secret";
    assert_eq!(png(&named(outside), outside), Ok(None));
    // One that was removed is none, and an index that does not read is said.
    assert_eq!(png(&named("abc"), "abc"), Ok(None));
    let broken = png(&files(&[(INDEX, "{")]), "abc");
    assert!(broken.unwrap_err().contains("take the pictures again"));
}

#[test]
fn a_text_that_is_gone_from_the_app_loses_its_picture_where_every_page_was_shot() {
    let files = files(&[]);
    keep(
        &files,
        vec![taken("a", true, "1"), taken("b", true, "2")],
        true,
    );
    let some = keep(&files, vec![taken("a", true, "3")], false);
    assert_eq!((some.len(), pngs(&files)), (2, 2));
    // Those there are, are those the texts have.
    for text in ["3", "2"] {
        let path = format!("{SCREENS}/{}.png", Digest::of(text).hex());
        assert!(files.paths().contains(&path), "{text}");
    }
    let every = keep(&files, vec![taken("a", true, "3")], true);
    assert_eq!((every.len(), pngs(&files)), (1, 1));
}

#[test]
fn a_picture_that_was_removed_is_none_and_an_index_no_picture_is_read_by() {
    let index =
        |digest: &str| format!(r#"{{"a":{{"digest":"{digest}","page":"/","whole":true}}}}"#);
    let gone = files(&[(INDEX, &index("ab12"))]);
    let read = answered(Pictures::read(&gone, true)).unwrap().unwrap();
    let locale: Locale = "nl".parse().unwrap();
    assert_eq!(
        read.screenshot(&Key::new("a"), &locale).unwrap().bytes,
        None
    );

    // An index somebody wrote leads to no other file, and removes none.
    let out = files(&[(INDEX, &index("../../reef")), (".reef/reef.png", "x")]);
    let why = answered(Pictures::read(&out, true)).unwrap().unwrap_err();
    assert!(why.ends_with("a digest in it names no picture"), "{why}");
    keep(&out, Vec::new(), true);
    assert!(out.paths().contains(&".reef/reef.png".to_owned()));

    let broken = files(&[(INDEX, "[")]);
    let why = answered(Pictures::read(&broken, false))
        .unwrap()
        .unwrap_err();
    assert!(why.ends_with("take the pictures again"), "{why}");
}

#[test]
fn pictures_are_read_for_a_language_shown_them_and_for_no_other() {
    assert!(Pictures::default().is_empty());
    let toml = "[project]\nsource = \"en\"\nlocales = [\"nl\", \"uk\"]\n\n\
                [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n\n\
                [context]\nlevel = 2\n\n[context.locale.uk]\nlevel = 3\n";
    let config = reef_config::read("reef.toml", toml).unwrap();
    let asked = |locale: &str| Asked {
        locales: vec![locale.parse().unwrap()],
        ..Asked::default()
    };
    assert!(!asked("nl").wants_pictures(&config));
    assert!(asked("uk").wants_pictures(&config));
    assert!(Asked::default().wants_pictures(&config));
}

#[test]
fn the_marks_are_read_in_their_order() {
    let keys = answered(marks(&files(&[(MARKS, "[\"b\",\"a\"]")]))).unwrap();
    assert_eq!(keys, Ok(vec![Key::new("b"), Key::new("a")]));
    let why = answered(marks(&files(&[]))).unwrap().unwrap_err();
    assert!(why.starts_with("no text is marked; run"), "{why}");
    let why = answered(marks(&files(&[(MARKS, "{")])))
        .unwrap()
        .unwrap_err();
    assert!(
        why.ends_with("run `reef screenshots --mark` again"),
        "{why}"
    );
}
