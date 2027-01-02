use super::*;

/// The page at `address`, as a browser takes it apart.
fn at(address: &str) -> Route {
    let (address, fragment) = address.split_once('#').unwrap_or((address, ""));
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    Route::read(path, query, fragment)
}

#[test]
fn each_address_is_read_as_it_is_written() {
    for address in [
        "/",
        "/sign-in",
        "/invite",
        "/invites",
        "/keys",
        "/passkeys",
        "/queue/nl",
        "/queue/pt-BR?state=missing",
        "/queue/nl?find=a%26b%20%C3%A9",
        "/message/nl?path=lang%2Fnl.json&key=Paid%20on%20%3Adate",
        "/message/nl?path=a&key=&state=machine&find=x",
    ] {
        assert_eq!(at(address).href(), address);
    }
    // Which an address of no page is written as, too.
    assert!(matches!(at("/"), Route::Home));
    let Route::Message { place, narrowed } =
        at("/message/n%6C?path=lang/nl.json&key=a+b&state=missing&find=x")
    else {
        panic!("it is a message");
    };
    let expected = Place {
        locale: "nl".to_owned(),
        path: "lang/nl.json".to_owned(),
        key: "a b".to_owned(),
    };
    assert_eq!(place, expected);
    assert_eq!(narrowed.state.as_deref(), Some("missing"));
    assert_eq!(narrowed.find, "x");
}

#[test]
fn what_is_no_page_leads_home() {
    for address in ["/none", "/queue", "/message/nl?path=a", "/sign-in/x"] {
        let route = at(address);
        assert!(matches!(route, Route::Nowhere), "{address}: {route:?}");
        assert_eq!(route.href(), "/");
    }
}

#[test]
fn a_token_is_read_and_never_written_or_shown() {
    for (address, link, clean) in [
        ("/sign-in?token=s3cr3t", Link::Mailed, "/sign-in"),
        ("/invite#s3cr3t", Link::Invite, "/invite"),
    ] {
        let route = at(address);
        assert!(route.carries(), "{address}");
        assert_eq!(route.href(), clean);
        assert!(!format!("{route:?}").contains("s3cr3t"), "{route:?}");
        let Route::Followed { link: read, token } = route else {
            panic!("it is a link's");
        };
        assert_eq!((read, token.unwrap().expose().as_str()), (link, "s3cr3t"));
    }
    // A page read again, whose address has the token no more.
    assert!(matches!(
        at("/invite#"),
        Route::Followed { token: None, .. }
    ));
    assert!(!at("/invite").carries());
    assert!(matches!(
        at("/sign-in?token="),
        Route::SignIn { refused: None }
    ));
}

#[test]
fn why_a_provider_signed_nobody_in_is_read_and_kept_in_no_address() {
    let route = at("/sign-in?refused=nobody");
    assert_eq!(route.href(), "/sign-in");
    let Route::SignIn { refused } = route else {
        panic!("it is the page to sign in on");
    };
    assert_eq!(refused.as_deref(), Some("nobody"));
}

#[test]
fn a_page_is_in_its_language() {
    assert_eq!(at("/queue/nl").locale(), Some("nl"));
    assert_eq!(at("/message/de?path=a&key=b").locale(), Some("de"));
    assert_eq!(at("/").locale(), None);
    assert_eq!(at("/invites").locale(), None);
}

#[test]
fn signing_in_is_told_from_every_other_page() {
    for address in ["/sign-in", "/invite", "/invite#a", "/sign-in?token=a"] {
        assert!(at(address).signs_in(), "{address}");
    }
    for address in ["/", "/invites", "/keys", "/passkeys", "/queue/nl", "/none"] {
        assert!(!at(address).signs_in(), "{address}");
    }
}
