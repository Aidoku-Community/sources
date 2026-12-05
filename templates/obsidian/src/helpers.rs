use crate::Params;
use aidoku::{
	ContentRating, MangaStatus, Result, Viewer,
	alloc::{String, Vec},
	imports::{
		html::Html,
		net::{Request, Response},
	},
	prelude::*,
};
use serde::de::DeserializeOwned;

pub fn check_response(response: Response, url: &str) -> Result<Response> {
	let status = response.status_code();
	if !(200..300).contains(&status) {
		println!("URL: {url}; HTTP {status}");
		bail!("HTTP {status}");
	}
	Ok(response)
}

// Some API routes reject the site root as a referrer, including with fetch headers.
pub fn request(params: &Params, url: &str) -> Result<Request> {
	Ok(Request::get(url)?
		.header("Accept", "*/*")
		.header("Referer", &format!("{}/series", params.base_url))
		.header("Sec-Fetch-Dest", "empty")
		.header("Sec-Fetch-Mode", "cors")
		.header("Sec-Fetch-Site", "same-origin")
		.timeout(30.))
}

pub fn get_json<T: DeserializeOwned>(params: &Params, path: &str) -> Result<T> {
	let url = format!("{}{path}", params.base_url);
	check_response(request(params, &url)?.send()?, &url)?.get_json_owned()
}

pub fn image_url(base_url: &str, path: &str) -> Result<String> {
	let path = path.trim();
	if path.is_empty() {
		bail!("Chapter has a missing page");
	}
	Ok(
		if path.starts_with("https://") || path.starts_with("http://") {
			path.into()
		} else if path.starts_with('/') {
			format!("{base_url}{path}")
		} else {
			format!("{base_url}/uploads/{path}")
		},
	)
}

pub fn manga_slug(key: &str) -> Option<String> {
	let path = url_path(key).trim_matches('/');
	let slug = path
		.strip_prefix("manga/")
		.or_else(|| path.strip_prefix("series/"))
		.unwrap_or(path);
	(!slug.is_empty() && !slug.contains('/')).then(|| slug.into())
}

pub fn pasted_slug(base_url: &str, query: &str) -> Option<String> {
	let path = url_path(query.trim().strip_prefix(base_url)?).trim_matches('/');
	path.strip_prefix("manga/")
		.or_else(|| path.strip_prefix("series/"))
		.and_then(manga_slug)
}

pub fn chapter_path_number(segment: &str) -> Option<f32> {
	segment.strip_prefix("chapter-")?.parse().ok()
}

pub fn status(status: Option<&str>) -> MangaStatus {
	match status.map(str::to_lowercase).as_deref().map(str::trim) {
		Some("ongoing" | "coming_soon" | "mass_released") => MangaStatus::Ongoing,
		Some("completed" | "one_shot" | "oneshot") => MangaStatus::Completed,
		Some("hiatus") => MangaStatus::Hiatus,
		Some("cancelled" | "canceled" | "dropped") => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	}
}

// The sites store some names in lowercase and capitalise them only with CSS.
pub fn tag_name(name: &str) -> String {
	if name.chars().any(char::is_uppercase) {
		return name.into();
	}
	let mut title = String::with_capacity(name.len());
	let mut word_start = true;
	for character in name.chars() {
		if word_start {
			title.extend(character.to_uppercase());
		} else {
			title.push(character);
		}
		word_start = matches!(character, ' ' | '-');
	}
	title
}

pub fn tags<S: AsRef<str>>(series_type: Option<&str>, genres: &[S]) -> Vec<String> {
	let mut tags: Vec<String> = series_type
		.into_iter()
		.chain(genres.iter().map(AsRef::as_ref))
		.map(str::trim)
		.filter(|name| !name.is_empty())
		.map(tag_name)
		.collect();
	tags.sort_unstable_by_key(|tag| tag.to_lowercase());
	tags.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
	tags
}

fn html_text(html: &str) -> Option<String> {
	Html::parse(format!("<div id=text>{html}</div>"))
		.ok()?
		.select_first("#text")?
		.text()
		.filter(|text| !text.is_empty())
}

pub fn description(html: &str) -> Option<String> {
	let mut text = html.replace(['\r', '\n'], " ");
	for (tag, value) in [
		("<br>", "\n"),
		("<br/>", "\n"),
		("<br />", "\n"),
		("</p>", "\n\n"),
	] {
		text = text.replace(tag, value);
	}
	let mut paragraphs: Vec<String> = Vec::new();
	let mut lines: Vec<String> = Vec::new();
	for line in text.split('\n').chain([""]) {
		if let Some(line) = html_text(line) {
			lines.push(line);
		} else if !lines.is_empty() {
			paragraphs.push(lines.join("  \n"));
			lines.clear();
		}
	}
	(!paragraphs.is_empty()).then(|| paragraphs.join("\n\n"))
}

pub fn content_rating(tags: &[String]) -> ContentRating {
	let has = |names: &[&str]| {
		tags.iter()
			.any(|tag| names.iter().any(|name| tag.eq_ignore_ascii_case(name)))
	};
	if has(&["adult", "hentai", "smut", "yaoi", "pornographic"]) {
		ContentRating::NSFW
	} else if has(&["ecchi", "mature"]) {
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

pub fn viewer(series_type: Option<&str>) -> Viewer {
	match series_type.map(str::to_lowercase).as_deref() {
		Some("manga") => Viewer::RightToLeft,
		_ => Viewer::Webtoon,
	}
}

pub fn names(text: &str) -> Option<Vec<String>> {
	let mut names: Vec<String> = Vec::new();
	for name in text.split([',', '/']).map(str::trim) {
		if !name.is_empty() && !names.iter().any(|existing| existing == name) {
			names.push(name.into());
		}
	}
	(!names.is_empty()).then_some(names)
}

pub fn chapter_title(raw: &str, number: f32) -> Option<String> {
	let title = raw.trim().trim_start_matches('🔒').trim();
	let rest = ["chapter ", "ch. ", "ch "]
		.into_iter()
		.find_map(|prefix| {
			title
				.get(..prefix.len())
				.filter(|head| head.eq_ignore_ascii_case(prefix))
				.and_then(|_| title.get(prefix.len()..))
		})
		.map_or(title, str::trim);
	let repeats_number = rest
		.split_whitespace()
		.all(|part| part.parse::<f32>().is_ok_and(|n| (n - number).abs() < 1e-4));
	(!repeats_number).then(|| title.into())
}

pub fn url_path(url: &str) -> &str {
	url.split(['?', '#']).next().unwrap_or(url)
}

// Page links carry an `exp` epoch-seconds parameter and expire after 30 minutes.
pub fn is_expired(url: &str, now: i64) -> bool {
	url.split(['?', '&', '#'])
		.skip(1)
		.find_map(|pair| pair.strip_prefix("exp=")?.parse::<i64>().ok())
		.is_some_and(|expiry| expiry <= now + 15)
}
