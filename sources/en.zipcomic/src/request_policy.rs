extern crate alloc;
use alloc::{format, string::String, vec::Vec};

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

#[cfg(test)]
mod tests {
	use super::*;
	fn clearance() -> CookieRef<'static> {
		CookieRef {
			name: "cf_clearance",
			value: "test-token",
			domain: ".zipcomic.com",
			path: "/",
			expires: Some(200),
			secure: true,
		}
	}
	#[test]
	fn source_images_receive_the_verified_cookie() {
		assert_eq!(
			cookie_header("https://www.zipcomic.com/img/cover.jpg", [clearance()], 100).as_deref(),
			Some("cf_clearance=test-token")
		);
	}
	#[test]
	fn source_cookies_never_reach_other_hosts() {
		for url in [
			"https://2.bp.blogspot.com/page.jpg",
			"https://zipcomic.com.evil.test/img",
			"https://evil.test/zipcomic.com/img",
			"https://zipcomic.com@evil.test/img",
		] {
			assert_eq!(cookie_header(url, [clearance()], 100), None);
		}
	}
	#[test]
	fn expiry_secure_domain_and_path_are_respected() {
		assert_eq!(
			cookie_header("https://zipcomic.com/img", [clearance()], 200),
			None
		);
		assert_eq!(
			cookie_header("http://zipcomic.com/img", [clearance()], 100),
			None
		);
		let mut cookie = clearance();
		cookie.domain = "www.zipcomic.com";
		assert_eq!(
			cookie_header("https://zipcomic.com/img", [cookie], 100),
			None
		);
		let mut cookie = clearance();
		cookie.path = "/account";
		assert_eq!(
			cookie_header("https://zipcomic.com/accounting", [cookie], 100),
			None
		);
		let mut cookie = clearance();
		cookie.path = "/account";
		assert!(cookie_header("https://zipcomic.com/account/profile", [cookie], 100).is_some());
	}
}
