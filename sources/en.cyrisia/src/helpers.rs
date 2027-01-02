use crate::{
	BASE_URL, epub,
	models::{ChapterRows, ComicPages, Kind, Metadata, Series},
	settings,
};
use aidoku::{
	Chapter, ContentRating, HashMap, MangaStatus, Page, PageContent, Result, Viewer,
	alloc::{String, Vec, string::ToString, vec},
	helpers::uri::{QueryParameters, encode_uri_component},
	imports::{
		net::{Request, RequestError, Response},
		std::{current_date, parse_date_with_options},
	},
	prelude::*,
	serde::de::DeserializeOwned,
};

pub fn cover_url(series: &str, file: &str) -> String {
	format!(
		"{BASE_URL}/api/cover?series={}&v={}",
		encode_uri_component(series),
		encode_uri_component(file)
	)
}

pub fn manga_url(key: &str) -> String {
	format!("{BASE_URL}/series/{}", encode_uri_component(key))
}

pub fn chapter_url(manga_key: &str, key: &str) -> String {
	format!(
		"{BASE_URL}/read/{}/{}",
		encode_uri_component(manga_key),
		encode_uri_component(key)
	)
}

pub fn book_url(series: &str, file: &str) -> String {
	format!(
		"{BASE_URL}/bibi-bookshelf/{}/{}",
		encode_uri_component(series),
		encode_uri_component(file)
	)
}

// Punctuation never decides a match
pub fn normalize(text: &str) -> String {
	let mut output = String::with_capacity(text.len());
	let mut gap = false;
	for c in text.chars() {
		if c.is_alphanumeric() {
			if gap && !output.is_empty() {
				output.push(' ');
			}
			gap = false;
			output.extend(c.to_lowercase());
		} else {
			// "I'm" and "I’m" are one word
			gap |= !matches!(c, '\'' | '’');
		}
	}
	output
}

pub fn display_title(name: &str, kind: Kind, label_novels: bool) -> String {
	if label_novels && kind != Kind::Comic && !name.ends_with("Novel)") {
		format!("{name} (Novel)")
	} else {
		name.into()
	}
}

pub fn status(status: &str) -> MangaStatus {
	match status {
		"ongoing" => MangaStatus::Ongoing,
		"completed" => MangaStatus::Completed,
		_ => MangaStatus::Unknown,
	}
}

pub fn has_label<'a>(mut labels: impl Iterator<Item = &'a String>, names: &[&str]) -> bool {
	labels.any(|label| names.iter().any(|name| label.eq_ignore_ascii_case(name)))
}

pub fn content_rating<'a>(labels: impl Iterator<Item = &'a String> + Clone) -> ContentRating {
	if has_label(labels.clone(), &["adult", "hentai", "smut"]) {
		ContentRating::NSFW
	} else if has_label(labels, &["ecchi", "mature"]) {
		ContentRating::Suggestive
	} else {
		ContentRating::Unknown
	}
}

// The site's reader scrolls these and turns the rest right to left
pub fn viewer(kind: Kind, genres: &[String]) -> Viewer {
	const SCROLLED: [&str; 7] = [
		"full color",
		"full colour",
		"long strip",
		"manhua",
		"manhwa",
		"webtoon",
		"webtoons",
	];
	if kind != Kind::Comic {
		Viewer::Unknown
	} else if has_label(genres.iter(), &SCROLLED) {
		Viewer::Webtoon
	} else {
		Viewer::RightToLeft
	}
}

// Genres and tags repeat each other in other capitals
pub fn merge_labels(labels: impl Iterator<Item = String>) -> Vec<String> {
	let mut labels: Vec<String> = labels.collect();
	labels.sort_by_cached_key(|label| label.to_lowercase());
	labels.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
	labels
}

pub fn library_requests() -> Result<[Request; 2]> {
	Ok([
		Request::get(format!("{BASE_URL}/api/bookshelf"))?,
		Request::get(format!("{BASE_URL}/api/metadata-all"))?,
	])
}

// The app can keep an empty copy of a list, so that one is requested again at a new address
fn list<T: DeserializeOwned>(
	response: Option<core::result::Result<Response, RequestError>>,
	path: &str,
) -> Result<T> {
	let Some(response) = response else {
		bail!("Cyrisia didn't answer");
	};
	let mut data = response?.get_data()?;
	if data.is_empty() {
		data = Request::get(format!("{BASE_URL}/api/{path}?fresh={}", current_date()))?.data()?;
	}
	if data.is_empty() {
		bail!("Cyrisia sent an empty library. Try again in a moment.");
	}
	Ok(serde_json::from_slice(&data)?)
}

// Every series, in order of popularity
pub fn library(
	responses: &mut impl Iterator<Item = core::result::Result<Response, RequestError>>,
) -> Result<Vec<Series>> {
	let mut library: Vec<Series> = list(responses.next(), "bookshelf")?;
	let mut metadata: HashMap<String, Metadata> = list(responses.next(), "metadata-all")?;
	for series in &mut library {
		series.metadata = metadata.remove(&series.name).unwrap_or_default();
	}
	Ok(library)
}

fn leading_number(text: &str) -> Option<(f32, &str)> {
	let end = text
		.find(|c: char| !c.is_ascii_digit() && c != '.')
		.unwrap_or(text.len());
	let digits = text[..end].trim_end_matches('.');
	Some((digits.parse().ok()?, &text[digits.len()..]))
}

fn trim_separators(text: &str) -> &str {
	text.trim_matches([' ', '-', ',', ':'])
}

// "Chapter 12: Title", "vol 1 · Chapter 2.1" or "185 - Title"
pub fn parse_chapter_label(label: &str) -> (Option<f32>, Option<f32>, Option<String>) {
	let (volume, rest) = label
		.strip_prefix("vol ")
		.and_then(|label| label.split_once(" · "))
		.and_then(|(volume, rest)| Some((volume.parse().ok()?, rest)))
		.map_or((None, label), |(volume, rest)| (Some(volume), rest));
	let parsed = rest.strip_prefix("Chapter ").map_or_else(
		|| leading_number(rest).filter(|(_, title)| title.starts_with(" - ")),
		leading_number,
	);
	let (number, title) = parsed.map_or((None, rest), |(number, title)| (Some(number), title));
	let title = title.trim_start_matches([' ', '-', ':']);
	(volume, number, (!title.is_empty()).then(|| title.into()))
}

fn join_present(parts: &[&str], separator: &str) -> String {
	let parts: Vec<&str> = parts
		.iter()
		.copied()
		.filter(|part| !part.is_empty())
		.collect();
	parts.join(separator)
}

#[derive(Debug, Default, PartialEq)]
pub struct Volume {
	pub number: Option<f32>,
	// A part of the series that counts its own volumes
	pub part: String,
	pub title: String,
	pub publisher: Option<String>,
}

impl Volume {
	pub fn name(&self) -> String {
		let Some(number) = self.number else {
			return self.title.clone();
		};
		join_present(
			&[&self.part, &format!("Volume {number}"), &self.title],
			", ",
		)
	}
}

// "<series> - Volume 04 - Subtitle [Publisher][Store]", or "Vol", "v" and "Book"
pub fn parse_volume_label(file: &str, series: &str) -> Volume {
	let name = file.strip_suffix(".epub").unwrap_or(file);
	let (name, notes) = name.split_at(name.find(['[', '{']).unwrap_or(name.len()));
	// Files spell the series with other capitals, quotes or hyphens
	let letters = |text: &str| normalize(text).replace(' ', "");
	let base = letters(series.strip_suffix(" (Light Novel)").unwrap_or(series));
	let start = (1..=name.len())
		.rev()
		.find(|&end| name.is_char_boundary(end) && letters(&name[..end]) == base)
		.unwrap_or_default();
	let label = &name[start..];
	let note = notes
		.split_once('[')
		.and_then(|(_, note)| note.split(']').next());
	// A few books carry their number in the brackets instead
	let (label, publisher) = match note {
		Some(note) if note.starts_with("Book ") || note.starts_with("Chapters ") => (note, None),
		_ => (trim_separators(label), note.map(Into::into)),
	};

	let lower = label.to_ascii_lowercase();
	let volume = ["volume", "vol.", "vol", "v", "book"]
		.iter()
		.find_map(|word| {
			lower.rmatch_indices(word).find_map(|(start, _)| {
				let before = &label[..start];
				if before.ends_with(|c: char| c.is_ascii_alphanumeric()) {
					return None;
				}
				let (number, after) = leading_number(label[start + word.len()..].trim_start())?;
				// "Volume 01-02" is two volumes in one file
				let is_range =
					after.starts_with('-') && after[1..].starts_with(|c: char| c.is_ascii_digit());
				(!is_range).then(|| (number, trim_separators(before), trim_separators(after)))
			})
		});
	let Some((number, before, after)) = volume else {
		return Volume {
			title: label.into(),
			publisher,
			..Default::default()
		};
	};
	Volume {
		number: Some(number),
		part: before.into(),
		title: after.into(),
		publisher,
	}
}

// The site puts "Vol 29" before "Volume 01". Extras go after the numbered volumes.
pub fn sort_volumes(volumes: &mut [(String, Volume)]) {
	let mut parts = vec![String::new()];
	for (_, volume) in volumes.iter() {
		if volume.number.is_some() && !parts.contains(&volume.part) {
			parts.push(volume.part.clone());
		}
	}
	let place = |volume: &Volume| match volume.number {
		Some(number) => (parts.iter().position(|part| *part == volume.part), number),
		None => (Some(usize::MAX), 0.0),
	};
	// Stable, so the extras stay in the site's order
	volumes.sort_by(|(_, a), (_, b)| {
		let (a, b) = (place(a), place(b));
		a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
	});
}

// Titles name the volume, since the app skips unnumbered chapters that share a volume number
fn novel_chapters(series: &str, files: Vec<String>) -> Result<Vec<Chapter>> {
	let mut volumes: Vec<(String, Volume)> = files
		.into_iter()
		.map(|file| {
			let volume = parse_volume_label(&file, series);
			(file, volume)
		})
		.collect();
	sort_volumes(&mut volumes);
	let addresses: Vec<(String, String)> = volumes
		.iter()
		.map(|(file, _)| (book_url(series, file), chapter_url(series, file)))
		.collect();
	let is_alone = volumes.len() == 1;
	let mut chapters = Vec::new();
	let show_illustrations = settings::show_illustrations();
	let whole_volumes = settings::whole_volumes();
	for ((file, volume), (sections, is_illustrated)) in volumes.into_iter().zip(epub::chapters(
		&addresses,
		show_illustrations && !whole_volumes,
	)?) {
		let mut name = volume.name();
		if is_alone && name == "Complete" {
			name.clear();
		}
		let chapter = |key: String, title: String| Chapter {
			key,
			title: Some(title),
			scanlators: volume.publisher.clone().map(|publisher| vec![publisher]),
			url: Some(chapter_url(series, &file)),
			thumbnail: Some(cover_url(series, &file)),
			..Default::default()
		};
		let label = |section: &str| {
			let title = join_present(&[&name, section], " - ");
			if title.is_empty() {
				series.into()
			} else {
				title
			}
		};
		if whole_volumes || sections.is_empty() {
			chapters.push(chapter(file.clone(), label("")));
			// Last, since pictures give the story away
			if show_illustrations && is_illustrated {
				chapters.push(chapter(
					format!("{file}{}", epub::ILLUSTRATIONS),
					label("Illustrations"),
				));
			}
		} else {
			chapters.extend(
				sections
					.into_iter()
					.map(|section| chapter(section.key(&file), label(&section.title))),
			);
		}
	}
	Ok(chapters)
}

// The site lists the oldest first
pub fn chapters(series: &str) -> Result<Vec<Chapter>> {
	let html = Request::get(manga_url(series))?.html()?;
	let chapter = |key: String, label: &str, date: Option<String>| {
		let (volume_number, chapter_number, title) = parse_chapter_label(label);
		Chapter {
			url: Some(chapter_url(series, &key)),
			key,
			title,
			volume_number,
			chapter_number,
			date_uploaded: date.and_then(|date| {
				parse_date_with_options(date, "MMM dd, yyyy", "en_US_POSIX", "UTC")
			}),
			..Default::default()
		}
	};
	let mut chapters: Vec<Chapter> = if let Some(script) = html.select_first("#ch-data") {
		let data = script.data().or_else(|| script.html()).unwrap_or_default();
		serde_json::from_str::<ChapterRows>(&data)?
			.rows
			.into_iter()
			.map(|(key, label, date)| chapter(key, &label, Some(date)))
			.collect()
	} else {
		let mut books = Vec::new();
		let mut chapters = Vec::new();
		for volume in html.select("#vol-list .vl").into_iter().flatten() {
			let Some(key) = volume.attr("data-file") else {
				continue;
			};
			if key.ends_with(".epub") {
				books.push(key);
			} else if let Some(label) = volume.select_first(".vt").and_then(|label| label.text()) {
				chapters.push(chapter(key, &label, None));
			}
		}
		if !books.is_empty() {
			chapters.extend(novel_chapters(series, books)?);
		}
		chapters
	};
	if chapters.is_empty() {
		bail!("Cyrisia lists nothing to read for this series");
	}
	chapters.reverse();
	Ok(chapters)
}

pub fn comic_pages(series: &str, file: &str, reader: &str) -> Result<Vec<Page>> {
	let mut qs = QueryParameters::new();
	qs.push("series", Some(series));
	qs.push("v", Some(file));
	// Refused without the chapter's own reader page
	let response: ComicPages = Request::get(format!("{BASE_URL}/api/comic/pages?{qs}"))?
		.header("Referer", reader)
		.json_owned()?;
	match response.error.as_deref() {
		None => {}
		Some("source_busy") => bail!("This chapter's host is busy. Try again in a moment."),
		Some("auth_required") => bail!("Cyrisia asks for a sign-in to read this chapter"),
		Some(error) => bail!("Cyrisia couldn't open this chapter: {error}"),
	}
	if response.pages == 0 {
		bail!("Cyrisia has no pages for this chapter");
	}
	// Only chapters on other hosts come with addresses
	if response.urls.len() == response.pages && !response.urls.iter().any(String::is_empty) {
		return Ok(response
			.urls
			.into_iter()
			.map(|url| Page {
				content: PageContent::url(url),
				..Default::default()
			})
			.collect());
	}
	Ok((0..response.pages)
		.map(|index| Page {
			content: PageContent::url_context(
				format!("{BASE_URL}/api/comic/page?i={index}&{qs}"),
				HashMap::from_iter([("Referer".to_string(), reader.to_string())]),
			),
			..Default::default()
		})
		.collect())
}
