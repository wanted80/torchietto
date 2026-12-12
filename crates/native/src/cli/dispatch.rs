//! Execute a validated command in the selected workspace.
use super::{Failure, arguments::Command};
use crate::{
    THEME,
    authoring::{draft, init},
    fsutil::exclusive,
    inspection::inspect,
    preview, publication,
};
use std::path::Path;
use torchietto_model::json::{Json, object, strings};

pub(super) fn run(root: &Path, command: Command<'_>) -> Result<Json, Failure> {
    match command {
        Command::Version => Ok(object([])),
        Command::Init => Ok(init(root)?),
        Command::New { kind, slug } => Ok(draft(root, kind, &slug, exclusive)?),
        Command::Inspect {
            subject,
            effective,
            filter,
        } => {
            let mut result = inspect(root, subject, effective, filter)?.into_fields()?;
            result.insert("subject".into(), subject.into());
            Ok(Json::Object(result))
        }
        Command::Export { key } => {
            let (_, bytes) = THEME
                .iter()
                .find(|(k, _)| *k == key)
                .ok_or_else(|| Failure::from(format!("unknown bundled file '{key}'")))?;
            let dest = format!("site/theme/{key}");
            exclusive(root, &dest, bytes)?;
            Ok(object([("created", strings([dest.as_str()]))]))
        }
        Command::Build => {
            let (site, warning) = publication::build(root)?;
            let mut counts = site.counts().fields()?.clone();
            counts.insert("files".into(), site.file_count().into());
            let mut report = object([
                ("output", "public/".into()),
                ("counts", Json::Object(counts)),
            ]);
            if let Some(warning) = warning
                && let Json::Object(fields) = &mut report
            {
                fields.insert("warning".into(), warning.into());
            }
            Ok(report)
        }
        Command::Validate => {
            let site = publication::validate_site(root)?;
            Ok(object([
                ("valid", true.into()),
                ("counts", site.counts().clone()),
            ]))
        }
        Command::Preview { host, port } => {
            preview::run(root, host, port)?;
            Ok(object([]))
        }
    }
}
