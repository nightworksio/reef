use lunarlight_secret::EnvSecrets;
use lunarlight_signin::Notice;

use super::*;

fn said(of: &[(&str, &str)]) -> String {
    let mut all = vec![("MAIL_FROM", "Reef <reef@example.test>")];
    all.extend(of);
    let all = all.into_iter();
    let secrets =
        EnvSecrets::from_vars(all.map(|(name, value)| (name.to_owned(), value.to_owned())));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut from = Reader::new(&secrets);
        let outbox = outbox(ways().unwrap(), &mut from).await;
        from.finish(|| outbox)
            .map_or_else(|error| error.to_string(), |_| "ready".to_owned())
    })
}

const SMTP: (&str, &str) = ("MAIL_THROUGH", "smtp");
const HOST: (&str, &str) = ("SMTP_HOST", "mail.example");

#[test]
fn mail_goes_through_a_provider_or_a_server_as_it_is_named() {
    for of in [
        &[("MAIL_THROUGH", "postmark"), ("POSTMARK_TOKEN", "k")][..],
        &[("MAIL_THROUGH", "resend"), ("RESEND_API_KEY", "k")],
        &[SMTP, HOST],
        &[SMTP, HOST, ("SMTP_SECURITY", "none")],
        &[
            SMTP,
            HOST,
            ("SMTP_USERNAME", "reef"),
            ("SMTP_PASSWORD", "p"),
        ],
    ] {
        assert_eq!(said(of), "ready", "{of:?}");
    }
}

#[test]
fn what_is_missing_or_wrong_is_named_and_never_its_value() {
    for (of, why) in [
        (&[][..], "MAIL_THROUGH is missing"),
        (&[SMTP], "SMTP_HOST is missing"),
        (&[("MAIL_THROUGH", "postmark")], "POSTMARK_TOKEN is missing"),
        (
            &[SMTP, HOST, ("SMTP_USERNAME", "reef")],
            "SMTP_PASSWORD is missing",
        ),
        // A password goes over no connection that anybody may read.
        (
            &[
                SMTP,
                HOST,
                ("SMTP_SECURITY", "none"),
                ("SMTP_USERNAME", "reef"),
                ("SMTP_PASSWORD", "s3cret"),
            ],
            "SMTP_SECURITY is not tls or starttls, and a password is sent over no other",
        ),
        (
            &[SMTP, HOST, ("MAIL_FROM", "s3cret nobody")],
            "MAIL_FROM is not one address",
        ),
    ] {
        let said = said(of);
        assert!(
            said.starts_with(&format!("1 setting cannot be used: {why}")),
            "{said}"
        );
        assert!(!said.contains("s3cret"), "{said}");
    }
}

#[test]
fn a_mail_that_had_no_time_or_no_place_is_told_as_one_the_mailer_failed_is() {
    let secrets = EnvSecrets::from_vars(
        [
            ("MAIL_THROUGH", "postmark"),
            ("MAIL_FROM", "reef@example.test"),
            ("POSTMARK_TOKEN", "k"),
        ]
        .map(|(name, value)| (name.to_owned(), value.to_owned())),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut from = Reader::new(&secrets);
    let outbox = runtime.block_on(outbox(ways().unwrap(), &mut from));
    let outbox = outbox.unwrap();
    // No sign-in link: the notifier words no other, and sends nothing.
    outbox.put(Notice::Taken {
        address: "ada@example.test".to_owned(),
    });
    runtime.block_on(outbox.finish().unwrap());
    assert!(outbox.finish().is_none());
    // One that waits as the process ends is said on its way out.
    outbox.put(Notice::Taken {
        address: "ada@example.test".to_owned(),
    });
    drop(outbox);
}
