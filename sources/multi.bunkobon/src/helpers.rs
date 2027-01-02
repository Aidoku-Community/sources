use crate::{BASE_URL, PAGE_SIZE, settings};
use aidoku::{
	Result,
	alloc::{String, Vec},
	helpers::uri::QueryParameters,
	imports::{net::Request, std::sleep},
	prelude::*,
};

// The app runs out of memory on a whole volume, and only the book says how long it is
const PARTS: usize = 5;
// The site allows five books at once, then one every ten seconds
const MAX_WAIT: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Section {
	// Which part, and of how many
	Part(usize, usize),
	Illustrations,
}

impl Section {
	pub fn all() -> Vec<Self> {
		let count = if settings::whole_volumes() { 1 } else { PARTS };
		let mut sections: Vec<Self> = (1..=count).map(|part| Self::Part(part, count)).collect();
		// Last, since pictures give the story away
		if settings::show_illustrations() {
			sections.push(Self::Illustrations);
		}
		sections
	}

	pub fn key(&self, book: &str) -> String {
		match self {
			Self::Part(_, 1) => book.into(),
			Self::Part(part, count) => format!("{book}/{part}-{count}"),
			Self::Illustrations => format!("{book}/illustrations"),
		}
	}

	pub fn from_key(key: &str) -> (&str, Self) {
		let Some((book, section)) = key.split_once('/') else {
			return (key, Self::Part(1, 1));
		};
		let part = section
			.split_once('-')
			.and_then(|(part, count)| Some(Self::Part(part.parse().ok()?, count.parse().ok()?)));
		(book, part.unwrap_or(Self::Illustrations))
	}

	pub fn title(&self, volume: &str) -> String {
		match self {
			Self::Part(_, 1) => volume.into(),
			Self::Part(part, _) => format!("{volume} - Part {part}"),
			Self::Illustrations => format!("{volume} - Illustrations"),
		}
	}
}

pub fn catalog_query(
	qs: &mut QueryParameters,
	sort: &str,
	categories: &[String],
	show_mature: bool,
) {
	qs.push("sort", Some(sort));
	qs.push("limit", Some(&format!("{PAGE_SIZE}")));
	for category in ["en", "ut", "jp"] {
		if !categories.iter().any(|name| name == category) {
			qs.push("exclude_cat", Some(category));
		}
	}
	if !show_mature {
		qs.push_encoded("exclude_genre", Some("hentai"));
	}
}

pub fn cover_url(series: &str, category: &str) -> String {
	let folder = if category == "jp" { "jp" } else { "official" };
	format!("{BASE_URL}/data/{folder}/covers/{series}.webp")
}

pub fn display_title(title: &str, category: &str, label_editions: bool) -> String {
	let label = match category {
		"en" => "(Official)",
		"ut" => "(Unofficial)",
		_ => "(Japanese)",
	};
	if label_editions && !title.ends_with(label) {
		format!("{title} {label}")
	} else {
		title.into()
	}
}

// "Sword Art Online 2: Aincrad" is "Volume 2: Aincrad" in its own series
pub fn volume_title(title: &str, series: &str) -> String {
	let rest = title
		.strip_prefix(series)
		.unwrap_or(title)
		.trim_start_matches([' ', '-', ',', ':']);
	let number = rest
		.strip_prefix('(')
		.and_then(|rest| rest.strip_suffix(')'))
		.unwrap_or(rest);
	if rest.is_empty() {
		title.into()
	} else if rest.len() < title.len() && number.starts_with(|c: char| c.is_ascii_digit()) {
		format!("Volume {number}")
	} else {
		rest.into()
	}
}

// "20160719", where the day is 00 or 99 when only the month is known
pub fn release_day(date: u32) -> String {
	let day = match date % 100 {
		0 | 99 => 1,
		day => day,
	};
	format!("{}-{:02}-{day:02}", date / 10_000, date / 100 % 100)
}

// Genres and tags are lowercase on the site
pub fn title_case(name: &str) -> String {
	name.split(' ')
		.map(|word| {
			if ["lgbtq", "op", "pov", "rpg", "vrmmo"].contains(&word) {
				return word.to_uppercase();
			}
			word.split('-')
				.map(|part| {
					let mut chars = part.chars();
					chars
						.next()
						.map(|first| first.to_uppercase().chain(chars).collect())
						.unwrap_or_default()
				})
				.collect::<Vec<String>>()
				.join("-")
		})
		.collect::<Vec<_>>()
		.join(" ")
}

pub fn download(url: &str) -> Result<Vec<u8>> {
	let mut response = Request::get(url)?.send()?;
	if response.status_code() == 429 {
		let wait = response
			.get_header("Retry-After")
			.and_then(|seconds| seconds.parse().ok())
			.unwrap_or(MAX_WAIT);
		if wait <= MAX_WAIT {
			sleep(wait);
			response = Request::get(url)?.send()?;
		}
	}
	match response.status_code() {
		200 => Ok(response.get_data()?),
		404 => bail!("Bunkobon doesn't have this volume"),
		429 => bail!("Bunkobon only sends a few volumes a minute. Try again in a moment."),
		status => bail!("Bunkobon didn't send this volume (error {status})"),
	}
}
