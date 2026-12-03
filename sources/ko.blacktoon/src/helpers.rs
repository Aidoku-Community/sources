use crate::models::{Hosts, SeriesItem};
use aidoku::{
	alloc::{String, Vec, format},
	bail,
	imports::{
		defaults::{DefaultValue, defaults_get, defaults_set},
		error::Result,
		net::Request,
		std::parse_date,
	},
};

pub const DEFAULT_BASE_URL: &str = "https://blacktoon428.com";
const DIRECTORY_URL: &str = "https://blacktoongo.com";
const ENTRY_URL: &str = "https://blacktoon.me";
pub const USER_AGENT: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148";

pub fn configured_base_url() -> Option<String> {
	let saved = defaults_get::<String>("baseUrl")?;
	let clean = saved.trim().trim_end_matches('/');
	if clean.is_empty() || is_directory_url(clean) || clean.eq_ignore_ascii_case(ENTRY_URL) {
		None
	} else if clean == saved {
		Some(saved)
	} else {
		Some(clean.into())
	}
}

pub fn discover_base_url() -> Option<String> {
	resolve_final_redirect(DIRECTORY_URL).or_else(|| resolve_final_redirect(ENTRY_URL))
}

pub fn set_base_url(url: String) {
	defaults_set("baseUrl", DefaultValue::String(url));
}

pub fn request_with_referer(url: &str, referer: &str) -> Result<Request> {
	Ok(Request::get(url)?
		.header("User-Agent", USER_AGENT)
		.header("Referer", referer))
}

pub fn fetch_hosts(base_url: &str) -> Hosts {
	let config_url = format!("{}/data/config.js", base_url.trim_end_matches('/'));
	let home = request_with_referer(base_url, base_url);
	let config = request_with_referer(&config_url, base_url);
	let (home, config) = match (home, config) {
		(Ok(home), Ok(config)) => {
			let mut bodies = Request::send_all([home, config])
				.into_iter()
				.map(|response| {
					response
						.ok()
						.and_then(|r| r.get_string().ok())
						.unwrap_or_default()
				});
			(
				bodies.next().unwrap_or_default(),
				bodies.next().unwrap_or_default(),
			)
		}
		(home, config) => (
			home.and_then(|r| r.string()).unwrap_or_default(),
			config.and_then(|r| r.string()).unwrap_or_default(),
		),
	};

	let toon_list = extract_js_var(&home, "inc_url1")
		.unwrap_or("https://bjst.speedwebgo.com")
		.trim_end_matches('/')
		.into();

	let webtoon = extract_js_var(&home, "inc_url2")
		.unwrap_or("https://bjst.speedwebgo.com")
		.trim_end_matches('/')
		.into();

	let image = extract_js_var(&config, "img_domain")
		.unwrap_or("https://diksds.speedwebgo.com")
		.trim_end_matches('/')
		.into();

	Hosts {
		toon_list,
		webtoon,
		image,
	}
}

pub fn fetch_series_list(url: &str, base_url: &str) -> Result<Vec<SeriesItem>> {
	let js = request_with_referer(url, base_url)?.string()?;
	let Some(json_str) = extract_js_array(&js) else {
		bail!("웹툰 목록 데이터를 불러올 수 없습니다.");
	};
	Ok(serde_json::from_str(json_str)?)
}

fn resolve_final_redirect(start_url: &str) -> Option<String> {
	let resp = Request::get(start_url)
		.ok()?
		.header("User-Agent", USER_AGENT)
		.send()
		.ok()?;
	if !(200..300).contains(&resp.status_code()) {
		return None;
	}
	let final_url = resp.get_url()?;
	if is_directory_url(&final_url) {
		let html = resp.get_html().ok()?;
		return html.select("a.btn[href]")?.into_iter().find_map(|button| {
			let href = button.attr("abs:href")?;
			work_site_origin(&href)
		});
	}
	work_site_origin(&final_url)
}

fn work_site_origin(url: &str) -> Option<String> {
	let (scheme, host) = split_http_url(url)?;
	let number = host
		.strip_prefix("www.")
		.unwrap_or(host)
		.strip_prefix("blacktoon")?
		.strip_suffix(".com")?;
	(!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
		.then(|| format!("{scheme}://{host}"))
}

fn is_directory_url(url: &str) -> bool {
	split_http_url(url).is_some_and(|(_, host)| {
		host.eq_ignore_ascii_case("blacktoongo.com")
			|| host.eq_ignore_ascii_case("www.blacktoongo.com")
	})
}

fn split_http_url(url: &str) -> Option<(&str, &str)> {
	let (scheme, rest) = url.split_once("://")?;
	if !matches!(scheme, "http" | "https") {
		return None;
	}
	let host = rest
		.split(['/', '?', '#'])
		.next()
		.filter(|h| !h.is_empty())?;
	Some((scheme, host))
}

pub fn extract_js_var<'a>(src: &'a str, name: &str) -> Option<&'a str> {
	let after = src.split_once(name)?.1.trim_start();
	let after_eq = after.strip_prefix('=')?.trim_start();
	let quote = after_eq.chars().next().filter(|&c| c == '"' || c == '\'')?;
	after_eq
		.strip_prefix(quote)?
		.split_once(quote)
		.map(|(v, _)| v)
}

pub fn extract_js_array(src: &str) -> Option<&str> {
	let start = src.find('[')?;
	let end = src.rfind(']')?;
	(start < end).then(|| &src[start..=end])
}

pub fn extract_chapter_number(title: &str) -> Option<f32> {
	let (before, _) = title.rsplit_once('화')?;
	before
		.split(|c: char| !c.is_ascii_digit() && c != '.')
		.rfind(|s| !s.is_empty())?
		.parse()
		.ok()
}

pub fn parse_date_to_epoch(date_str: &str) -> Option<i64> {
	let trimmed = date_str.split_whitespace().next().unwrap_or(date_str);
	parse_date(trimmed, "yyyy-MM-dd")
}
