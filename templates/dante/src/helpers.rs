use crate::{
	Params,
	models::{Bookmarks, Entry, Ratings, Sales, Stat},
	settings,
};
use aidoku::{
	ContentRating, HashMap, MangaPageResult, MangaStatus, Result,
	alloc::{String, Vec},
	imports::{
		net::{Request, Response},
		std::parse_date_with_options,
	},
	prelude::*,
};
use core::cmp::Reverse;
use serde::de::DeserializeOwned;

pub const SORTS: [&str; 7] = [
	"updated",
	"bookmarks",
	"views",
	"chapters",
	"trending",
	"rating",
	"newest",
];

pub fn check_response(response: Response) -> Result<Response> {
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("The site answered HTTP {status}");
	}
	Ok(response)
}

pub fn json<T: DeserializeOwned>(params: &Params, path: &str) -> Result<T> {
	let url = format!("{}{path}", params.base_url);
	check_response(Request::get(url)?.send()?)?.get_json_owned()
}

// Every series at once, latest first; the site searches and sorts it in the browser too.
pub fn catalogue(params: &Params) -> Result<Vec<Entry>> {
	json(params, "/api/manga-list")
}

fn scores(stats: Vec<Stat>) -> HashMap<String, f64> {
	stats
		.into_iter()
		.map(|stat| (stat.manga_id, stat.score))
		.collect()
}

pub struct SearchParams {
	pub query: Option<String>,
	pub sort: &'static str,
	pub genres: Vec<String>,
	pub excluded_genres: Vec<String>,
	pub types: Vec<String>,
	pub novels: Option<bool>,
	pub status: Option<String>,
	pub on_sale: bool,
}

impl SearchParams {
	pub fn new(query: Option<String>) -> Self {
		Self {
			query: query.map(|query| query.to_lowercase()),
			sort: SORTS[0],
			genres: Vec::new(),
			excluded_genres: settings::excluded_genres(),
			types: Vec::new(),
			novels: None,
			status: None,
			on_sale: false,
		}
	}

	pub fn matches(&self, entry: &Entry) -> bool {
		let is = |value: &Option<String>, wanted: &str| {
			value
				.as_deref()
				.is_some_and(|value| value.eq_ignore_ascii_case(wanted))
		};
		self.query
			.as_deref()
			.is_none_or(|query| entry.title().to_lowercase().contains(query))
			&& (self.genres.is_empty() || entry.has_any_genre(&self.genres))
			&& !entry.has_any_genre(&self.excluded_genres)
			&& self.novels.is_none_or(|novels| entry.is_novel() == novels)
			&& (self.types.is_empty() || self.types.iter().any(|kind| is(&entry.r#type, kind)))
			&& self
				.status
				.as_deref()
				.is_none_or(|status| is(&entry.status, status))
	}

	pub fn search(&self, params: &Params) -> Result<MangaPageResult> {
		let mut entries = catalogue(params)?;
		entries.retain(|entry| self.matches(entry));
		if self.on_sale {
			let on_sale = scores(json::<Sales>(params, "/api/manga-on-sale")?.sales);
			entries.retain(|entry| on_sale.contains_key(&entry.id));
		}
		self.sort(params, &mut entries)?;
		Ok(MangaPageResult {
			entries: entries
				.iter()
				.map(|entry| entry.card(params.base_url))
				.collect(),
			has_next_page: false,
		})
	}

	fn sort(&self, params: &Params, entries: &mut [Entry]) -> Result<()> {
		if self.sort == "newest" {
			entries.sort_by_cached_key(|entry| Reverse(entry.created()));
			return Ok(());
		}
		let bookmarks = match self.sort {
			"bookmarks" | "trending" => json::<Bookmarks>(params, "/api/bookmarks/popular")?.counts,
			_ => HashMap::new(),
		};
		let stats = match self.sort {
			"views" | "trending" => scores(json(
				params,
				"/api/manga-views?limit=500&orderBy=view_count",
			)?),
			"rating" => scores(
				json::<Ratings>(params, "/api/manga-ratings?limit=100&minRatings=1")?.ratings,
			),
			_ => HashMap::new(),
		};
		let score = |entry: &Entry| {
			let bookmarks = bookmarks.get(&entry.id).copied().unwrap_or_default();
			let stat = stats.get(&entry.id).copied().unwrap_or_default();
			match self.sort {
				"bookmarks" => bookmarks,
				"chapters" => entry.chapters.into(),
				// The site's own formula.
				"trending" => {
					stat + 50.0 * bookmarks
						+ entry.latest_updated_at_timestamp.unwrap_or_default() / 1e9
				}
				_ => stat,
			}
		};
		// Stable, so equal scores keep the latest first.
		entries.sort_by(|a, b| score(b).total_cmp(&score(a)));
		Ok(())
	}
}

pub fn parse_path(params: &Params, url: &str) -> Option<(String, Option<String>)> {
	let path = url
		.strip_prefix(params.base_url)?
		.split(['?', '#'])
		.next()?
		.trim_end_matches('/');
	let mut parts = path.strip_prefix('/')?.split('/');
	match (parts.next()?, parts.next()?, parts.next()) {
		("manga", _, None) | ("novel", _, None) => Some((path.into(), None)),
		("novel", id, Some(_)) => Some((format!("/novel/{id}"), Some(path.into()))),
		("read", chapter, None) => {
			let (id, _) = chapter.rsplit_once("-ch")?;
			Some((format!("/manga/{id}"), Some(path.into())))
		}
		_ => None,
	}
}

pub fn novel_title(title: &str, novel: bool) -> String {
	let labelled = title.ends_with("(Novel)") || title.ends_with("[Novel]");
	if novel && settings::label_novels() && !labelled {
		format!("{title} (Novel)")
	} else {
		title.into()
	}
}

// The site spells one genre several ways ("Older top", "Older Top"), some after a zero-width space.
pub fn label(name: &str) -> String {
	let mut output = String::with_capacity(name.len());
	let mut starts_word = true;
	for character in name.trim_matches(['\u{200b}', ' ']).chars() {
		if starts_word {
			output.extend(character.to_uppercase());
		} else {
			output.push(character);
		}
		starts_word = matches!(character, ' ' | '-' | '–');
	}
	output
}

pub fn credits(names: Option<&str>) -> Option<Vec<String>> {
	let mut credits: Vec<String> = Vec::new();
	for name in names
		.filter(|names| *names != "N/A")?
		.split([',', '/'])
		.map(str::trim)
	{
		if !name.is_empty() && !credits.iter().any(|credit| credit == name) {
			credits.push(name.into());
		}
	}
	(!credits.is_empty()).then_some(credits)
}

pub fn status(status: &str) -> MangaStatus {
	match status.to_lowercase().as_str() {
		"ongoing" => MangaStatus::Ongoing,
		"completed" => MangaStatus::Completed,
		"hiatus" => MangaStatus::Hiatus,
		_ => MangaStatus::Unknown,
	}
}

pub fn rating(tags: &[String]) -> ContentRating {
	let has = |names: &[&str]| tags.iter().any(|tag| names.contains(&tag.as_str()));
	if has(&["Adult", "Hardcore", "R-19", "R-19+", "R19+", "Smut"]) {
		ContentRating::NSFW
	} else if has(&["Mature"]) {
		ContentRating::Suggestive
	} else if tags.is_empty() {
		ContentRating::Unknown
	} else {
		ContentRating::Safe
	}
}

pub fn date(date: &str) -> Option<i64> {
	let parse = |format| parse_date_with_options(date, format, "en_US_POSIX", "UTC");
	// The oldest dates read "28-08-2025, 09:09 am".
	parse("yyyy-MM-dd'T'HH:mm:ss.SSSXXX").or_else(|| parse("dd-MM-yyyy, hh:mm a"))
}
