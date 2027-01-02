use crate::{BASE_URL, book, settings};
use aidoku::{
	Chapter, ContentRating, Manga, Result,
	alloc::{String, Vec},
	imports::{
		html::{Document, Element},
		net::Request,
	},
	prelude::*,
};

const ACRONYMS: [&str; 8] = ["lgbtq", "op", "pov", "rpg", "sh", "sp", "ss", "vrmmo"];
const SMALL_WORDS: [&str; 4] = ["and", "of", "the", "to"];

pub fn card(element: &Element) -> Option<Manga> {
	let image = element.select_first("img")?;
	Some(Manga {
		key: element
			.select_first("a[href^='/series/']")?
			.attr("href")?
			.strip_prefix("/series/")?
			.into(),
		title: image.attr("alt").filter(|title| !title.is_empty())?,
		cover: image.attr("src"),
		..Default::default()
	})
}

// Genres are lowercase on the site and row titles uppercase
pub fn title_case(text: &str) -> String {
	let text = text.trim().to_lowercase();
	let mut output = String::with_capacity(text.len());
	for word in text.split_inclusive([' ', '-']) {
		if ACRONYMS.contains(&word.trim_end()) {
			output.push_str(&word.to_uppercase());
		} else if !output.is_empty() && SMALL_WORDS.contains(&word.trim_end()) {
			output.push_str(word);
		} else {
			let mut letters = word.chars();
			output.extend(letters.next().into_iter().flat_map(char::to_uppercase));
			output.push_str(letters.as_str());
		}
	}
	output
}

pub fn content_rating(tags: &[String]) -> ContentRating {
	if tags
		.iter()
		.any(|tag| matches!(tag.to_lowercase().as_str(), "ecchi" | "mature"))
	{
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

// "Volume 4", "<series> 4: Subtitle" or "<series> Part 1 Volume 4". A subtitle can begin with ".5".
pub fn parse_volume_label(
	name: &str,
	subtitle: Option<&str>,
	series: &str,
) -> (Option<f32>, Option<String>) {
	let suffix = name.strip_prefix(series).map(str::trim_start);
	if suffix.is_some_and(str::is_empty) {
		return (Some(1.0), subtitle.map(Into::into));
	}
	let subtitle = subtitle.unwrap_or_default();
	let (number, title) =
		if let Some((part, number)) = suffix.unwrap_or(name).rsplit_once("Volume ") {
			(number, if part.is_empty() { subtitle } else { part })
		} else {
			suffix
				.map(|suffix| suffix.split_once(' ').unwrap_or((suffix, "")))
				.unwrap_or_default()
		};
	let number = number.trim_end_matches(':');
	if number.parse::<f32>().is_err() {
		return (None, Some(name.into()));
	}
	let (half, title) = match title.strip_prefix('.') {
		Some(rest) => {
			let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
			title.split_at(digits + 1)
		}
		None => ("", title),
	};
	let title = title.trim_start_matches([':', ',']).trim();
	let title = title.strip_prefix("- ").unwrap_or(title);
	(
		format!("{number}{half}").parse().ok(),
		(!title.is_empty()).then(|| title.into()),
	)
}

pub fn volumes(html: &Document, series_key: &str, series_title: &str) -> Vec<Chapter> {
	let mut chapters: Vec<Chapter> = html
		.select(".vol-grid .card")
		.into_iter()
		.flatten()
		.filter_map(|card| {
			let link = card.select_first("a")?;
			let key: String = link.attr("href")?.strip_prefix("/book/")?.into();
			let (volume_number, title) = parse_volume_label(
				&link.attr("aria-label")?,
				card.select_first(".popup-author")
					.and_then(|subtitle| subtitle.text())
					.as_deref(),
				series_title,
			);
			Some(Chapter {
				url: Some(format!("{BASE_URL}/book/{key}")),
				key,
				title,
				volume_number,
				thumbnail: card.select_first("img").and_then(|image| image.attr("src")),
				..Default::default()
			})
		})
		.collect();

	// A sequel can restart at volume 1, and only its slug says so
	let repeats = chapters.iter().any(|chapter| {
		chapters
			.iter()
			.filter(|other| other.title.is_none() && other.volume_number == chapter.volume_number)
			.count() > 1
	});
	if repeats {
		let series = slug(series_key);
		for chapter in chapters
			.iter_mut()
			.filter(|chapter| chapter.title.is_none())
		{
			chapter.title = slug(&chapter.key)
				.strip_prefix(series)
				.and_then(|rest| rest.strip_prefix('-')?.split_once("-vol"))
				.map(|(edition, _)| title_case(&edition.replace('-', " ")));
		}
	}
	chapters.reverse();
	chapters
}

// Titles name the volume, since the app skips unnumbered chapters that share a volume number
pub fn chapters(volumes: Vec<Chapter>) -> Result<Vec<Chapter>> {
	if volumes.is_empty() || settings::whole_volumes() {
		return Ok(volumes);
	}
	let requests = volumes
		.iter()
		.map(|volume| Ok(Request::get(format!("{BASE_URL}/book/{}", volume.key))?))
		.collect::<Result<Vec<_>>>()?;
	let mut chapters = Vec::new();
	for (volume, response) in volumes.into_iter().zip(Request::send_all(requests)) {
		let html = response?.get_string()?;
		let sections = book::sections(&html);
		if sections.is_empty() {
			chapters.push(volume);
			continue;
		}
		let name = volume
			.volume_number
			.map(|number| format!("Volume {number}"));
		let mut name = [name, volume.title]
			.into_iter()
			.flatten()
			.collect::<Vec<_>>()
			.join(", ");
		if !name.is_empty() {
			name.push_str(" - ");
		}
		chapters.extend(sections.iter().rev().map(|section| {
			Chapter {
				key: format!("{}#{}", volume.key, section.id),
				title: Some(format!("{name}{}", section.title)),
				url: volume
					.url
					.as_ref()
					.map(|url| format!("{url}#{}", section.id)),
				thumbnail: volume.thumbnail.clone(),
				..Default::default()
			}
		}));
	}
	Ok(chapters)
}

fn slug(key: &str) -> &str {
	key.split_once('/').map_or(key, |(_, slug)| slug)
}
