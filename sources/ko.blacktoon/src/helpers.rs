use crate::models::Hosts;
use aidoku::{
	alloc::{String, Vec, format},
	bail, error,
	imports::{
		error::Result,
		html::Document,
		net::{Request, Response},
		std::parse_date,
	},
};

const DIRECTORY_URL: &str = "https://www.blacktooninfo.com/blacktoon-link";
pub const USER_AGENT: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148";

pub fn discover_base_url() -> Result<String> {
	let html = fetch_html(DIRECTORY_URL, DIRECTORY_URL, "최신 링크 안내 페이지")?;
	html.select("a[aria-label='블랙툰 바로가기'][href], a[href]:contains(블랙툰 바로가기)")
		.into_iter()
		.flatten()
		.find_map(|link| {
			let href = link.attr("abs:href")?;
			work_site_origin(&href)
		})
		.ok_or_else(|| {
			error!("최신 링크 페이지에서 블랙툰 작품 주소를 찾을 수 없습니다. ({DIRECTORY_URL})")
		})
}

pub fn request_with_referer(url: &str, referer: &str) -> Result<Request> {
	Ok(Request::get(url)?
		.header("User-Agent", USER_AGENT)
		.header("Referer", referer))
}

fn fetch(url: &str, referer: &str, stage: &str) -> Result<Response> {
	let response = request_with_referer(url, referer)
		.map_err(|e| error!("{stage} 요청 생성 실패 ({url}): {e:?}"))?
		.send()
		.map_err(|e| error!("{stage} 연결 실패 ({url}): {e:?}"))?;
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("{stage} 요청 실패 (HTTP {status}, {url})");
	}
	Ok(response)
}

pub fn fetch_html(url: &str, referer: &str, stage: &str) -> Result<Document> {
	fetch(url, referer, stage)?
		.get_html()
		.map_err(|e| error!("{stage} HTML 읽기 실패 ({url}): {e:?}"))
}

fn fetch_text(url: &str, referer: &str, stage: &str) -> Result<String> {
	fetch(url, referer, stage)?
		.get_string()
		.map_err(|e| error!("{stage} 본문 읽기 실패 ({url}): {e:?}"))
}

pub fn fetch_hosts(base_url: &str) -> Result<Hosts> {
	let home = fetch(base_url, base_url, "작품 사이트 홈")?;
	let origin = home
		.get_url()
		.as_deref()
		.and_then(work_site_origin)
		.ok_or_else(|| error!("작품 사이트의 최종 주소를 확인할 수 없습니다. ({base_url})"))?;
	let body = home
		.get_string()
		.map_err(|e| error!("작품 사이트 홈 읽기 실패 ({origin}): {e:?}"))?;
	let config_url = format!("{origin}/data/config.js");
	let config = fetch_text(&config_url, &format!("{origin}/"), "서버 설정")?;
	// config.js runs after the inline defaults and can replace any of the hosts.
	let host = |name: &str| {
		extract_js_var(&config, name)
			.or_else(|| extract_js_var(&body, name))
			.map(|v| v.trim().trim_end_matches('/'))
			.filter(|v| split_http_url(v).is_some())
			.map(String::from)
			.ok_or_else(|| {
				error!("서버 설정에서 {name} 주소를 찾을 수 없습니다. ({origin}, {config_url})")
			})
	};
	Ok(Hosts {
		toon_list: host("inc_url1")?,
		webtoon: host("inc_url2")?,
		image: host("img_domain")?,
	})
}

pub fn fetch_list<T: serde::de::DeserializeOwned>(
	url: &str,
	base_url: &str,
	stage: &str,
) -> Result<Vec<T>> {
	let js = fetch_text(url, base_url, stage)?;
	let json =
		extract_js_array(&js).ok_or_else(|| error!("{stage} 응답에 목록이 없습니다. ({url})"))?;
	serde_json::from_str(json).map_err(|e| error!("{stage} 데이터 해석 실패 ({url}): {e}"))
}

pub fn work_site_origin(url: &str) -> Option<String> {
	let (scheme, host) = split_http_url(url)?;
	let number = host
		.strip_prefix("www.")
		.unwrap_or(host)
		.strip_prefix("blacktoon")?
		.strip_suffix(".com")?;
	(!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
		.then(|| format!("{scheme}://{host}"))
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
