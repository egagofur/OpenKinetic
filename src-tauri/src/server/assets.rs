//! Static files for the OBS page: the output of `pnpm build`, embedded into the binary.

use rust_embed::RustEmbed;

/// Where files for the browser come from. Faked in tests so they do not need a frontend build.
pub trait AssetSource: Send + Sync {
    /// `path` has no leading slash. Returns the bytes and the content type.
    fn get(&self, path: &str) -> Option<(Vec<u8>, &'static str)>;
}

#[derive(RustEmbed)]
#[folder = "../dist/"]
#[allow_missing = true]
struct Dist;

pub struct EmbeddedAssets;

impl AssetSource for EmbeddedAssets {
    fn get(&self, path: &str) -> Option<(Vec<u8>, &'static str)> {
        let file = Dist::get(path)?;
        Some((file.data.into_owned(), content_type(path)))
    }
}

pub fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        "png" => "image/png",
        _ => "application/octet-stream",
    }
}

/// The page OBS loads at `/`.
pub const OBS_PAGE: &str = "obs.html";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_types() {
        assert_eq!(content_type("a/b.js"), "application/javascript; charset=utf-8");
        assert_eq!(content_type("obs.html"), "text/html; charset=utf-8");
        assert_eq!(content_type("x.css"), "text/css; charset=utf-8");
        assert_eq!(content_type("x.unknown"), "application/octet-stream");
    }

    #[test]
    fn missing_dist_is_not_a_build_error() {
        assert!(EmbeddedAssets.get("definitely-not-a-file.xyz").is_none());
    }
}
