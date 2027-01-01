//! Every mistake names its line and its fix.

use crate::LEAST;

fn errors(text: &str) -> String {
    reef_config::read("reef.toml", text)
        .expect_err("a mistake")
        .to_string()
}

/// The mistakes in what follows the least a project writes, which is six lines.
#[track_caller]
pub(crate) fn refused(more: &str, expected: &str) {
    assert_eq!(errors(&format!("{LEAST}{more}")), expected, "{more}");
}

#[test]
fn a_mistake_in_how_the_file_is_written() {
    for (text, expected) in [
        ("", "reef.toml:1:1: `project` is missing; add `project`"),
        (
            "\n[project]\n",
            "reef.toml:2:1: `source` is missing; add `source`",
        ),
        (
            "[project]\nsource = \"en\"\nlocale = []\n",
            "reef.toml:3:1: unknown field `locale`; write one of `source`, `locales`, `truth`, `layer`",
        ),
        (
            "[project]\nsource = \"en\"\ntruth = \"git\"\n",
            "reef.toml:3:9: unknown variant `git`; write one of `files`, `store`, `hybrid`",
        ),
        (
            "[project]\nsource = 5\n",
            "reef.toml:2:10: invalid type: integer `5`; write a BCP 47 tag, such as `nl` or `pt-BR`",
        ),
        (
            "[project]\nsource = \"en\"\nsource = \"nl\"\n",
            "reef.toml:3:1: duplicate key; write it as `name = value`, once, with text in quotes",
        ),
        (
            "[project]\nsource = \"en\"\nlocales = [\"pt_BR\"]\n",
            "reef.toml:3:12: \"pt_BR\" cannot be where it is in a language tag; write `pt-BR`",
        ),
        (
            "[project]\nsource = \"xx\"\n",
            "reef.toml:2:10: \"xx\" is not in the registry of language subtags; write a BCP 47 tag, such as `nl` or `pt-BR`",
        ),
    ] {
        assert_eq!(errors(text), expected);
    }
}

#[test]
fn a_mistake_in_a_list_is_on_its_own_line() {
    assert_eq!(
        errors("[project]\nsource = \"en\"\nlocales = [\n  \"nl\",\n  \"é\",\n]\n"),
        "reef.toml:5:3: \"é\" cannot be where it is in a language tag; write a BCP 47 tag, such as `nl` or `pt-BR`"
    );
    assert_eq!(
        errors("[project]\nsource = \"en\"\nlocales = [5]\n"),
        "reef.toml:3:12: invalid type: integer `5`; write a BCP 47 tag, such as `nl` or `pt-BR`"
    );
    refused(
        "[editor]\nauth = [\n  \"oidc\",\n  \"saml\",\n]\n",
        "reef.toml:10:3: unknown variant `saml`; write one of `magic-link`, `invite`, `passkey`, `github`, `gitlab`, `forgejo`, `oidc`",
    );
}

#[test]
fn a_column_is_counted_in_characters() {
    refused(
        "[workflow]\npreset = \"simple\"\nship = { \"é\" = [\"x\"], \"ü\" = [\"approved\"] }\n",
        "reef.toml:9:17: there is no state `x`; write one of `missing`, `outdated`, `done`, or add a `[[workflow.state]]`\n\
         reef.toml:9:30: there is no state `approved`; write one of `missing`, `outdated`, `done`, or add a `[[workflow.state]]`",
    );
}

#[test]
fn a_setting_written_short_or_in_full() {
    refused(
        "[checks]\nplurals = \"fatal\"\n",
        "reef.toml:8:11: unknown variant `fatal`; write one of `off`, `warn`, `error`",
    );
    refused(
        "[checks]\nplurals = 5\n",
        "reef.toml:8:11: invalid type: integer `5`; write `off`, `warn`, `error` or a table",
    );
    refused(
        "[checks]\nplurals = { min = 5 }\n",
        "reef.toml:8:13: unknown field `min`; write one of `default`, `locale`, `max_ratio`, `min_source`, `unsure`",
    );
    refused(
        "[route]\nnl = 5\n",
        "reef.toml:8:6: invalid type: integer `5`; write the id of an engine, or several in a list",
    );
    refused(
        "[context]\nlevel = 4\n",
        "reef.toml:8:9: there is no context level 4; write 0, 1, 2 or 3",
    );
}

#[test]
fn what_one_request_may_carry_is_counted_one_way() {
    let fix = "write `{ tokens = 4000 }` or `{ chars = 2000 }`";
    refused(
        "[context]\nrequest = {}\n",
        &format!("reef.toml:8:1: `request` says neither `tokens` nor `chars`; {fix}"),
    );
    refused(
        "[context]\nrequest = { tokens = 1, chars = 1 }\n",
        &format!("reef.toml:8:1: `request` is counted in `tokens` and in `chars`; {fix}"),
    );
    refused(
        "[context]\nrequest = { chars = 0 }\n",
        "reef.toml:8:1: a request of nothing carries not even the message; write a number above 0",
    );
    refused(
        "[context]\nrequest = { words = 5 }\n",
        "reef.toml:8:13: unknown field `words`; write `tokens` or `chars`",
    );
    refused(
        "[context]\npreset = \"huge\"\n",
        "reef.toml:8:10: unknown variant `huge`; write one of `lean`, `standard`, `rich`",
    );
}

#[test]
fn context_for_an_engine_that_is_not_there() {
    refused(
        "[context.engine.deepl]\nlevel = 1\nrequest = { tokens = 0 }\n",
        "reef.toml:7:17: there is no engine `deepl`; write the id of an `[[engine]]`, or remove it here\n\
         reef.toml:9:1: a request of nothing carries not even the message; write a number above 0",
    );
    refused(
        "[context.engine.deepl]\nsnippets = 1\n",
        "reef.toml:8:1: unknown field `snippets`; write one of `level`, `preset`, `request`, `suggestions`, `usages`, `lines`, `neighbours`",
    );
}

#[test]
fn a_scan_that_cannot_be_done() {
    refused(
        "[scan]\ndynamic = [\"a.*\", \"**\"]\nignore_presets = [\"cache\"]\n",
        "reef.toml:9:19: unknown variant `cache`; write one of `vendor`, `node-modules`, `build`, `hidden`, `tests`",
    );
    refused(
        "[scan]\ndynamic = [\"a.*\", \"**\"]\n",
        "reef.toml:8:19: the pattern is no part of a key, so every key would count as used; write the part that is always there, as in `errors.*`",
    );
    refused(
        "[[scan.call]]\nframework = \"laravel\"\nname = \"t(\"\n",
        "reef.toml:9:8: `t(` is not something code calls; write a function such as `__`, a static call such as `Lang::get`, a method such as `i18n.t`, a macro such as `t!`, or an element and its attribute such as `<Trans i18nKey>`",
    );
    refused(
        "[scan]\nframeworks = [\"laravel\"]\n[[scan.call]]\nframework = \"vue-i18n\"\nname = \"tt\"\n",
        "reef.toml:10:1: the project does not use `vue-i18n`; add `vue-i18n` to `frameworks` in `[scan]`, or remove this call",
    );
    refused(
        "[[scan.call]]\nframework = \"laravel\"\nname = \"tt\"\nvalues = 0\n",
        "reef.toml:10:1: the argument that holds the values is the one that is the key; write the place of each, from 0, as `key = 0` and `values = 1`",
    );
}

#[test]
fn a_text_that_cannot_be_looked_for() {
    for (name, column) in [
        (":title", 24),
        ("@click", 24),
        ("a b", 24),
        ("a=", 24),
        ("", 24),
    ] {
        refused(
            &format!("[scan.hardcoded]\nattributes = [\"title\", \"{name}\"]\n"),
            &format!(
                "reef.toml:8:{column}: `{name}` is no name of an attribute; write the name alone, as \
                 `data-hint`; one that is bound, as `:data-hint`, counts by its name too"
            ),
        );
    }
    refused(
        "[scan]\nhardcoded = { min_letter_share = 101 }\n",
        "reef.toml:8:15: `101` is no percentage of 0 to 100; write the least of a text that is letters, as `min_letter_share = 50`",
    );
    refused(
        "[[scan.hardcoded.call]]\nname = \"a(\"\n",
        "reef.toml:8:8: `a(` is not something code calls; write a function such as `__`, a static call such as `Lang::get`, a method such as `i18n.t`, a macro such as `t!`, or an element and its attribute such as `<Trans i18nKey>`",
    );
    refused(
        "[scan.hardcoded]\nlone_words = \"all\"\n",
        "reef.toml:8:14: unknown variant `all`; write `capitalised` or `any`",
    );
}

#[test]
fn a_locale_that_is_not_the_projects() {
    let no = |place: &str| {
        format!(
            "reef.toml:{place}: the project has no locale `fr`; add it to `locales` in `[project]`, or remove it here"
        )
    };
    refused("[context.locale.fr]\nlevel = 1\n", &no("7:17"));
    refused("[route]\nfr = \"human\"\n", &no("8:1"));
    refused(
        "[checks]\nplurals = { locale = { fr = \"off\" } }\n",
        &no("8:24"),
    );
}

#[test]
fn a_locale_that_is_there_already() {
    assert_eq!(
        errors("[project]\nsource = \"en\"\nlocales = [\"nl\", \"en\",\n  \"nl\"]\n"),
        "reef.toml:3:18: `en` is the source, which is not translated; remove it\n\
         reef.toml:4:3: `nl` is here twice; remove it"
    );
}

#[test]
fn a_catalog_that_cannot_be_found() {
    refused(
        "[[catalog]]\nformat = \"po\"\npath = \"po/nl.po\"\n",
        "reef.toml:9:1: the path does not say where the language is; write `{locale}` there, as in `lang/{locale}/*.php`",
    );
    let out = "the path leads out of the project; write it from the directory `reef.toml` is in";
    refused(
        "[[catalog]]\nformat = \"po\"\npath = \"/po/{locale}.po\"\nsource = \"a/../../b.pot\"\n",
        &format!("reef.toml:9:1: {out}\nreef.toml:10:1: {out}"),
    );
}

#[test]
fn a_namespace_that_cannot_be_one() {
    refused(
        "[[catalog]]\nformat = \"po\"\npath = \"po/{locale}.po\"\nnamespace = \"x\"\n",
        "reef.toml:10:1: only Laravel's PHP files have a namespace; remove it, or set `format = \"laravel-php\"`",
    );
    let fix = "write the one the service provider gives `loadTranslationsFrom`, as `billing`";
    for namespace in ["", "tax::x", "drift alerts"] {
        refused(
            &format!(
                "[[catalog]]\nformat = \"laravel-php\"\npath = \"Modules/X/lang/{{locale}}/*.php\"\n\
                 namespace = \"{namespace}\"\n"
            ),
            &format!("reef.toml:10:1: `{namespace}` is no namespace; {fix}"),
        );
    }
}

#[test]
fn a_lunarlight_crates_messages_have_one_syntax() {
    refused(
        "[[catalog]]\nformat = \"lunarlight\"\npath = \"messages/{locale}.toml\"\nsyntax = \"icu\"\n",
        "reef.toml:10:1: the messages of a Lunarlight crate are MessageFormat 2; remove `syntax`",
    );
}

#[test]
fn a_layout_or_front_matter_where_there_is_none() {
    refused(
        "[[catalog]]\nformat = \"po\"\npath = \"po/*.po\"\nlayout = \"suffix\"\nfront_matter = []\n",
        "reef.toml:9:1: the path does not say where the language is; write `{locale}` there, as in `lang/{locale}/*.php`\n\
         reef.toml:10:1: only a document has a layout; remove `layout`, and write `{locale}` in the path\n\
         reef.toml:11:1: only Markdown has front matter; remove `front_matter`",
    );
    refused(
        "[[catalog]]\nformat = \"markdown\"\npath = \"docs/{locale}/*.md\"\nlayout = \"suffix\"\n",
        "reef.toml:10:1: the path says where the language is already; remove `layout`, or `{locale}` from the path",
    );
    refused(
        "[[catalog]]\nformat = \"email\"\npath = \"mail/*.mjml\"\n",
        "reef.toml:9:1: the path does not say where the language is; write `{locale}` there, or set `layout = \"directory\"` or `\"suffix\"`",
    );
}

#[test]
fn an_engine_that_cannot_be_asked() {
    refused(
        "[[engine]]\nid = \"a\"\nkind = \"llm\"\n",
        "reef.toml:7:1: the engine has no `provider`; add `provider`\n\
         reef.toml:7:1: the engine has no `model`; add `model`\n\
         reef.toml:7:1: the engine has no `secret`; add `secret`",
    );
    refused(
        "[[engine]]\nid = \"a\"\nkind = \"libretranslate\"\nmodel = \"b\"\n",
        "reef.toml:7:1: the engine has no `url`; add `url`\n\
         reef.toml:10:1: the engine takes no `model`; remove `model`",
    );
    let one = "[[engine]]\nkind = \"deepl\"\nsecret = \"KEY\"\n";
    refused(
        &format!("{one}id = \"a\"\n{one}id = \"a\"\n{one}id = \"human\"\n"),
        "reef.toml:14:1: there is already a `a`; give this engine another id\n\
         reef.toml:18:1: there is already a `human`; give this engine another id",
    );
}

#[test]
fn an_engine_id_is_letters_digits_dashes_and_underscores() {
    let fix = "write one of letters, digits, `-` and `_`, such as `deepl` or `llm-fast`";
    for (id, shown) in [
        ("a\\n::error::x", "a\\n::error::x"),
        ("de epl", "de epl"),
        ("", ""),
        ("ü", "\\u{fc}"),
    ] {
        refused(
            &format!("[[engine]]\nid = \"{id}\"\nkind = \"deepl\"\nsecret = \"KEY\"\n"),
            &format!("reef.toml:8:1: `{shown}` is not an engine id; {fix}"),
        );
    }
    let config = reef_config::read(
        "reef.toml",
        "[project]\nsource = \"en\"\nlocales = [\"de\"]\n[[engine]]\nid = \"llm-Fast_2\"\n\
         kind = \"deepl\"\nsecret = \"KEY\"\n",
    );
    assert!(config.is_ok(), "{config:?}");
}

#[test]
fn a_key_where_its_name_belongs_is_not_repeated() {
    for key in ["sk-ant-1", "0A", "ABCdef", "A-B", ""] {
        refused(
            &format!("[[engine]]\nid = \"a\"\nkind = \"deepl\"\nsecret = \"{key}\"\n"),
            "reef.toml:10:1: `secret` is not the name of an environment variable; write the name the key is kept under, such as `DEEPL_KEY`, and never the key",
        );
    }
}

#[test]
fn a_name_the_runner_keeps_for_itself_is_no_engines_key() {
    for name in [
        "GITHUB_TOKEN",
        "GITHUB_PAT",
        "ACTIONS_RUNTIME_TOKEN",
        "RUNNER_TEMP",
        "GH_TOKEN",
        "GH_ENTERPRISE_TOKEN",
        "DATABASE_URL",
        "REEF_KEY",
        "MAIL_FROM",
        "SMTP_PASSWORD",
        "POSTMARK_TOKEN",
        "RESEND_API_KEY",
        "MAILGUN_API_KEY",
        "PGPASSWORD",
        "POSTGRES_PASSWORD",
    ] {
        refused(
            &format!("[[engine]]\nid = \"a\"\nkind = \"deepl\"\nsecret = \"{name}\"\n"),
            &format!(
                "reef.toml:10:1: `{name}` is kept for GitHub's runner and tokens and `reef serve`, and \
                 no engine's key; keep the engine's key under a name of its own, such as `DEEPL_KEY`"
            ),
        );
    }
    for name in [
        "MY_GITHUB_TOKEN",
        "GITHUB",
        "RUNNER",
        "GHOST_KEY",
        "GH",
        "MY_DATABASE_URL",
        "REEFER_KEY",
    ] {
        let text =
            format!("{LEAST}[[engine]]\nid = \"a\"\nkind = \"deepl\"\nsecret = \"{name}\"\n");
        crate::config(&text);
    }
}

#[test]
fn a_route_that_leads_nowhere() {
    refused(
        "[route]\ndefault = []\nnl = [\"tm-exact\",\n \"deepl\"]\nde = \"deepl\"\n",
        "reef.toml:8:1: nobody translates here; write an engine's id, or `human`\n\
         reef.toml:10:2: there is no engine `deepl`; write the id of an `[[engine]]`, `human` or `tm-exact`\n\
         reef.toml:11:1: there is no engine `deepl`; write the id of an `[[engine]]`, `human` or `tm-exact`",
    );
}

#[test]
fn a_state_that_is_not_there_or_is_there_twice() {
    let known = "write one of `missing`, `outdated`, `done`, or add a `[[workflow.state]]`";
    refused(
        "[workflow]\npreset = \"simple\"\n[workflow.ship]\nlive = [\"done\", \"approved\"]\n\
         [[workflow.transition]]\nfrom = \"a\"\nto = \"b\"\n",
        &format!(
            "reef.toml:10:17: there is no state `approved`; {known}\n\
             reef.toml:12:1: there is no state `a`; {known}\n\
             reef.toml:13:1: there is no state `b`; {known}"
        ),
    );
    refused(
        "[[workflow.state]]\nid = \"missing\"\n",
        "reef.toml:7:3: nothing leads on from `missing`; add a `[[workflow.transition]]` with `from = \"missing\"`\n\
         reef.toml:7:3: nothing leads on from `outdated`; add a `[[workflow.transition]]` with `from = \"outdated\"`\n\
         reef.toml:8:1: there is already a state `missing`; remove this one, or give it another id",
    );
}

#[test]
fn a_length_that_means_nothing() {
    refused(
        "[checks]\nplurals = { max_ratio = 2.0 }\n",
        "reef.toml:8:13: `plurals` has no `max_ratio`; set it on `length`",
    );
    refused(
        "[checks]\nglossary = { min_source = 5 }\n",
        "reef.toml:8:14: `glossary` has no `min_source`; set it on `length`",
    );
    for ratio in ["0.0", "-1.0", "inf", "nan"] {
        refused(
            &format!("[checks]\nlength = {{ max_ratio = {ratio} }}\n"),
            "reef.toml:8:12: no text is that long; write a number above 0, such as 1.4",
        );
    }
}

#[test]
fn a_route_in_an_order_that_cannot_be_kept() {
    refused(
        "[route]\ndefault = [\"human\", \"tm-exact\"]\n",
        "reef.toml:8:12: nobody is asked after a person; write `human` last\n\
         reef.toml:8:21: `tm-exact` is asked after an engine, which has been paid by then; write it first",
    );
}

#[test]
fn a_setting_an_engine_does_not_take() {
    refused(
        "[[engine]]\nid = \"a\"\nkind = \"azure\"\nsecret = \"KEY\"\nbatch = 2\nglossary = \"x\"\nproject = \"p\"\n",
        "reef.toml:11:1: the engine takes no `batch`; remove `batch`\n\
         reef.toml:12:1: the engine takes no `glossary`; remove `glossary`\n\
         reef.toml:13:1: the engine takes no `project`; remove `project`",
    );
    refused(
        "[[engine]]\nid = \"a\"\nkind = \"google\"\nsecret = \"KEY\"\nglossary = \"sync\"\ntimeout = 0\n",
        "reef.toml:7:1: the engine has no `project`; add `project`\n\
         reef.toml:11:1: Google makes a glossary only from a file in Cloud Storage; make it there, and write its id, or `off`\n\
         reef.toml:12:1: a `timeout` of 0 leaves the engine nothing to do; write a number above 0",
    );
    refused(
        "[[engine]]\nid = \"tm-exact\"\nkind = \"deepl\"\nsecret = \"KEY\"\n",
        "reef.toml:8:1: there is already a `tm-exact`; give this engine another id",
    );
}
