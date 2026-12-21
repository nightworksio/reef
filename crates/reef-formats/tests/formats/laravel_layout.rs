//! How a Laravel lang file keeps its layout, its comments and its escapes where
//! a key is put in or taken out.

use crate::laravel_php::{each, put, remove, texts};

#[test]
fn a_key_written_very_many_times_is_not_taken_out() {
    let copies =
        |count: usize| format!("<?php return [\n{}];\n", "    'a' => 'A',\n".repeat(count));
    assert_eq!(
        each(&copies(100), vec![remove("a.a")]),
        ["<?php return [];\n"]
    );
    assert_eq!(
        each(&copies(101), vec![remove("a.a")]),
        ["`a.a` cannot be written: it is written too many times to be taken out"]
    );
}

#[test]
fn a_new_key_is_aligned_only_where_the_others_are() {
    // Two keys of one length say nothing of a column, nor does one key of an
    // order.
    assert_eq!(
        each(
            "<?php return [\n    'ab'  => 'A',\n    'cd'  => 'C',\n];\n",
            vec![put("a.e", "E")]
        ),
        ["<?php return [\n    'ab'  => 'A',\n    'cd'  => 'C',\n    'e' => 'E',\n];\n"]
    );
    assert_eq!(
        each(
            "<?php return [\n    'b' => 'B',\n];\n",
            vec![put("a.a", "A")]
        ),
        ["<?php return [\n    'b' => 'B',\n    'a' => 'A',\n];\n"]
    );
    // An arrow with a comment beside it is not one to write another like.
    for arrow in ["/* c */=>", "=>/* c */"] {
        let text = format!("<?php return ['a'{arrow}'A', 'b' => 'B'];");
        assert_eq!(
            each(&text, vec![put("a.c", "C")]),
            [format!(
                "<?php return ['a'{arrow}'A', 'b' => 'B', 'c' => 'C'];"
            )]
        );
    }
}

#[test]
fn what_is_between_two_keys_on_one_line_is_not_written_twice() {
    assert_eq!(
        each(
            "<?php return ['a' => 'A', /* b */ 'b' => 'B'];",
            vec![put("a.c", "C")]
        ),
        ["<?php return ['a' => 'A', /* b */ 'b' => 'B', 'c' => 'C'];"]
    );
    assert_eq!(
        each(
            "<?php return ['a' => 'A',\t'b' => 'B'];",
            vec![put("a.c", "C")]
        ),
        ["<?php return ['a' => 'A',\t'b' => 'B',\t'c' => 'C'];"]
    );
}

#[test]
fn a_comma_is_found_after_every_kind_of_comment() {
    for comment in [
        "// a, b\n    ",
        "# a, b\n    ",
        "/* a, b */",
        "/**/ /* // */ # */\n  // x\n",
    ] {
        let text = format!("<?php return [\n    'a' => 'A' {comment},\n];\n");
        assert_eq!(
            each(&text, vec![put("a.b", "B")]),
            [format!(
                "<?php return [\n    'a' => 'A' {comment},\n    'b' => 'B',\n];\n"
            )]
        );
    }
    for comment in ["// b", "# b", "/* b */", "/* b */ // c"] {
        let text = format!("<?php return [\n    'a' => 'A', {comment}\n    'c' => 'C',\n];\n");
        assert_eq!(
            each(&text, vec![remove("a.a")]),
            ["<?php return [\n    'c' => 'C',\n];\n"],
            "{comment}"
        );
    }
}

#[test]
fn only_the_comment_right_above_a_key_is_its_own() {
    let text = |above: &str| {
        format!("<?php return [\n    'a' => 'A',\n{above}    'b' => 'B',\n    'c' => 'C',\n];\n")
    };
    for (above, left) in [
        ("    /** b */\n", ""),
        ("    /* b */\n", "    /* b */\n"),
        ("    /** a */ /* b */\n", "    /** a */ /* b */\n"),
        ("    /** a */\n    /** b */\n", "    /** a */\n"),
        ("    /** a */\n    // b\n", "    /** a */\n    // b\n"),
    ] {
        let without = format!("<?php return [\n    'a' => 'A',\n{left}    'c' => 'C',\n];\n");
        assert_eq!(
            each(&text(above), vec![remove("a.b")]),
            [without],
            "{above}"
        );
    }
}

#[test]
fn an_apostrophe_is_written_as_the_file_writes_it() {
    let text = |own: &str| format!("<?php return ['a' => 'A', 'b' => 'B', 'c' => {own}];");
    for (own, new) in [
        ("\"it's\"", "\"don't\""),
        ("\"its\"", "'don\\'t'"),
        ("\"it's\", 'd' => \"its\"", "\"don't\""),
    ] {
        let expected = text(&format!("{own}, 'e' => {new}"));
        assert_eq!(each(&text(own), vec![put("a.e", "don't")]), [expected]);
    }
}

#[test]
fn every_escape_is_kept_where_the_text_around_it_changes() {
    // Each is written otherwise than Reef would, so what is kept shows.
    let escapes = r"\x41\n\t\r\v\e\f\\\$\x4g\101\1018\7\541\u{e9}\q\u41}\xg";
    let said = "A\n\t\r\u{b}\u{1b}\u{c}\\$\u{4}gAA8\u{7}aé\\q\\u41}\\xg";
    let text = format!("<?php return ['a' => \"{escapes}\"];");
    assert_eq!(texts("lang/nl/a.php", &text), [format!("a.a = {said}")]);
    assert_eq!(
        each(
            &text,
            vec![
                put("a.a", &format!("{said}!")),
                put("a.a", &format!("!{said}")),
                put("a.a", &format!("{said}{said}")),
            ]
        ),
        [
            format!("<?php return ['a' => \"{escapes}!\"];"),
            format!("<?php return ['a' => \"!{escapes}\"];"),
            format!(
                "<?php return ['a' => \"{escapes}{}\"];",
                r"A\n\t\r\u{b}\u{1b}\u{c}\\\$\u{4}gAA8\u{7}aé\\q\\u41}\\xg"
            ),
        ]
    );
    // A character that is there twice and goes once, and one beside another.
    assert_eq!(
        each(
            r#"<?php return ['a' => "\x41\x41"];"#,
            vec![put("a.a", "A"), put("a.a", "ABA")]
        ),
        [
            r#"<?php return ['a' => "\x41"];"#,
            r#"<?php return ['a' => "\x41B\x41"];"#,
        ]
    );
    // Beside `\x4`, a digit would be part of it.
    assert_eq!(
        each(
            r#"<?php return ['a' => "\x4"];"#,
            vec![put("a.a", "\u{4}1")]
        ),
        [r#"<?php return ['a' => "\u{4}1"];"#]
    );
    // A byte that is no character on its own.
    assert_eq!(
        each(
            r#"<?php return ['a' => "\xc3\xa9 \x41"];"#,
            vec![put("a.a", "é B")]
        ),
        [r#"<?php return ['a' => "é B"];"#]
    );
}
