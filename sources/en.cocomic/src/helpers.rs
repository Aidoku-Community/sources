use aidoku::{
	Chapter, Listing, ListingKind, Manga, MangaStatus, MangaWithChapter,
	alloc::{String, Vec, format},
	imports::{
		html::{Document, Element},
		std::{current_date, parse_date, parse_date_with_options},
	},
};
use base64::prelude::*;
use madara::helpers::{self as madara_helpers, ElementImageAttr};
use serde::Deserialize;

use crate::models::Trending;

pub const BASE_URL: &str = "https://cocomic.co";
const CDN_URL: &str = "https://cdn2.cocomic.co";

pub fn clean(text: &str) -> String {
	text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn abs_url(raw: &str) -> Option<String> {
	let url = raw.trim();
	if url.is_empty() {
		return None;
	}
	let resolved = if url.starts_with("//") {
		format!("https:{url}")
	} else if let Some(rest) = url.strip_prefix("http://") {
		format!("https://{rest}")
	} else if url.starts_with("https://") {
		String::from(url)
	} else if url.starts_with('/') {
		format!("{BASE_URL}{url}")
	} else {
		format!("{BASE_URL}/{url}")
	};
	// Cocomic serves `/www/wwwroot` paths from `cdn2` when absent on the main origin.
	if let Some(rest) = resolved.strip_prefix(&format!("{BASE_URL}/www/wwwroot/")) {
		return Some(format!("{CDN_URL}/{rest}"));
	}
	Some(resolved)
}

pub fn parse_manga_chapter_path(value: &str) -> Option<(String, Option<String>)> {
	let without_origin = value
		.trim()
		.strip_prefix(BASE_URL)
		.unwrap_or(value.trim())
		.split(['?', '#'])
		.next()?;
	let after = without_origin
		.strip_prefix("/manga/")
		.or_else(|| without_origin.strip_prefix("manga/"))?;
	let mut parts = after.split('/').filter(|s| !s.is_empty());
	let slug = parts.next()?;
	let manga_key = format!("/manga/{slug}/");
	let chapter_key = parts.next().map(|ch| format!("/manga/{slug}/{ch}/"));
	Some((manga_key, chapter_key))
}

pub fn image_url(img: &Element) -> Option<String> {
	img.img_attr(false).and_then(|url| abs_url(&url))
}

pub fn listing_date(text: &str) -> Option<i64> {
	let trimmed = text.trim();
	if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("new") {
		return None;
	}
	let lowered = trimmed.to_lowercase();
	if lowered == "just now" || lowered == "today" {
		return Some(current_date());
	}
	if let Some(rest) = lowered.strip_suffix("ago") {
		let rest = rest.trim();
		if let Some(idx) = rest.find(|c: char| !c.is_ascii_digit())
			&& let Ok(amount) = rest[..idx].parse::<i64>()
		{
			let unit = rest[idx..].trim();
			let seconds = match unit {
				"s" => Some(1),
				"m" => Some(60),
				"h" => Some(3_600),
				"d" => Some(86_400),
				"w" => Some(604_800),
				"mo" => Some(2_592_000),
				"y" => Some(31_536_000),
				u if u.starts_with("second") => Some(1),
				u if u.starts_with("min") => Some(60),
				u if u.starts_with("hour") => Some(3_600),
				u if u.starts_with("day") => Some(86_400),
				u if u.starts_with("week") => Some(604_800),
				u if u.starts_with("month") => Some(2_592_000),
				u if u.starts_with("year") => Some(31_536_000),
				_ => None,
			};
			if let Some(seconds) = seconds {
				return Some(current_date() - amount * seconds);
			}
		}
	}

	parse_date_with_options(trimmed, "MMMM d, yyyy", "en_US_POSIX", "current")
		.or_else(|| parse_date_with_options(trimmed, "MMM d, yyyy", "en_US_POSIX", "current"))
		.or_else(|| parse_date(trimmed, "yyyy-MM-dd"))
}

fn is_chapter_tag(lower: &str) -> bool {
	let rest = lower
		.strip_prefix("chapter")
		.or_else(|| lower.strip_prefix("ch."))
		.or_else(|| lower.strip_prefix("ch "))
		.or_else(|| lower.strip_prefix("ep."))
		.or_else(|| lower.strip_prefix("ep "))
		.map(str::trim_start);
	rest.is_some_and(|r| {
		!r.is_empty() && r.chars().all(|c| c.is_ascii_digit() || c == '.') && r != "."
	})
}

pub fn is_valid_genre(label: &str) -> bool {
	if label.is_empty() || label.len() > 64 {
		return false;
	}
	let lower = label.to_lowercase();
	!is_chapter_tag(&lower)
		&& !lower.contains("publication:")
		&& !lower.contains("bato status:")
		&& !lower.contains("bato upload status:")
		&& !lower.contains("read direction:")
		&& !lower.contains("tr from")
		&& !label
			.chars()
			.any(|c| ('\u{F000}'..='\u{F8FF}').contains(&c))
}

pub fn card_manga(item: &Element) -> Option<Manga> {
	let link = item.select_first(
		".asura-card-title, .swimlane-title, .post-title a, h3 a[href*='/manga/'], h4 a[href*='/manga/']",
	)?;
	let href = link.attr("abs:href").or_else(|| link.attr("href"))?;
	let (key, _) = parse_manga_chapter_path(&href)?;
	let title = link
		.text()
		.or_else(|| link.attr("title"))
		.map(|text| clean(&text))
		.filter(|text| !text.is_empty())?;
	Some(Manga {
		url: Some(format!("{BASE_URL}{key}")),
		key,
		title,
		cover: item.select_first("img").and_then(|img| image_url(&img)),
		..Default::default()
	})
}

// The page renders only the top trending series; the rest sit in a script, which
// the site's cache may serve base64-encoded as a `data:` source.
pub fn trending(document: &Document, status: impl Fn(&str) -> MangaStatus) -> Vec<Manga> {
	const LIST: &str = "ccTrendingList=";
	let list = document
		.select("script")
		.into_iter()
		.flatten()
		.find_map(|script| {
			let text = match script.attr("src") {
				Some(src) => {
					let data = src.strip_prefix("data:text/javascript;base64,")?;
					String::from_utf8(BASE64_STANDARD.decode(data).ok()?).ok()?
				}
				None => script.data().or_else(|| script.html())?,
			};
			let start = text.find(LIST)? + LIST.len();
			Vec::<Trending>::deserialize(&mut serde_json::Deserializer::from_str(&text[start..]))
				.ok()
		})
		.unwrap_or_default();
	list.into_iter()
		.filter_map(|item| {
			let (key, _) = parse_manga_chapter_path(&item.url)?;
			let mut tags: Vec<String> = item
				.tags
				.into_iter()
				.filter(|tag| is_valid_genre(tag))
				.collect();
			tags.sort_unstable();
			tags.dedup();
			Some(Manga {
				url: Some(format!("{BASE_URL}{key}")),
				key,
				title: item.title,
				cover: item.cover.as_deref().and_then(abs_url),
				description: item.desc,
				tags: (!tags.is_empty()).then_some(tags),
				status: item.status.as_deref().map_or(MangaStatus::Unknown, &status),
				..Default::default()
			})
		})
		.collect()
}

fn swimlane_section(document: &Document, heading: &str) -> Option<Element> {
	document
		.select(".mobile-swimlane-section")?
		.find(|section| {
			section
				.select_first(".swimlane-heading")
				.and_then(|el| el.text())
				.is_some_and(|text| clean(&text).eq_ignore_ascii_case(heading))
		})
}

// Popular Manga holds a lane per period; the first is the week's.
pub fn swimlane_manga(document: &Document, heading: &str) -> Vec<Manga> {
	swimlane_section(document, heading)
		.and_then(|section| section.select_first(".swimlane-scroll-container"))
		.and_then(|lane| lane.select(".mobile-swimlane-card"))
		.into_iter()
		.flatten()
		.filter_map(|card| card_manga(&card))
		.collect()
}

pub fn swimlane_latest(document: &Document, heading: &str) -> Vec<MangaWithChapter> {
	swimlane_section(document, heading)
		.and_then(|section| section.select(".mobile-swimlane-card"))
		.into_iter()
		.flatten()
		.filter_map(|card| {
			let manga = card_manga(&card)?;
			let chapter = card.select_first("a.chapter-row")?;
			let href = chapter.attr("abs:href").or_else(|| chapter.attr("href"))?;
			let (_, Some(key)) = parse_manga_chapter_path(&href)? else {
				return None;
			};
			let label = chapter.select_first(".chapter-num")?.text()?;
			let date_uploaded = chapter
				.select_first(".chapter-time")
				.and_then(|el| el.text())
				.and_then(|text| listing_date(&text));
			let chapter_number = madara_helpers::find_first_f32(&label);
			Some(MangaWithChapter {
				manga,
				chapter: Chapter {
					key,
					chapter_number,
					date_uploaded,
					title: madara_helpers::chapter_title(label, chapter_number),
					..Default::default()
				},
			})
		})
		.collect()
}

pub fn listing(id: &str, name: &str) -> Listing {
	Listing {
		id: String::from(id),
		name: String::from(name),
		kind: ListingKind::Default,
	}
}
