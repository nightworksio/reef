//! A snippet is a window on a file, and a credential may begin before the
//! window or end after it. What the window shows must still have passed the
//! redactor as part of the whole file.

use reef_context::{ContextPreset, render};

use super::*;

const FILE: &str = "config/keys.php";

/// The base64 lines of a private key, each different.
fn body() -> Vec<String> {
    (0..10)
        .map(|line| format!("MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC{line}q"))
        .collect()
}

/// A PHP file with a private key over lines 4 to 15, and a call on line 16.
fn pem() -> String {
    let begin = joined("-----BEGIN PRIV<>ATE KEY-----");
    let end = joined("-----END PRIV<>ATE KEY-----");
    let mut lines = vec![
        "<?php".to_owned(),
        String::new(),
        "return [".to_owned(),
        format!("    'key' => '{begin}"),
    ];
    lines.extend(body());
    lines.push(format!("{end}',"));
    lines.push("    'label' => trans_choice('invoices.count', 2),".to_owned());
    lines.push("];".to_owned());
    lines.join("\n") + "\n"
}

/// A Google service account, whose key is one line of JSON.
fn account() -> String {
    let begin = joined("-----BEGIN PRIV<>ATE KEY-----");
    let end = joined("-----END PRIV<>ATE KEY-----");
    format!(
        "{{\n  \"type\": \"service_account\",\n  \"project_id\": \"demo\",\n  \"private_key\": \"{begin}\\n{}\\n{end}\\n\",\n  \"client_email\": \"svc@demo.iam.gserviceaccount.com\",\n  \"label\": \"invoices.count\"\n}}\n",
        body().join("\\n")
    )
}

fn project(text: &str, line: u32) -> Project {
    let mut code = scanned();
    code.usages = vec![usage("invoices.count", FILE, line, "trans_choice", None)];
    code.files = BTreeMap::from([(FILE.to_owned(), text.to_owned())]);
    Project::with(code, MEMORY)
}

/// Every text `payload` is sent as.
fn sent(payload: &Payload) -> Vec<String> {
    let mt = render::mt(payload);
    let mut sent = vec![
        render::text(payload).to_string(),
        render::json(payload).to_string(),
    ];
    sent.extend(mt.texts.iter().map(ToString::to_string));
    sent.extend(mt.context.iter().map(ToString::to_string));
    sent
}

fn plans() -> Vec<Plan> {
    let mut plans = Vec::new();
    for preset in [
        ContextPreset::Lean,
        ContextPreset::Standard,
        ContextPreset::Rich,
    ] {
        for level in [
            ContextLevel::Text,
            ContextLevel::Memory,
            ContextLevel::Code,
            ContextLevel::Screenshots,
        ] {
            plans.push(Plan::preset(preset, Audience::Llm, level));
            plans.push(Plan::preset(preset, deepl(level).audience, level));
        }
    }
    plans
}

#[test]
fn no_line_of_a_key_is_sent_however_the_window_cuts_it() {
    let text = pem();
    // Usages after the key and within it, so that the window starts after
    // the key begins, ends before it ends, or both.
    for line in [17, 16, 14, 10, 6, 5] {
        let project = project(&text, line);
        for plan in plans() {
            for lines in [1, 2, 3, 6] {
                let plan = Plan { lines, ..plan };
                let payload = project.payload("invoices.count", &plan);
                for sent in sent(&payload) {
                    for secret in body() {
                        assert!(
                            !sent.contains(&secret),
                            "line {line}, {lines} each side, {plan:?}:\n{sent}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn no_part_of_a_service_accounts_key_is_sent() {
    let text = account();
    for line in [7, 5, 4] {
        let project = project(&text, line);
        for plan in plans() {
            for lines in [0, 1, 3] {
                let plan = Plan { lines, ..plan };
                let payload = project.payload("invoices.count", &plan);
                for sent in sent(&payload) {
                    for secret in body() {
                        assert!(!sent.contains(&secret), "line {line}:\n{sent}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_lines_of_a_key_that_was_removed_keep_their_numbers() {
    let project = project(&pem(), 16);
    let plan = Plan {
        lines: 3,
        ..llm(ContextLevel::Code)
    };
    let payload = project.payload("invoices.count", &plan);
    let text = render::text(&payload);
    assert!(
        text.as_str().contains(
            "  config/keys.php:16, by trans_choice, passing count\n\
             \x20   13 | \n\
             \x20   14 | \n\
             \x20   15 | \n\
             \x20   16 |     'label' => trans_choice('invoices.count', 2),\n\
             \x20   17 | ];\n"
        ),
        "{text}"
    );
    let plan = Plan {
        lines: 13,
        ..llm(ContextLevel::Code)
    };
    let payload = project.payload("invoices.count", &plan);
    let snippet = payload.usages[0].snippet.as_ref().expect("a snippet");
    assert_eq!(snippet.from, 3);
    let code: Vec<&str> = snippet.code.as_str().split('\n').collect();
    assert_eq!(code.len(), 15, "lines 3 to 17");
    assert_eq!(code[..2], ["return [", "    'key' => '[REDACTED]',"]);
    assert!(code[2..13].iter().all(|line| line.is_empty()), "{code:?}");
    assert_eq!(
        code[13..],
        ["    'label' => trans_choice('invoices.count', 2),", "];"]
    );
}

#[test]
fn a_file_with_several_usages_is_redacted_once() {
    let mut project = project(&pem(), 16);
    project
        .code
        .usages
        .push(usage("invoices.count", FILE, 1, "trans_choice", None));
    let payload = project.payload("invoices.count", &llm(ContextLevel::Code));
    assert_eq!(payload.usages.len(), 2);
    assert_eq!(
        payload.redactions.report.total(),
        1,
        "{:?}",
        payload.redactions.report
    );
}

#[test]
fn lines_that_change_one_after_the_other_keep_their_numbers() {
    let text = format!(
        "<?php\n$one = '{}';\n$two = '{}';\n\n__('invoices.count');\n$last = '{}';\n",
        github(),
        aws(),
        github()
    );
    let project = project(&text, 5);
    let payload = project.payload("invoices.count", &llm(ContextLevel::Code));
    let text = render::text(&payload);
    let lines: Vec<&str> = text
        .as_str()
        .lines()
        .filter(|line| line.contains(" | "))
        .collect();
    assert_eq!(
        lines,
        [
            "    2 | $one = '[REDACTED]';",
            "    3 | $two = '[REDACTED]';",
            "    4 | ",
            "    5 | __('invoices.count');",
            "    6 | $last = '[REDACTED]';",
        ]
    );
}
