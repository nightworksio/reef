use reef_formats::{Change, Error};
use reef_model::{CatalogFiles, FormatId, Key, Syntax};

use crate::{content, golden};

fn catalog(path: &str) -> CatalogFiles {
    CatalogFiles {
        format: FormatId::Email,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Plain,
        front_matter: vec![],
        states: None,
        namespace: None,
    }
}

#[test]
fn real_files_are_kept() {
    golden::check(&catalog("lingo.dev/packages/cli/demo/mjml/{locale}/*.mjml"));
    golden::check(&catalog("touca/api/templates/**/*.mjml"));
    golden::check(&catalog(
        "django-allauth/allauth/templates/account/email/*.txt",
    ));
}

const MJML: &str = "mail/{locale}/welcome.mjml";
const TEXT: &str = "mail/{locale}/welcome.txt";

fn dutch(pattern: &str) -> (CatalogFiles, String) {
    (catalog(pattern), pattern.replace("{locale}", "nl"))
}

fn read(pattern: &str, text: &str) -> Vec<(String, String)> {
    let (files, path) = dutch(pattern);
    content::read(&files, &path, text)
}

fn put(pattern: &str, text: &str, texts: &[(&str, &str)]) -> Result<String, Error> {
    let (files, path) = dutch(pattern);
    content::put(&files, &path, text, texts)
}

fn error(pattern: &str, text: &str) -> String {
    let (files, path) = dutch(pattern);
    match content::messages(&files, &path, text) {
        Err(error) => error.to_string(),
        Ok(messages) => panic!("{text:?} is read: {messages:?}"),
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(key, text)| ((*key).to_owned(), (*text).to_owned()))
        .collect()
}

const TEMPLATE: &str = r#"<mjml>
  <mj-head>
    <mj-title>Welcome, {{ name }}</mj-title>
    <mj-preview>Your account is ready</mj-preview>
    <mj-style>.x { color: red; }</mj-style>
    <mj-attributes><mj-text>Never read</mj-text></mj-attributes>
  </mj-head>
  <mj-body>
    <mj-section>
      <mj-column>
        <mj-image src="logo.png" alt="The &quot;logo&quot;" />
        <mj-image src="spacer.png" />
        <mj-text>
          Hello <b>{{ name }}</b>,
          welcome &amp; enjoy.
        </mj-text>
        <mj-text>
          <h1>A heading</h1>
          <p>One <a href="https://x.y">link</a> and <code>a &lt; b</code>.<br/>Next</p>
          <ul><li>First</li><li>Second</li></ul>
          <!-- a comment -->
        </mj-text>
        <mj-button href="{{ url }}">Start @lang('x') now</mj-button>
        <mj-text>   </mj-text>
        <mj-raw><p>Raw</p></mj-raw>
      </mj-column>
    </mj-section>
  </mj-body>
</mjml>
"#;

#[test]
fn mjml_is_read_by_its_parts() {
    assert_eq!(
        read(MJML, TEMPLATE),
        pairs(&[
            ("title", "Welcome, {1}"),
            ("preheader", "Your account is ready"),
            ("1", "The \"logo\""),
            ("2", "Hello {1}{2}{3}, welcome & enjoy."),
            ("3", "A heading"),
            ("4", "One {1}link{2} and {3}.{4}Next"),
            ("5", "First"),
            ("6", "Second"),
            ("7", "Start {1} now"),
        ])
    );
}

#[test]
fn mjml_is_written_as_the_template_was() {
    let written = put(
        MJML,
        TEMPLATE,
        &[
            ("title", "Welkom, {1}"),
            ("1", "Het \"logo\" & <zo>"),
            ("2", "Hallo {1}{2}{3}, welkom & veel plezier ermee."),
            ("4", "Een {1}link{2} en {3}.{4}Volgende <x>"),
        ],
    )
    .expect("it is written");
    let expected = TEMPLATE
        .replace("Welcome, {{ name }}", "Welkom, {{ name }}")
        .replace("The &quot;logo&quot;", "Het &quot;logo&quot; &amp; &lt;zo>")
        .replace(
            "Hello <b>{{ name }}</b>,\n          welcome &amp; enjoy.",
            "Hallo <b>{{ name }}</b>,\n          welkom &amp; veel\n          plezier ermee.",
        )
        .replace("One <a", "Een <a")
        .replace(">link</a> and", ">link</a> en")
        .replace("<br/>Next", "<br/>Volgende &lt;x>");
    assert_eq!(written, expected);
    // A template that writes `&gt;` and ends its lines with `\r\n` has them
    // written so.
    let text = "<mjml><mj-text>\r\n  a &gt; b\r\n  c\r\n</mj-text></mjml>";
    assert_eq!(
        put(MJML, text, &[("1", "d > e f")]).expect("it is written"),
        "<mjml><mj-text>\r\n  d &gt; e\r\n  f\r\n</mj-text></mjml>"
    );
    // HTML does not keep a line's end: a text that has one is not read back.
    assert_eq!(
        content::refused(put(MJML, text, &[("1", "d\ne")]), "1"),
        "the text would not be read back as itself: it changes the document around it"
    );
}

#[test]
fn of_several_titles_the_last_is_the_templates() {
    let head = |last: &str| {
        format!(
            "<mjml><mj-head><mj-title>A</mj-title><mj-preview>B</mj-preview>\
             <mj-title>C</mj-title><mj-preview>{last}</mj-preview></mj-head></mjml>"
        )
    };
    let path = "emails/{locale}/a.mjml";
    assert_eq!(
        read(path, &head("D")),
        pairs(&[("title", "C"), ("preheader", "D")])
    );
    let written = put(path, &head("D"), &[("preheader", "E")]).expect("it is written");
    assert_eq!(written, head("E"));
    assert_eq!(read(path, &head("")), pairs(&[("title", "C")]));
}

#[test]
fn what_mjml_cannot_hold_is_refused() {
    // In a text, between its words and after a placeholder, and in an `alt`.
    for (key, text) in [
        ("3", "a\u{1} b"),
        ("2", "Hallo {1}{2}{3} b\u{1}"),
        ("1", "Het \u{1}"),
    ] {
        assert_eq!(
            content::refused(put(MJML, TEMPLATE, &[(key, text)]), key),
            "U+0001 is a character XML cannot hold"
        );
    }
}

#[test]
fn what_is_not_mjml_is_an_error() {
    assert_eq!(
        error(MJML, "<mjml>\n<mj-text>a</mj-body>"),
        "line 2: this is not MJML: an end tag does not close the element that is open"
    );
}

const PLAIN: &str = "Subject: Welcome to {{ site }}\r\npreheader: Your account\r\n\r\n\
    Hello {{ name }},\r\n\r\nPlease confirm at https://example.com/confirm?k={{ key }}.\r\n\
    Thanks,\r\n  The team\r\n\r\n{% if x %}@lang('a') {!! raw !!} {# note #} <%= y %> *|FNAME|* \
    @endif mail@example.com @if ($a) b@foo(x) {{-- c --}} {{{ d }}} @custom (x) @unclosed( @{% end\r\n";

#[test]
fn plain_text_is_read_by_its_paragraphs() {
    assert_eq!(
        read(TEXT, PLAIN),
        pairs(&[
            ("subject", "Welcome to {1}"),
            ("preheader", "Your account"),
            ("1", "Hello {1},"),
            ("2", "Please confirm at {1}{2}.\nThanks,\n  The team"),
            (
                "3",
                "{1}{2} {3} {4} {5} {6} {7} mail@example.com {8} b@foo(x) {9} {10} @custom (x) \
                 @unclosed( @{% end",
            ),
        ])
    );
    assert_eq!(
        put(
            TEXT,
            PLAIN,
            &[
                ("2", "Bevestig op {1}{2}.\nBedankt,\n  Het team"),
                ("subject", "Welkom op {1}")
            ]
        )
        .expect("it is written"),
        PLAIN
            .replace("Subject: Welcome to", "Subject: Welkom op")
            .replace("Please confirm at", "Bevestig op")
            .replace("Thanks,\r\n  The team", "Bedankt,\r\n  Het team")
    );
    assert_eq!(read(TEXT, "Only\n\n\n"), pairs(&[("1", "Only")]));
    // A header is said once: a second is text.
    assert_eq!(
        read(TEXT, "Subject: A\nSubject: B\n"),
        pairs(&[("subject", "A"), ("1", "Subject: B")])
    );
}

#[test]
fn a_text_is_laid_out_from_where_its_line_starts() {
    // Its first line has what is before it on the line too.
    assert_eq!(
        put(
            MJML,
            "<mjml><mj-text>bb cc\ndd ee</mj-text></mjml>",
            &[("1", "aa bb cc dd ee ff gg hh ii jj")]
        ),
        Ok("<mjml><mj-text>aa bb\ncc dd ee ff gg hh ii\njj</mj-text></mjml>".to_owned())
    );
    // And a new line is indented as the paragraph's first is.
    assert_eq!(
        put(TEXT, "a\n\n  b\n\nc\n", &[("2", "x\ny"), ("3", "d")]),
        Ok("a\n\n  x\n  y\n\nd\n".to_owned())
    );
}

#[test]
fn an_address_ends_where_the_text_goes_on() {
    assert_eq!(
        read(
            TEXT,
            "See <http://a.b/c>, 'https://d' or http://e/{{ f }}g, ahttp://h."
        ),
        pairs(&[("1", "See <{1}>, '{2}' or {3}{4}g, ahttp://h.")])
    );
}

#[test]
fn an_html_template_is_not_read() {
    assert_eq!(
        error(TEXT, "Hi\n<!DOCTYPE html>\n<html></html>"),
        "line 2: this is an HTML template, and Reef reads MJML and plain text"
    );
}

#[test]
fn a_template_is_not_changed_but_in_its_messages() {
    let (files, path) = dutch(TEXT);
    let dutch = content::language(&files, &path);
    let remove = Change::Remove {
        locale: dutch.clone(),
        key: Key::new("1"),
    };
    assert_eq!(
        content::refused(content::write(&files, &path, "a\n", &[remove]), "1"),
        "a block of a document is not taken out alone: the document takes its source's shape"
    );
    content::file(&files, &path, "a\n", |format, file| {
        assert_eq!(format.start(file, &dutch), "a\n");
        assert_eq!(format.empty(&dutch, &dutch), "");
    });
}
