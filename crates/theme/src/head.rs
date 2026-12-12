use crate::{TrustedHtml, escape};
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
};
use torchietto_model::ContentKind;
/// Generate metadata with escaped attribute values from a validated page.
pub struct Head<'a, K = bool> {
    /// Whether the bundled theme script should run before the first paint.
    pub bundled_theme_script: bool,
    /// Title displayed in the browser tab.
    pub title: &'a str,
    /// Title for link previews.
    pub social_title: &'a str,
    /// Page summary used in search and social metadata.
    pub description: &'a str,
    /// Author name for this page.
    pub author: &'a str,
    /// Site name used in Open Graph metadata.
    pub sitename: &'a str,
    /// Absolute canonical URL of the published page.
    pub canonical: &'a str,
    /// Content Security Policy to embed when provided.
    pub csp: Option<&'a str>,
    /// The content kind for Open Graph. The original boolean field remains
    /// accepted for callers constructing a head with the previous API.
    pub article: K,
    /// Whether to include a robots directive excluding this page from indexing.
    pub noindex: bool,
    /// Optional social image URL, alternative text, pixel width, pixel height and MIME type.
    pub image: Option<(&'a str, &'a str, usize, usize, &'a str)>,
}
impl<K: Copy + Into<ContentKind>> Head<'_, K> {
    /// Generate the document head metadata and links to the resolved assets.
    pub fn render(&self, assets: &BTreeMap<String, String>) -> TrustedHtml {
        let mut s = String::from("<meta charset=\"utf-8\">\n");
        if let Some(csp) = self.csp {
            s.push_str(&format!(
                "<meta http-equiv=\"Content-Security-Policy\" content=\"{}\">\n",
                escape(csp)
            ))
        }
        s.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1, viewport-fit=cover\">\n");
        s.push_str(&format!(
            "<title>{}</title>\n<link rel=\"canonical\" href=\"{}\">\n",
            escape(self.title),
            escape(self.canonical)
        ));
        for (attr, key, val) in [
            ("name", "description", self.description),
            ("name", "author", self.author),
            (
                "name",
                "generator",
                concat!("Torchietto ", env!("CARGO_PKG_VERSION")),
            ),
            (
                "property",
                "og:type",
                match self.article.into() {
                    ContentKind::Article => "article",
                    ContentKind::Page => "website",
                },
            ),
            ("property", "og:title", self.social_title),
            ("property", "og:url", self.canonical),
            ("property", "og:site_name", self.sitename),
            ("property", "og:description", self.description),
            (
                "name",
                "twitter:card",
                if self.image.is_some() {
                    "summary_large_image"
                } else {
                    "summary"
                },
            ),
            ("name", "twitter:title", self.social_title),
            ("name", "twitter:description", self.description),
        ] {
            s.push_str(&format!(
                "<meta {attr}=\"{key}\" content=\"{}\">\n",
                escape(val)
            ))
        }
        if self.noindex {
            s.push_str("<meta name=\"robots\" content=\"noindex\">\n")
        }
        if let Some((url, alt, w, h, mime)) = self.image {
            for (key, v) in [
                ("og:image", url.into()),
                ("og:image:type", mime.into()),
                ("og:image:alt", alt.into()),
                ("og:image:width", w.to_string()),
                ("og:image:height", h.to_string()),
                ("twitter:image", url.into()),
                ("twitter:image:alt", alt.into()),
            ] {
                let attr = if key.starts_with("og:") {
                    "property"
                } else {
                    "name"
                };
                s.push_str(&format!(
                    "<meta {attr}=\"{key}\" content=\"{}\">\n",
                    escape(&v)
                ))
            }
        }
        for (key, preload) in [
            ("assets/fonts/torchietto-logo/torchietto-logo.woff2", true),
            (
                "assets/fonts/atkinson-hyperlegible-next/atkinson-hyperlegible-next-variable.woff2",
                assets.contains_key("site.css"),
            ),
        ] {
            if preload && let Some(url) = assets.get(key) {
                s.push_str(&format!(
                    r#"<link rel="preload" href="{}" as="font" type="font/woff2" crossorigin>"#,
                    escape(url)
                ));
                s.push('\n');
            }
        }
        for (key, mime) in [
            ("favicon.ico", "image/x-icon"),
            ("favicon.svg", "image/svg+xml"),
        ] {
            if let Some(url) = assets.get(key) {
                s.push_str(&format!(
                    "<link rel=\"icon\" href=\"{}\" type=\"{mime}\">\n",
                    escape(url)
                ));
            }
        }
        for key in [
            "theme.css",
            "site.css",
            "src/main.css",
            "theme.js",
            "site.js",
            "src/main.mjs",
        ] {
            if let Some(url) = assets.get(key) {
                let u = escape(url);
                let tag = if key.ends_with(".mjs") {
                    format!("<script type=\"module\" src=\"{u}\"></script>")
                } else if key == "theme.js" && self.bundled_theme_script {
                    // A parser-blocking script waits for the preceding stylesheets
                    // before choosing the initial theme. Author scripts run after parsing.
                    format!("<script src=\"{u}\"></script>")
                } else if key.ends_with(".js") {
                    format!("<script defer src=\"{u}\"></script>")
                } else {
                    format!("<link rel=\"stylesheet\" href=\"{u}\">")
                };
                s.push_str(&tag);
                s.push('\n')
            }
        }
        TrustedHtml(s)
    }
}
