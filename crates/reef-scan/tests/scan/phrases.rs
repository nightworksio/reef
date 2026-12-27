//! Texts the code shows without a translation, told and passed over.

use reef_config::{Framework, Hardcoded};
use reef_model::Locale;
use reef_scan::{Settings, scan};

/// The texts of the file at `path`, each with its line, as `[scan.hardcoded]`
/// with `set` looks for them in a project in English and Dutch.
fn told_by(set: &str, path: &str, text: &str) -> Vec<String> {
    let config = format!(
        "[project]\nsource = \"en\"\nlocales = [\"nl\", \"pt-BR\"]\n[scan.hardcoded]\n{set}\n"
    );
    let config = reef_config::read("reef.toml", &config).unwrap();
    let found = scan(&Settings::new(&config), path, text).unwrap();
    let phrases = found.phrases.iter();
    phrases
        .map(|phrase| {
            assert_eq!(phrase.file, path);
            format!("{} {}", phrase.line, phrase.text)
        })
        .collect()
}

fn told(path: &str, text: &str) -> Vec<String> {
    told_by("", path, text)
}

const VIEW: &str = "resources/views/page.blade.php";

#[test]
fn the_text_of_a_blade_template_is_told_where_it_starts() {
    let view = "<h1 class=\"big bold\">\n    Your\n    account\n</h1>\n<p>{{ __('a.b') }}</p>\n\
                <p>Pay &amp; go</p>{{ 'Sent today' }} @lang('c.d') {{ $paid ? 'All paid' : __('e.f') }}\n\
                <b>{{ 'Due on ' . $day }}</b> @endrole Last words\n";
    assert_eq!(
        told(VIEW, view),
        [
            "2 Your account",
            "6 Pay & go",
            "6 Sent today",
            "6 All paid",
            "7 Due on",
            "7 Last words"
        ]
    );
}

#[test]
fn an_attribute_a_person_reads_is_told_a_bound_one_too() {
    let view = "<img alt=\"Our office\" src=\"office photo\" class=\"wide blue\">\n\
                <x-field label=\"Your name\" :hint=\"'As on your card'\" helperText=\"Never shared\"\n \
                :placeholder=\"$on ? 'Type here' : __('a.b')\" aria-label=\"Delete {{ $name }}\" />\n\
                <button wire:confirm=\"Are you sure?\" :title=\"open ? 'Close it' : 'Open it'\" title></button>\n\
                <x-card :title=\"['Fine print']\" :heading=\"__('a.b')\" subtitle=\"cards.sub\" />\n";
    assert_eq!(
        told(VIEW, view),
        [
            "1 Our office",
            "2 Your name",
            "2 As on your card",
            "2 Never shared",
            "3 Type here",
            "3 Delete …",
            "4 Are you sure?",
            "5 Fine print",
        ]
    );
    let page = "<input type=\"submit\" value=\"Send it\"><input type=\"text\" value=\"Some value\">\n\
                <input value=\"Other value\"><meta name=\"description\" content=\"All our bikes\">\n\
                <meta name=\"robots\" content=\"No index\"><meta property=\"og:title\" content=\"Our bikes\">";
    assert_eq!(
        told(VIEW, page),
        ["1 Send it", "2 All our bikes", "3 Our bikes"]
    );
}

#[test]
fn the_html_of_a_php_file_is_told_and_what_a_script_writes_is_not() {
    let page =
        "<h1>Your cart</h1>\n<?= 'Pay now' ?> <?= __('a.b') ?>\n<p title=\"Pay with <?= $x ?>\">";
    assert_eq!(
        told("public/cart.php", page),
        ["1 Your cart", "2 Pay now", "3 Pay with …"]
    );
    let script = "<?php echo 'All done now';";
    assert_eq!(told("bin/run.php", script), [""; 0]);
    // The same of a template that is no page, and of Rust.
    let worker = "const NAME = 'the shell' + {{ $version }};\n";
    assert_eq!(told("resources/views/worker.blade.php", worker), [""; 0]);
    let rust = "fn main() { println!(\"All done now\"); toast(\"Sent it\"); }";
    assert_eq!(told("src/main.rs", rust), [""; 0]);
    let mail = "@component('mail::message')\n# Your invoice\n@endcomponent\n";
    assert_eq!(told(VIEW, mail), ["2 # Your invoice"]);
    let other = "@include('mail::message')\nYour invoice\n";
    assert_eq!(told(VIEW, other), [""; 0]);
}

#[test]
fn the_text_of_jsx_and_of_a_vue_template_is_told() {
    let page = "export const Page = () => (\n  <main>\n    <h1>Your cart</h1>\n    \
                {empty ? 'Nothing yet' : t('a.b')}\n    <Field label={'Your name'} title={t('c')} />\n  \
                </main>\n);\nconst name = 'Some name';\n";
    assert_eq!(
        told("src/Page.tsx", page),
        ["3 Your cart", "4 Nothing yet", "5 Your name"]
    );
    let component = "<script setup>\nalert('Not yet');\nconst a = 'Some value';\n</script>\n\
                     <template>\n<p>{{ $t('a.b') }} Your cart</p>\n<a :title=\"`Go to ${name}`\" :alt=\"x\">x</a>\n\
                     </template>\n<style>.a { content: 'Not this'; }</style>\n";
    assert_eq!(
        told("src/Page.vue", component),
        ["2 Not yet", "6 Your cart", "7 Go to …"]
    );
}

#[test]
fn a_text_handed_to_a_call_that_shows_it_is_told() {
    let code = "<?php\nuse Illuminate\\Validation\\ValidationException;\n\
                return back()->with('status', 'Your cart is saved')->with('cart', 'Some cart');\n\
                $request->session()->flash('error', 'That went wrong');\n\
                Session::flash('info', 'All is well');\n\
                throw ValidationException::withMessages(['email' => ['That is no address', __('a.b')]]);\n\
                back()->withErrors(['name' => 'Give a name'])->with(...$both)->with($key, 'Some text');\n\
                Log::info('It was done'); throw new Exception('It went wrong');\n\
                $user->label('Some label'); $builder->with('Some relation');\n\
                $cart->$name('Some value');\n";
    assert_eq!(
        told("app/Cart.php", code),
        [
            "3 Your cart is saved",
            "4 That went wrong",
            "5 All is well",
            "6 That is no address",
            "7 Give a name"
        ]
    );
    let view = "@section('title', 'Your cart')\n@section('class', 'Wide page')\n";
    assert_eq!(told(VIEW, view), ["1 Your cart"]);
    let script = "confirm('Are you sure?'); window.alert('It is done'); toast.success('Saved it');\n\
                  this.$toast.error(`No ${name} found`); console.log('It was done'); toast.dismiss('That one');\n";
    assert_eq!(
        told("src/a.ts", script),
        [
            "1 Are you sure?",
            "1 It is done",
            "1 Saved it",
            "2 No … found"
        ]
    );
    // The same names are another's in PHP.
    let console = "<?php\nconfirm('Are you sure?');\n";
    assert_eq!(told("app/Console.php", console), [""; 0]);
}

#[test]
fn a_call_of_a_package_shows_a_text_where_the_file_imports_it() {
    let form = |import: &str| {
        format!(
            "<?php\nuse {import};\nTextInput::make('name')->label('Full name')\n  ->helperText('As on ' . $card)\
             ->placeholder(__('a.b'));\nSelect::make('Some name')->options(['a' => 'Small', 'b' => ['Big one']]);\n\
             Notification::make()->title('Saved it')->send(); Section::make('Your address');\n\
             TextInput::make('x')->label('Full name')->translateLabel();\n"
        )
    };
    let shown = [
        "3 Full name",
        "4 As on …",
        "5 Small",
        "5 Big one",
        "6 Saved it",
        "6 Your address",
    ];
    assert_eq!(
        told(
            "app/Form.php",
            &form("Filament\\Forms\\Components\\TextInput")
        ),
        shown
    );
    assert_eq!(
        told("app/Form.php", &form("\\Filament\\Forms\\Form")),
        shown
    );
    assert_eq!(told("app/Form.php", &form("App\\Filament\\Form")), [""; 0]);
    let notice = "<?php\nuse Illuminate\\Notifications\\Messages\\MailMessage;\n\
                  return (new MailMessage)->subject('Your order')->line('It is on its way.')\
                  ->action('Follow it', $url);\n";
    assert_eq!(
        told("app/Sent.php", notice),
        ["3 Your order", "3 It is on its way.", "3 Follow it"]
    );
    let mail = "<?php\nuse Illuminate\\Mail\\Mailables\\Envelope;\n\
                return new Envelope(from: 'Some one', subject: 'Your order');\n";
    assert_eq!(told("app/Mail.php", mail), ["3 Your order"]);
}

#[test]
fn what_is_no_text_for_a_person_is_passed_over() {
    let label = |text: &str| told(VIEW, &format!("<x-a label=\"{text}\" />"));
    for text in [
        "https://example.com/a",
        "you@example.com",
        "btn-a btn-b",
        "auth.failed",
        "user_id",
        "12:30",
        "&nbsp;&rarr;",
        "km",
        "of",
        "account:",
        "USD",
        "XXXX-XXXX",
        "Ctrl+.",
        "Ctrl+K",
        "CAMT.053",
        "GitHub",
        "x",
        "",
    ] {
        assert_eq!(label(text), [""; 0], "{text}");
    }
    for text in [
        "Save",
        "Save:",
        "“Save”",
        "E-mail",
        "Wi-Fi",
        "“C’est”",
        "保存",
        "保存する。",
        "SAVE IT",
        "of all",
        "12 Months",
        "Élan",
    ] {
        assert_eq!(label(text), [format!("1 {text}")], "{text}");
    }
}

#[test]
fn code_and_what_is_said_not_to_be_translated_are_passed_over() {
    let view = "<code>php artisan <!-- the --> serve it</code> <pre class=\"a\"><b>Some <i>code</i></b> in here</pre>\n\
                <kbd>Press this</kbd> <script>const a = 'Some text'; {{ 'In a script' }}</script>\n\
                <style>{{ 'In a style' }}</style> <!-- Not this {{ 'nor this' }} --> {{-- Nor that --}}\n\
                <span translate=\"no\">Acme <b>and</b> Sons</span> <span class=\"a font-mono\">Some code</span>\n\
                <i class=\"material-icons\">Shopping cart</i> <span translate=\"yes\">Told here</span>\n\
                @verbatim <p>Not this</p> @endverbatim @verbatim Not {{ this }} @endverbatim\n";
    assert_eq!(told(VIEW, view), ["5 Told here"]);
    // One that closes itself, or that has no end, takes no other text along.
    let view = "<x-code /><code/>Told here <br translate=\"no\"> <b>and here</b> <code>Not this";
    assert_eq!(told(VIEW, view), ["1 Told here", "1 and here"]);
    // The page ends in a tag.
    assert_eq!(told(VIEW, "Told here <code>Not this <b"), ["1 Told here"]);
    // What is left of a tag whose name is written by the page is no text.
    let view = "<b>Told here</b><{{ $level }} class=\"Some class\">{{ $title }}</{{ $level }}>";
    assert_eq!(told(VIEW, view), ["1 Told here"]);
}

#[test]
fn what_is_shown_where_a_key_has_no_text_is_passed_over() {
    let page = "const a = <p><Trans i18nKey=\"a.b\">Save <b>it</b> now</Trans> Told here</p>;\n";
    let settings =
        "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n[scan]\nframeworks = [\"i18next\"]\n";
    let config = reef_config::read("reef.toml", settings).unwrap();
    let found = scan(&Settings::new(&config), "src/a.tsx", page).unwrap();
    let texts: Vec<&str> = found.phrases.iter().map(|one| one.text.as_str()).collect();
    assert_eq!(texts, ["Told here"]);
    let component = "<template><p v-t=\"'a.b'\">Save it now</p><p>Told here</p></template>";
    assert_eq!(told("src/a.vue", component), ["1 Told here"]);
}

#[test]
fn a_directive_leaves_a_line_an_element_or_a_file_alone() {
    let view = "<p>Told one</p>\n{{-- reef-ignore -- a name --}}\n<div>\n  <p>Not this</p>\n  <div>Nor this</div>\n  \
                And not this\n</div>\n<p>Told two</p>\n<p>Not here</p> {{-- reef-ignore hardcoded --}}\n\
                <p>Told three</p> <!-- reef-ignore missing -->\n<!-- reef-disable -->\n<p>Not one</p>\n\
                <p>Not two</p>\n<!-- reef-enable -->\n<p>Told four</p>\n";
    assert_eq!(
        told(VIEW, view),
        ["1 Told one", "8 Told two", "10 Told three", "15 Told four"]
    );
    // The line alone is covered by one that trails it, whatever starts there.
    let view = "<x-a title=\"Not here\" {{-- reef-ignore --}}\n  label=\"Told here\" />";
    assert_eq!(told(VIEW, view), ["2 Told here"]);
    assert_eq!(
        told(
            VIEW,
            "<p>Not this</p>\n<p>Nor this</p>\n{{-- reef-ignore-file --}}"
        ),
        [""; 0]
    );
    let view =
        "<p>Told one</p>\n<!-- reef-disable hardcoded -->\n<p>Not this</p>\n<p>Nor this</p>\n";
    assert_eq!(told(VIEW, view), ["1 Told one"]);
    let code = "<?php\nclass A {\n  // reef-ignore -- for us alone\n  function a() {\n    \
                back()->with('status', 'Not this');\n  }\n  function b() {\n    // reef-ignore\n    \
                return back()\n      ->with('status', 'Nor this');\n  }\n  function c() {\n    // reef-ignore\n    \
                back()\n      ->with('status', 'Nor that');\n    back()\n      ->with('status', 'Told here');\n  }\n}\n";
    assert_eq!(told("app/A.php", code), ["17 Told here"]);
    let page = "const a = <p>\n  {/* reef-ignore-next-line */}\n  <b\n    title=\"Not this\">Nor this</b>\n  Told here\n</p>;\n";
    assert_eq!(told("src/a.tsx", page), ["5 Told here"]);
}

#[test]
fn a_file_of_one_language_is_a_translation_itself() {
    let page = "<p>Told here</p>";
    for path in [
        "resources/views/mails/en/paid.blade.php",
        "resources/views/nl/mails/paid.blade.php",
        "resources/views/pt_BR/paid.blade.php",
    ] {
        assert_eq!(told(path, page), [""; 0], "{path}");
        assert_eq!(told_by("presets = false", path, page), ["1 Told here"]);
    }
    for path in [
        "resources/views/de/paid.blade.php",
        "resources/views/nl.blade.php",
    ] {
        assert_eq!(told(path, page), ["1 Told here"], "{path}");
    }
}

#[test]
fn what_shows_a_text_is_set_beside_the_presets_or_in_their_place() {
    let view = "<x-a title=\"Not here\" data-hint=\"A hint\" /> <x-term>Some term</x-term> <code>Some code</code>\n\
                <x-b name=\"Some name\" text=\"Some text\" />";
    let set = "attributes = [\"dataHint\"]\nignore_elements = [\"x-term\"]\n\
               call = [{ name = \"<x-b text>\" }]\n";
    assert_eq!(
        told_by(set, VIEW, view),
        ["1 Not here", "1 A hint", "2 Some text"]
    );
    assert_eq!(
        told_by(&format!("presets = false\n{set}"), VIEW, view),
        ["1 A hint", "1 Some code", "2 Some text"]
    );
    let code = "<?php\nBanner::show('top', 'Your cart');\nnew Banner('Your list');\nbanner('Your name');\n\
                back()->with('status', 'Saved it');\n";
    let set =
        "presets = false\ncall = [{ name = \"Banner::show\", text = 1 }, { name = \"Banner\" }]\n";
    assert_eq!(
        told_by(set, "app/A.php", code),
        ["2 Your cart", "3 Your list"]
    );
    // Rust shows what is named, and nothing by itself.
    let set = "call = [{ name = \"toast\" }]\n";
    let rust = "fn main() { println!(\"All done now\"); toast(\"Sent it\"); }";
    assert_eq!(told_by(set, "src/main.rs", rust), ["1 Sent it"]);
}

#[test]
fn how_much_makes_a_text_is_set() {
    let view = "<p>Go</p><p>Save it</p><p>km</p><p>A 1234 5678</p>";
    assert_eq!(told(VIEW, view), ["1 Go", "1 Save it"]);
    assert_eq!(told_by("min_letters = 3", VIEW, view), ["1 Save it"]);
    assert_eq!(told_by("min_words = 2", VIEW, view), ["1 Save it"]);
    assert_eq!(
        told_by("lone_words = \"any\"", VIEW, view),
        ["1 Go", "1 Save it", "1 km"]
    );
    let view = "<p>Bay 12345678</p>";
    assert_eq!(told(VIEW, view), [""; 0]);
    assert_eq!(
        told_by("min_letter_share = 20", VIEW, view),
        ["1 Bay 12345678"]
    );
}

#[test]
fn a_file_or_a_project_may_be_left_out() {
    let view = "<p>Told here</p>";
    let set = "ignore = [\"**/admin/**\"]";
    assert_eq!(
        told_by(set, "resources/views/admin/a.blade.php", view),
        [""; 0]
    );
    assert_eq!(told_by(set, VIEW, view), ["1 Told here"]);
    assert_eq!(told_by("enabled = false", VIEW, view), [""; 0]);
    assert_eq!(
        told_by("[checks]\nhardcoded = \"off\"", VIEW, view),
        [""; 0]
    );
    // Without a config, it is looked for where that is asked.
    let settings = Settings::of(&[Framework::Blade], &reef_config::Scan::default());
    assert_eq!(scan(&settings, VIEW, view).unwrap().phrases, []);
    let english: Locale = "en".parse().unwrap();
    let settings = settings.looking_for(&Hardcoded::default(), &[&english]);
    let mut index = reef_scan::Index::new(&settings);
    index.add(VIEW, scan(&settings, VIEW, view).unwrap());
    assert_eq!(index.phrases()[0].text, "Told here");
}

#[test]
fn an_element_is_named_whole_where_its_name_has_a_colon() {
    let component = "<template><svg:text v-t=\"'a.b'\" /></template>";
    let settings = Settings::of(&[Framework::VueI18n], &reef_config::Scan::default());
    let found = scan(&settings, "src/a.vue", component).unwrap();
    assert_eq!(found.usages[0].call, "<svg:text v-t>");
}
