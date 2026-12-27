use super::*;
use crate::serve::tests::environment;

fn said(of: &[(&str, &str)]) -> String {
    let mut all = vec![(FROM, "Reef <reef@example.test>")];
    all.extend(of);
    notifier(&environment(&all)).map_or_else(|stopped| stopped.to_string(), |_| "ready".to_owned())
}

#[test]
fn mail_goes_through_a_provider_or_a_server_as_it_is_named() {
    for of in [
        &[(API, "postmark"), (API_KEY, "k")][..],
        &[(API, "resend"), (API_KEY, "k")],
        &[(HOST, "mail.example")],
        &[(HOST, "mail.example"), (TLS, "tls"), (PORT, "2465")],
        &[(HOST, "mail.example"), (TLS, "plain")],
        &[(HOST, "mail.example"), (USER, "reef"), (PASSWORD, "p")],
    ] {
        assert_eq!(said(of), "ready", "{of:?}");
    }
}

#[test]
fn what_is_missing_or_wrong_is_named_and_never_its_value() {
    for (of, why) in [
        (&[(API, "postmark")][..], "REEF_MAIL_KEY is not set: "),
        (
            &[(API, "x"), (API_KEY, "k")],
            "REEF_MAIL_API is `postmark` or `resend`",
        ),
        (&[], "REEF_SMTP_HOST is not set: "),
        (
            &[(HOST, "mail.example"), (TLS, "ssl")],
            "REEF_SMTP_TLS is `starttls`, `tls` or `plain`",
        ),
        (
            &[(HOST, "mail.example"), (PORT, "x")],
            "REEF_SMTP_PORT is no port",
        ),
        (
            &[(HOST, "mail.example"), (USER, "reef")],
            "REEF_SMTP_PASSWORD is not set: ",
        ),
        (&[(FROM, "s3cret nobody")], "REEF_MAIL_FROM is no address"),
    ] {
        let said = said(of);
        assert!(said.starts_with(why), "{said}");
        assert!(!said.contains("s3cret"), "{said}");
    }
}
