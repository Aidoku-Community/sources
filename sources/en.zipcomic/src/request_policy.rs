use aidoku::{
	alloc::{String, Vec},
	prelude::*,
};

pub struct CookieRef<'a> {
	pub name: &'a str,
	pub value: &'a str,
	pub domain: &'a str,
	pub path: &'a str,
	pub expires: Option<i64>,
	pub secure: bool,
}

pub fn cookie_header<'a>(
	url: &str,
	cookies: impl IntoIterator<Item = CookieRef<'a>>,
	now: i64,
) -> Option<String> {
	let (scheme, rest) = url.split_once("://")?;
	if !matches!(scheme, "https" | "http") {
		return None;
	}
	let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
	let host = &rest[..authority_end];
	if !matches!(host, "zipcomic.com" | "www.zipcomic.com") {
		return None;
	}
	let path = rest[authority_end..]
		.split(['?', '#'])
		.next()
		.unwrap_or_default();
	let path = if path.is_empty() { "/" } else { path };
	let values: Vec<String> = cookies
		.into_iter()
		.filter_map(|cookie| {
			let domain = cookie.domain.trim_start_matches('.');
			let matches_domain = host == domain
				|| (cookie.domain.starts_with('.')
					&& host
						.strip_suffix(domain)
						.is_some_and(|prefix| prefix.ends_with('.')));
			let cookie_path = if cookie.path.is_empty() {
				"/"
			} else {
				cookie.path
			};
			let matches_path = path == cookie_path
				|| (path.starts_with(cookie_path)
					&& (cookie_path.ends_with('/') || path[cookie_path.len()..].starts_with('/')));
			if !matches_domain
				|| !matches_path
				|| (cookie.secure && scheme != "https")
				|| cookie.expires.is_some_and(|expires| expires <= now)
				|| cookie.name.is_empty()
				|| !cookie
					.name
					.bytes()
					.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
				|| cookie
					.value
					.bytes()
					.any(|b| b.is_ascii_control() || b == b';')
			{
				None
			} else {
				Some(format!("{}={}", cookie.name, cookie.value))
			}
		})
		.collect();
	(!values.is_empty()).then(|| values.join("; "))
}
