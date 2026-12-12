use torchietto_model::json::Json;
const ROOT: &[(&str, &str)] = &[
    ("site", "site"),
    ("title", "text"),
    ("tag_label", "text"),
    ("description", "text"),
    ("item", "item"),
    ("featured", "item"),
    ("articles", "item[]"),
    ("pages", "item[]"),
    ("archive", "item[]"),
    ("archive_remaining", "number"),
    ("tags", "tag[]"),
    ("home_tags", "tag[]"),
    ("home_tags_remaining", "number"),
    ("home_grid_class", "text"),
    ("navigation", "link[]"),
    ("profiles", "link[]"),
    ("base_path", "text"),
    ("body", "html"),
    ("head", "html"),
];
const ITEM: &[(&str, &str)] = &[
    ("title", "text"),
    ("description", "text"),
    ("date", "text"),
    ("date_label", "text"),
    ("slug", "text"),
    ("url", "text"),
    ("tags", "tag[]"),
    ("cover", "cover"),
    ("document", "html"),
    ("headings", "heading[]"),
    ("heading_menu_side", "text"),
];
pub(super) const SCOPES: &[(&str, &[(&str, &str)])] = &[
    ("root", ROOT),
    ("item", ITEM),
    (
        "heading",
        &[("id", "text"), ("level", "number"), ("label", "text")],
    ),
    (
        "site",
        &[
            ("title", "text"),
            ("sitename", "text"),
            ("author", "text"),
            ("language", "text"),
            ("url", "text"),
            ("description", "text"),
        ],
    ),
    (
        "tag",
        &[
            ("label", "text"),
            ("accessible_label", "text"),
            ("slug", "text"),
            ("url", "text"),
            ("count", "number"),
        ],
    ),
    (
        "cover",
        &[
            ("url", "text"),
            ("alt", "text"),
            ("width", "number"),
            ("height", "number"),
        ],
    ),
    (
        "link",
        &[
            ("label", "text"),
            ("visible_label", "text"),
            ("url", "text"),
            ("active", "text"),
            ("icon", "text"),
            ("icon_path", "text"),
            ("icon_view_box", "text"),
        ],
    ),
];
/// Bundled theme selectors exposed through theme inspection.
pub const CLASS_HOOKS: &[&str] = &[
    ".site-header",
    ".site-brand",
    ".site-wordmark",
    ".site-navigation",
    ".site-main",
    ".article-list",
    ".article-figure",
    ".content-header",
    ".heading-menu",
    ".prose",
    ".tag-list",
    ".site-footer",
];
/// Describe the field names and types available in each template scope.
pub fn fields() -> Json {
    Json::Object(
        SCOPES
            .iter()
            .map(|(n, fields)| {
                (
                    (*n).into(),
                    Json::Object(
                        fields
                            .iter()
                            .map(|(k, t)| ((*k).into(), (*t).into()))
                            .collect(),
                    ),
                )
            })
            .collect(),
    )
}
pub(super) fn field_type(scope: &str, path: &str) -> Option<&'static str> {
    let mut current = scope;
    let mut result = None;
    for k in path.split('.') {
        let (_, fields) = SCOPES.iter().find(|(s, _)| *s == current)?;
        let (_, ty) = fields.iter().find(|(n, _)| *n == k)?;
        current = ty;
        result = Some(*ty)
    }
    result
}
