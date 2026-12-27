//! Blade templates: where the PHP is, and what is passed over.

use reef_config::{Framework, Scan};
use reef_scan::{Scanned, Settings, Written};

/// What a scan finds in the view `text`.
pub fn view(text: &str) -> Scanned {
    let settings = Settings::of(&[Framework::Laravel, Framework::Blade], &Scan::default());
    reef_scan::scan(&settings, "resources/views/a.blade.php", text).unwrap()
}

/// The keys found in the view `text`, with what was not read.
fn keys(text: &str) -> (Vec<String>, Vec<String>) {
    let found = view(text);
    let keys = found.usages.iter().map(|usage| match &usage.key {
        Written::Literal(key) => format!("{} {key}", usage.call),
        written => format!("{} ~{}", usage.call, written.pattern()),
    });
    let problems = found.problems.iter().map(|problem| {
        format!(
            "{}:{} {}: {}",
            problem.at.position.line, problem.at.position.column, problem.code, problem.message
        )
    });
    (keys.collect(), problems.collect())
}

#[test]
fn what_is_not_closed_is_read_as_far_as_it_goes() {
    for (text, found, problem) in [
        (
            "{{ __('a.b')",
            "__ a.b",
            "1:1 syntax: nothing closes this echo",
        ),
        (
            "x {!! __('a.b')",
            "__ a.b",
            "1:3 syntax: nothing closes this echo",
        ),
        (
            "{{-- __('a.b')",
            "",
            "1:1 syntax: nothing closes this comment",
        ),
        // Blade writes it out as it is, closed or not.
        ("@{{ __('a.b')", "", ""),
        (
            "@verbatim {{ __('a.b') }}",
            "",
            "1:1 syntax: nothing closes this `@verbatim`",
        ),
        (
            "@php __('a.b');",
            "__ a.b",
            "1:1 syntax: nothing closes this `@php`",
        ),
        ("<?php echo __('a.b');", "__ a.b", ""),
    ] {
        let list = |text: &str| -> Vec<String> {
            let text = (!text.is_empty()).then(|| text.to_owned());
            text.into_iter().collect()
        };
        assert_eq!(keys(text), (list(found), list(problem)), "{text}");
    }
}

#[test]
fn a_directive_that_is_not_closed_is_said() {
    let (found, problems) = keys("<p>\n@lang('a.b'");
    assert_eq!(found, ["@lang a.b"]);
    assert_eq!(problems[0], "2:6 syntax: nothing closes this directive");
}

#[test]
fn a_comment_in_what_a_directive_is_given_is_passed_over() {
    let (found, problems) = keys(
        "@props([\n    'label', // The control's name (or none.\n    'hint' => __('a.hint'),\n])\n\
         <p>{{ __('a.b') }}</p>",
    );
    assert_eq!(found, ["__ a.hint", "__ a.b"]);
    assert_eq!(problems, Vec::<String>::new());
}

#[test]
fn a_comment_between_the_attributes_of_a_component_is_passed_over() {
    let (found, problems) = keys(
        "<x-button\n    {{-- submit()'s parameter > __('no.key') --}}\n    \
         :label=\"__('a.b')\"\n/>\n{{ __('c.d') }}",
    );
    assert_eq!(found, ["__ a.b", "__ c.d"]);
    assert_eq!(problems, Vec::<String>::new());
}

#[test]
fn every_kind_of_directive_holds_php() {
    let (found, problems) = keys(
        "@php(__('a.php'))\n\
         @for ($i = 0; $i < count(__('a.for')); $i++)\n\
         @forelse (__('a.list') as $item)\n\
         <?= __('a.short') ?>\n\
         @lang ('a.space')\n\
         @lang(\"a.(paren)\")\n\
         @lang('it\\'s.(a)')\n\
         @choice('a.choice', 2, ['n' => 1])\n\
         @lang\n\
         @ @( @@lang('a.escaped') x@lang('a.mail')\n\
         @include('partial', ['title' => __('a.included')])",
    );
    assert_eq!(
        found,
        [
            "__ a.php",
            "__ a.for",
            "__ a.list",
            "__ a.short",
            "@lang a.space",
            "@lang a.(paren)",
            "@lang it's.(a)",
            "@choice a.choice",
            "__ a.included",
        ]
    );
    assert_eq!(problems, Vec::<String>::new());
}

#[test]
fn a_directive_is_placed_where_it_is_written() {
    let found = view("<p>\n  @lang('a.b')</p>");
    let usage = &found.usages[0];
    assert_eq!((usage.at.position.line, usage.at.position.column), (2, 3));
    assert_eq!(
        usage.at.text("<p>\n  @lang('a.b')</p>"),
        Some("@lang('a.b')")
    );
    assert_eq!(usage.component.as_deref(), Some("a"));
}

#[test]
fn what_cannot_be_read_is_said_unless_it_is_a_directive_blade_may_not_know() {
    let (found, problems) = keys("<style>@media (max-width: 600px) {}</style>\n{{ $a ? }}");
    assert_eq!(found, Vec::<String>::new());
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("2:"), "{problems:?}");
}

#[test]
fn a_component_takes_php_in_its_bound_attributes() {
    let (found, _) = keys(
        "<x-alert :title=\"__('a.x')\" ::class=\"b\" data=x flag :y='__(\"a.single\")' title=\"{{ __('a.echo') }}\" />\n\
         <x-a :b=__('a.unquoted')>\n\
         <x:b :c=\"__('a.colon')\">\n\
         <x-a :b=\"__('a.unclosed')",
    );
    assert_eq!(
        found,
        [
            "__ a.x",
            "__ a.single",
            "__ a.echo",
            "__ a.unquoted",
            "__ a.colon",
            "__ a.unclosed"
        ]
    );
}

#[test]
fn a_directive_in_an_attribute_of_an_element_uses_the_key_it_is_given() {
    let (found, problems) = keys(
        "<p x-text=\"@js(__('a.b'))\" title='@lang(\"a.title\")'></p>\n\
         <a x-on:click=\"say(@js(__('a.said')))\"></a>\n\
         <i class=\"a @if($b) {{ __('a.class') }} @endif\"></i>",
    );
    assert_eq!(
        found,
        ["__ a.b", "@lang a.title", "__ a.said", "__ a.class"]
    );
    assert_eq!(problems, Vec::<String>::new());
    // Blade writes one in a component's out as the text it is.
    let (found, problems) = keys("<x-a x-text=\"@js(__('a.b'))\" />");
    assert_eq!((found.len(), problems.len()), (0, 0));
}

#[test]
fn the_text_of_a_page_mentions_no_key() {
    let found = view("<a>example.com</a>\n{{ $a['cart.title'] }}\n<x-a name=\"cart.pay\" />");
    let mentions = found.mentions.iter().map(|mention| mention.key.pattern());
    let mentions: Vec<String> = mentions.map(|pattern| pattern.to_string()).collect();
    assert_eq!(mentions, ["cart.title", "cart.pay"]);
    // Text alone between two echoes is the page's too, and a text of the
    // code is not, shown or without quotes.
    let found = view("{{ $a }}example.com{{ 'cart.title' }}<x-a name=cart.size />");
    let mentions = found.mentions.iter().map(|mention| mention.key.pattern());
    let mentions: Vec<String> = mentions.map(|pattern| pattern.to_string()).collect();
    assert_eq!(mentions, ["cart.title", "cart.size"]);
}
