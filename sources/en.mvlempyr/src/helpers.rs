use crate::{API_URL, models::Post};
use aidoku::{
	ContentRating, MangaStatus, Result,
	alloc::{String, Vec},
	imports::{html::Html, net::Request},
	prelude::*,
};
use serde::de::DeserializeOwned;

pub const POST_PAGE_SIZE: usize = 500;

pub fn get_json<T: DeserializeOwned>(path: &str) -> Result<T> {
	Request::get(format!("{API_URL}{path}"))?.json_owned()
}

pub fn posts_request(query: &str, page: i32) -> Result<Request> {
	Ok(Request::get(format!(
		"{API_URL}/posts?_fields=date_gmt,acf&per_page={POST_PAGE_SIZE}&page={page}{query}"
	))?)
}

pub fn chapter_posts(novel_code: u32) -> Result<Vec<Post>> {
	// A novel's tag id is 7^code mod 1999999997
	let tag = (0..novel_code).fold(1, |tag: u64, _| tag * 7 % 1_999_999_997);
	let query = format!("&tags={tag}");
	let response = posts_request(&query, 1)?.send()?;
	let pages = response
		.get_header("x-wp-totalpages")
		.and_then(|pages| pages.parse().ok())
		.unwrap_or(1);
	let mut posts: Vec<Post> = response.get_json_owned()?;
	let requests = (2..=pages)
		.map(|page| posts_request(&query, page))
		.collect::<Result<Vec<_>>>()?;
	for response in Request::send_all(requests) {
		posts.extend(response?.get_json_owned::<Vec<Post>>()?);
	}
	Ok(posts)
}

pub fn cover(novel_code: u32) -> String {
	format!("https://assets.mvlempyr.app/images/600/{novel_code}.webp")
}

pub fn status(status: &str) -> MangaStatus {
	match status {
		"Ongoing" => MangaStatus::Ongoing,
		"Completed" => MangaStatus::Completed,
		"Hiatus" => MangaStatus::Hiatus,
		_ => MangaStatus::Unknown,
	}
}

pub fn content_rating(tags: &[String]) -> ContentRating {
	let tagged = |names: &[&str]| tags.iter().any(|tag| names.contains(&tag.as_str()));
	if tagged(&["Adult", "R-18", "Smut"]) {
		ContentRating::NSFW
	} else if tagged(&["Ecchi", "Mature"]) {
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

// The updates name a novel without its slug, which is the name with other characters as dashes.
pub fn name_to_key(name: &str) -> String {
	let mut key = String::with_capacity(name.len());
	for c in name.chars().flat_map(char::to_lowercase) {
		match c {
			'’' | '‘' | '“' | '”' => {}
			'é' => key.push('e'),
			_ if c.is_ascii_alphanumeric() => key.push(c),
			_ if key.ends_with('-') || key.is_empty() => {}
			_ => key.push('-'),
		}
	}
	key.truncate(key.trim_end_matches('-').len());
	key
}

// Names repeat the number: `Chapter 5: Name`, `Chapter 5 Name`
pub fn chapter_title(name: &str, number: u32) -> Option<String> {
	let title = name
		.strip_prefix(&format!("Chapter {number}"))
		.filter(|rest| !rest.starts_with(|c: char| c.is_ascii_digit() || c == '_'))
		.map_or(name, |rest| {
			rest.trim_start_matches([' ', ':', '-', '\u{2013}', '\u{2014}', ',', '.'])
		});
	(!title.is_empty()).then(|| title.into())
}

// Breaks split paragraphs too, and some text sits outside a paragraph.
pub fn paragraphs(html: &str) -> Vec<String> {
	let html = html.replace("<br />", "<br>").replace("<br>", "</p><p>");
	Html::parse_fragment(format!("<p>{html}"))
		.ok()
		.and_then(|html| html.select("p"))
		.into_iter()
		.flatten()
		.filter_map(|paragraph| paragraph.text())
		.filter(|text| !text.is_empty())
		.collect()
}

// The app renders chapter text as Markdown, and the site's is plain text.
pub fn escape_markdown(line: &str) -> String {
	let mut escaped = String::with_capacity(line.len());
	for c in line.chars() {
		if matches!(
			c,
			'\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#' | '~' | '|'
		) || (escaped.is_empty() && matches!(c, '-' | '+' | '='))
		{
			escaped.push('\\');
		}
		escaped.push(c);
	}
	escaped
}
