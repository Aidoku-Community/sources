use crate::api::BASE_URL;
use aidoku::{
	ContentRating, MangaStatus, Viewer,
	alloc::{String, Vec},
	prelude::*,
};

pub fn chapter_url(manga_key: &str, chapter_key: &str) -> String {
	format!("{BASE_URL}/chapter/{manga_key}/chapter-{chapter_key}")
}

pub fn split_list(text: Option<&str>, separator: char) -> Option<Vec<String>> {
	let mut values: Vec<String> = Vec::new();
	for value in text.unwrap_or_default().split(separator).map(str::trim) {
		if !value.is_empty() && !values.iter().any(|known| known == value) {
			values.push(value.into());
		}
	}
	(!values.is_empty()).then_some(values)
}

// Listings carry genre names and settings carry slugs: `Boys' Love` is `boys-love`
pub fn has_genre(names: Option<&str>, slugs: &[String]) -> bool {
	names
		.unwrap_or_default()
		.split(',')
		.any(|name| slugs.contains(&slugify(name)))
}

fn slugify(name: &str) -> String {
	name.split(|c: char| !c.is_ascii_alphanumeric())
		.filter(|part| !part.is_empty())
		.map(str::to_ascii_lowercase)
		.collect::<Vec<_>>()
		.join("-")
}

pub fn status(status: Option<&str>) -> MangaStatus {
	match status.map(str::to_ascii_lowercase).as_deref() {
		Some("ongoing") => MangaStatus::Ongoing,
		Some("completed") => MangaStatus::Completed,
		_ => MangaStatus::Unknown,
	}
}

// The site writes both `Long Strip` and `Long strip`
fn tagged(genres: &[String], names: &[&str]) -> bool {
	genres
		.iter()
		.any(|genre| names.iter().any(|name| name.eq_ignore_ascii_case(genre)))
}

pub fn content_rating(genres: &[String]) -> ContentRating {
	const NSFW: [&str; 6] = ["Adult", "Erotica", "Hentai", "Pornographic", "R-18", "Smut"];
	if tagged(genres, &NSFW) {
		ContentRating::NSFW
	} else if tagged(genres, &["Ecchi", "Mature", "Suggestive"]) {
		ContentRating::Suggestive
	} else if tagged(genres, &["Safe"]) {
		ContentRating::Safe
	} else {
		ContentRating::Unknown
	}
}

pub fn viewer(genres: &[String]) -> Viewer {
	if tagged(
		genres,
		&["Long Strip", "Manhua", "Manhwa", "Webtoon", "Webtoons"],
	) {
		Viewer::Webtoon
	} else {
		Viewer::RightToLeft
	}
}

// Titles repeat the number: `Vol.1 - Chapter 3`, `Ch.3`, `Chapter 3: Name`
pub fn volume_and_title(title: &str, number: f32) -> (Option<f32>, Option<String>) {
	let title = title.trim();
	let (volume, title) = title
		.strip_prefix("Vol.")
		.and_then(|rest| rest.split_once(" - "))
		.and_then(|(volume, rest)| Some((Some(volume.parse().ok()?), rest)))
		.unwrap_or((None, title));
	let name = ["Chapter", "chapter", "Ch."]
		.iter()
		.find_map(|label| title.strip_prefix(label))
		.and_then(|rest| {
			let rest = rest.trim_start();
			let end = rest
				.find(|c: char| !c.is_ascii_digit() && c != '.')
				.unwrap_or(rest.len());
			(rest[..end].parse() == Ok(number))
				.then(|| rest[end..].trim_start_matches([' ', ':', '-']))
		})
		.unwrap_or(title);
	(volume, (!name.is_empty()).then(|| name.into()))
}
