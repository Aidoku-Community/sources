use aidoku::{alloc::String, imports::defaults::defaults_get};

const BASE_URL_KEY: &str = "baseUrl";

/// The site url set by the user, if any.
pub fn base_url_override() -> Option<String> {
	let url = defaults_get::<String>(BASE_URL_KEY)?;
	let url = url.trim().trim_end_matches('/');
	(!url.is_empty()).then(|| url.into())
}
