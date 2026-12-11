mod url;

pub use url::{chapter_url, extract_chapter_number, manga_url, parse_path};

use aidoku::{
	Result,
	alloc::{String, Vec},
	helpers::uri::encode_uri_component,
	imports::net::Request,
	prelude::format,
};

// Only plain HTTP works
pub const BASE_URL: &str = "http://www.rumanhua2.com";

const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub fn get_request(url: &str) -> Result<Request> {
	Ok(Request::get(url)?.header("User-Agent", USER_AGENT))
}

/// Build /morechapter
pub fn post_request(path: &str, form: &[(&str, &str)]) -> Result<Request> {
	let body = form
		.iter()
		.map(|(k, v)| format!("{}={}", k, encode_uri_component(v)))
		.collect::<Vec<String>>()
		.join("&");
	Ok(Request::post(format!("{BASE_URL}{path}"))?
		.header("User-Agent", USER_AGENT)
		.header(
			"Content-Type",
			"application/x-www-form-urlencoded; charset=UTF-8",
		)
		.body(body))
}
