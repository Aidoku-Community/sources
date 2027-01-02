use crate::{REFERER, TRUST_COOKIE_KEY, USER_AGENT, VERIFY_KEY};
use aidoku::{
	Result,
	imports::{defaults::defaults_get_map, html::Document, net::Request},
	prelude::*,
};

/// Adds the headers and verification cookie BatCave expects.
pub fn prepare(request: Request) -> Request {
	let mut request = request
		.header("Referer", REFERER)
		.header("User-Agent", USER_AGENT);
	if let Some(token) =
		defaults_get_map(VERIFY_KEY).and_then(|mut cookies| cookies.remove(TRUST_COOKIE_KEY))
	{
		request = request.header("Cookie", &format!("{TRUST_COOKIE_KEY}={token}"));
	}
	request
}

pub trait BatCaveHtml {
	fn batcave_html(self) -> Result<Document>;
}

impl BatCaveHtml for Request {
	fn batcave_html(self) -> Result<Document> {
		let html = prepare(self).html()?;

		let is_title_empty = html
			.select_first("title")
			.and_then(|el| el.text())
			.is_none_or(|s| s.is_empty());
		if is_title_empty {
			bail!("Verification required in settings.")
		}

		Ok(html)
	}
}
