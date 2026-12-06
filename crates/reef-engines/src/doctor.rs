//! What `reef doctor` says of the engines.

use lunarlight_doctor::{Finding, Report};
use lunarlight_secret::Secrets;
use reef_config::Config;

/// Adds to `report` whether each engine of `config` has its key, as
/// `secrets` holds them. A finding names the engine and the variable, and
/// never a value.
pub async fn keys<S: Secrets>(config: &Config, secrets: &S, report: &mut Report) {
    for (id, engine) in &config.engines {
        let Some(variable) = &engine.variable else {
            continue;
        };
        let finding = match secrets.get(variable).await {
            Ok(_) => Finding::ok(format!("the engine `{id}` has its key")),
            Err(error) => Finding::fail(
                format!("the engine `{id}` has no key: {error}"),
                "It is never asked: a route that names it goes on to the next engine.",
                format!("set `{variable}`"),
            ),
        };
        report.push("engines", "The engines", finding);
    }
}
