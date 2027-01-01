//! `[editor] auth`: the ways to sign in, and the providers some of them ask.

use lunarlight_gitconfig::Forge;
use lunarlight_oauth::vendors::forge::Instance;
use reef_config::{ProviderAt, SignIn, SignInProvider, is_reserved};

use crate::LEAST;
use crate::errors::refused;

/// `[editor]` offering `way`, and `more` of it in its own table.
fn offering(way: &str, more: &str) -> String {
    format!("[editor]\nauth = [\"{way}\"]\n[editor.{way}]\nclient_id = \"reef-1\"\n{more}")
}

/// The provider of `way`, with `more` in its table.
fn provider(way: SignIn, more: &str) -> SignInProvider {
    let text = format!("{LEAST}{}", offering(way.name(), more));
    let config = reef_config::read("reef.toml", &text).unwrap();
    assert_eq!(config.auth, [way]);
    assert_eq!(config.providers.len(), 1);
    config.providers[&way].clone()
}

#[test]
fn each_way_goes_by_the_name_it_is_written_with() {
    for (way, name) in [
        (SignIn::MagicLink, "magic-link"),
        (SignIn::Invite, "invite"),
    ] {
        assert_eq!((way.name(), way.secret()), (name, None));
        let text = format!("{LEAST}[editor]\nauth = [\"{name}\"]\n");
        let config = reef_config::read("reef.toml", &text).unwrap();
        assert_eq!(config.auth, [way]);
        assert!(config.providers.is_empty());
    }
    assert!(SignIn::MagicLink.by_address() && !SignIn::Invite.by_address());
    for way in SignIn::PROVIDED {
        assert!(way.by_address());
        // No engine is handed the secret of one.
        assert!(way.secret().is_some_and(is_reserved), "{way:?}");
    }
}

#[test]
fn a_forge_is_its_public_instance_unless_a_url_says() {
    for (way, forge, name) in [
        (SignIn::Github, Forge::GitHub, "GitHub"),
        (SignIn::Gitlab, Forge::GitLab, "GitLab"),
        (SignIn::Forgejo, Forge::Forgejo, "Codeberg"),
    ] {
        let public = provider(way, "");
        assert_eq!(public.client_id, "reef-1");
        assert_eq!(public.name, name);
        assert_eq!(public.at, ProviderAt::Forge(Instance::public(forge)));
        assert!(!public.at.own());

        let own = provider(
            way,
            "url = \"https://git.example:8443/\"\nconfirms_email = true\n",
        );
        let at = Instance::at(forge, "https://git.example:8443").unwrap();
        assert_eq!(own.name, "git.example:8443");
        assert_eq!(own.at, ProviderAt::Forge(at));
        assert!(own.at.own());
        let named = provider(
            way,
            "url = \"https://git.example\"\nconfirms_email = true\nname = \"Our code\"\n",
        );
        assert_eq!(named.name, "Our code");
        let longest = "a".repeat(64);
        let named = provider(way, &format!("name = \"{longest}\"\n"));
        assert_eq!(named.name, longest);
    }
}

#[test]
fn an_openid_provider_is_the_issuer_as_it_is_written() {
    let issuer = "https://id.example/realms/a/";
    let named = provider(SignIn::Oidc, &format!("issuer = \"{issuer}\"\n"));
    assert_eq!(named.at, ProviderAt::Issuer(issuer.to_owned()));
    assert!(named.at.own());
    assert_eq!(named.name, "id.example");
}

#[test]
fn a_way_and_its_provider_are_both_there_or_neither() {
    refused(
        "[editor]\nauth = [\"invite\", \"github\", \"oidc\"]\n",
        "reef.toml:8:19: nothing says which application `github` signs people in to; add an `[editor.github]` with its `client_id`\n\
         reef.toml:8:29: nothing says which application `oidc` signs people in to; add an `[editor.oidc]` with its `client_id`",
    );
    refused(
        "[editor.gitlab]\nclient_id = \"reef-1\"\n",
        "reef.toml:7:9: `auth` does not offer `gitlab`, so nobody signs in there; add `\"gitlab\"` to `auth` in `[editor]`, or remove `[editor.gitlab]`",
    );
}

#[test]
fn what_a_provider_is_told_by_is_what_it_takes() {
    let table = |table: &str| format!("[editor]\nauth = [\"github\"]\n[editor.github]\n{table}");
    refused(
        &table(""),
        "reef.toml:9:1: `client_id` is missing; add `client_id`",
    );
    for id in ["", "a b", "a\\n", "\u{e9}"] {
        refused(
            &table(&format!("client_id = \"{id}\"\n")),
            "reef.toml:10:1: `client_id` is not the id of an application; write the one the provider shows beside the application's secret",
        );
    }
    for name in [
        String::new(),
        " ".to_owned(),
        "a\\n".to_owned(),
        "a".repeat(65),
    ] {
        refused(
            &offering("github", &format!("name = \"{name}\"\n")),
            "reef.toml:11:1: `name` is nothing the sign-in page can show; write up to 64 characters, such as `Example`",
        );
    }
    // The secret is no setting, and is not repeated where somebody writes it.
    refused(
        &table("client_secret = \"s3cr3t\"\n"),
        "reef.toml:10:1: unknown field `client_secret`; write one of `client_id`, `url`, `confirms_email`, `name`",
    );
}

#[test]
fn a_forge_of_ones_own_is_taken_where_it_confirms_each_address() {
    for way in ["github", "gitlab", "forgejo"] {
        for said in ["", "confirms_email = false\n"] {
            refused(
                &offering(way, &format!("url = \"https://git.example\"\n{said}")),
                "reef.toml:11:1: nothing says this instance confirms the address of an account, and one that does not lets whoever registers there sign in as anybody; have it confirm each address by a mail, and then add `confirms_email = true`",
            );
        }
    }
}

#[test]
fn a_provider_is_reached_over_https_at_an_address_without_a_login() {
    for url in [
        "",
        "git.example",
        "http://git.example",
        "https://ada:s3cr3t@git.example",
        "https://git.example?a",
        "https://git.example/#a",
    ] {
        for way in ["github", "gitlab", "forgejo"] {
            refused(
                &offering(way, &format!("url = \"{url}\"\n")),
                "reef.toml:11:1: `url` is no `https` address without a login, a query or a `#`; write the root of its pages, such as `https://git.example.com`",
            );
        }
        refused(
            &offering("oidc", &format!("issuer = \"{url}\"\n")),
            "reef.toml:11:1: `issuer` is no `https` address without a login, a query or a `#`; write it as the provider names itself, such as `https://id.example.com`",
        );
    }
    refused(
        &offering(
            "github",
            "url = \"https://example.com/git\"\nconfirms_email = true\n",
        ),
        "reef.toml:11:1: a GitHub server has a host of its own, and is below no path of one; write the root of its pages, such as `https://git.example.com`",
    );
    for way in [SignIn::Gitlab, SignIn::Forgejo] {
        let below = provider(
            way,
            "url = \"https://example.com/git\"\nconfirms_email = true\n",
        );
        assert_eq!(below.name, "example.com");
    }
}

#[test]
fn a_passkey_is_offered_beside_another_way_and_never_alone() {
    let read = |auth: &str| {
        let text = format!("[project]\nsource = \"en\"\n[editor]\nauth = [{auth}]\n");
        reef_config::read("reef.toml", &text)
    };
    let both = read("\"invite\", \"passkey\"").unwrap();
    assert_eq!(both.auth, [SignIn::Invite, SignIn::Passkey]);
    let why = read("\"passkey\"").unwrap_err().to_string();
    for part in [
        "a passkey is added by whoever is signed in, and nobody can be",
        "add another way beside it, such as `\"magic-link\"` or `\"invite\"`",
    ] {
        assert!(why.contains(part), "{why}");
    }
    // It signs in nobody by an address, and asks no provider.
    assert!(!SignIn::Passkey.by_address());
    assert_eq!(SignIn::Passkey.secret(), None);
}
