//! Present one outcome as a terminal message or a versioned JSON response.
use super::Failure;
use crate::terminal;
use torchietto_model::json::Json;

pub(super) fn report(cmd: &str, json: bool, result: std::result::Result<Json, Failure>) -> u8 {
    let mut fields = std::collections::BTreeMap::from([
        ("schema".into(), "torchietto.agent/v1".into()),
        (
            "torchietto_version".into(),
            env!("CARGO_PKG_VERSION").into(),
        ),
    ]);
    let status = match result.and_then(|value| Ok(value.into_fields()?)) {
        Ok(data) => {
            if cmd != "--version" {
                fields.insert("command".into(), cmd.into());
            }
            if !json && let Err(error) = terminal::result(cmd, &data) {
                return report_output_error(error);
            }
            fields.extend(data);
            0
        }
        Err(Failure(code, msg)) => {
            if !json {
                terminal::failure(cmd, code, &msg);
            }
            let mut error = std::collections::BTreeMap::new();
            let kind = if code == 2 {
                "cli.invalid_arguments".to_owned()
            } else {
                format!("{cmd}.failed")
            };
            error.insert("code".into(), kind.into());
            if let Some((path, line, detail)) = msg.location() {
                error.insert("path".into(), path.into());
                error.insert("detail".into(), detail.into());
                if let Some(line) = line {
                    error.insert("line".into(), line.into());
                }
            }
            error.insert("message".into(), msg.into_message().into());
            fields.insert("error".into(), Json::Object(error));
            code
        }
    };
    if json && let Err(error) = terminal::write_stdout(&format!("{}\n", Json::Object(fields))) {
        return report_output_error(error);
    }
    status
}
pub(super) fn report_output_error(error: std::io::Error) -> u8 {
    terminal::failure("", 1, &terminal::output_error(error));
    1
}
