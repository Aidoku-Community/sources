use crate::{BASE_URL, BatCaveHtml};
use aidoku::{
	Chapter, FilterItem, FilterValue, HomeComponent, HomeComponentValue, Link, LinkValue, Listing,
	Manga, MangaPageResult, MangaWithChapter, Result, Viewer,
	alloc::{String, Vec, collections::BTreeSet, string::ToString, vec},
	imports::{
		html::{Document, Element},
		net::Request,
		std::parse_date,
	},
	prelude::*,
};

pub const DEFAULT_GENRES: &[&str] = &["41", "15"];
pub const MAX_GENRE_REELS: usize = 6;
pub const PREVIEW_SIZE: usize = 12;

// Preserve the existing /{id}-{slug}.html library keys across every discovery path.
pub fn series_key(url: &str) -> Option<&str> {
	let path = url.strip_prefix(BASE_URL)?;
	let (id, slug) = path.strip_prefix('/')?.split_once('-')?;
	if id.is_empty()
		|| !id.bytes().all(|b| b.is_ascii_digit())
		|| slug.strip_suffix(".html").is_none_or(|s| {
			// Titles put all kinds of punctuation in slugs, so only reject what
			// would make this a different request.
			s.is_empty()
				|| s.chars()
					.any(|c| matches!(c, '?' | '#' | '\\') || c.is_whitespace() || c.is_control())
				|| s.split('/').any(|part| matches!(part, "" | "." | ".."))
		}) {
		return None;
	}
	Some(path)
}

pub fn select_text(html: &Document, selector: &str) -> Option<String> {
	html.select_first(selector)?
		.text()
		.filter(|s| !s.trim().is_empty())
}

pub fn text(element: &Element, selector: &str) -> Option<String> {
	element
		.select_first(selector)?
		.text()
		.filter(|s| !s.trim().is_empty())
}

pub fn cover(element: &Element) -> Option<String> {
	let image = element.select_first("img")?;
	["abs:data-src", "abs:src"].into_iter().find_map(|attr| {
		image
			.attr(attr)
			.filter(|url| url.starts_with("https://") || url.starts_with("http://"))
	})
}

fn manga(element: &Element, title_selector: &str) -> Option<Manga> {
	let url = element.attr("abs:href")?;
	Some(Manga {
		key: series_key(&url)?.to_string(),
		title: text(element, title_selector)?,
		cover: cover(element),
		url: Some(url),
		viewer: Viewer::LeftToRight,
		..Default::default()
	})
}

/// Splits a trailing "(2024)", "(2024-)" or "(2000-2011)" off a title.
fn split_years(title: &str) -> (&str, Option<&str>) {
	let year = |value: &str| value.len() == 4 && value.bytes().all(|b| b.is_ascii_digit());
	title
		.strip_suffix(')')
		.and_then(|rest| rest.rsplit_once(" ("))
		.filter(|(name, years)| {
			let (from, to) = years.split_once('-').unwrap_or((years, ""));
			!name.is_empty() && year(from) && (to.is_empty() || year(to))
		})
		.map_or((title, None), |(name, years)| (name, Some(years)))
}

/// A Home card with the year under its title; anything longer is cut off. The
/// comic itself keeps its full title, which grids, search and the library still
/// need to tell same-named series apart.
fn home_link(manga: Manga, year: Option<String>) -> Link {
	let (name, years) = split_years(&manga.title);
	Link {
		title: name.into(),
		subtitle: years.map(String::from).or(year),
		image_url: manga.cover.clone(),
		value: Some(LinkValue::Manga(manga)),
	}
}

pub fn home_links(entries: Vec<Manga>) -> Vec<Link> {
	entries
		.into_iter()
		.map(|manga| home_link(manga, None))
		.collect()
}

/// Cards for a genre row, taking the year from the list page.
pub fn preview_links(html: &Document, entries: Vec<Manga>) -> Vec<Link> {
	let years: Vec<(String, String)> = html
		.select("#dle-content > .readed")
		.map(|rows| {
			rows.filter_map(|row| {
				let key = catalog_entry(&row)?.key;
				let year = row
					.select(".readed__meta-item")?
					.filter_map(|item| item.text())
					.find(|value| value.len() == 4 && value.bytes().all(|b| b.is_ascii_digit()))?;
				Some((key, year))
			})
			.collect()
		})
		.unwrap_or_default();
	entries
		.into_iter()
		.map(|manga| {
			let year = years
				.iter()
				.find(|(key, _)| *key == manga.key)
				.map(|(_, year)| year.clone());
			home_link(manga, year)
		})
		.collect()
}

pub fn reel(title: String, entries: Vec<Link>, listing: Option<Listing>) -> Option<HomeComponent> {
	if entries.is_empty() {
		return None;
	}
	Some(HomeComponent {
		title: Some(title),
		value: HomeComponentValue::Scroller { entries, listing },
		..Default::default()
	})
}

/// One result of a comic list page. Search, genre and sorted pages share this markup.
pub fn catalog_entry(element: &Element) -> Option<Manga> {
	let link = element.select_first(".readed__title > a")?;
	let url = link.attr("abs:href")?;
	Some(Manga {
		key: url.strip_prefix(BASE_URL)?.to_string(),
		title: link.own_text()?,
		cover: cover(element),
		url: Some(url),
		viewer: Viewer::LeftToRight,
		..Default::default()
	})
}

fn listing(id: &str, name: &str) -> Option<Listing> {
	Some(Listing {
		id: id.into(),
		name: name.into(),
		..Default::default()
	})
}

/// The form value the site sorts its full catalog by. `None` inside for newest first.
fn sort_key(id: &str) -> Option<Option<&'static str>> {
	match id {
		"top-rated" => Some(Some("rating")),
		"most-read" => Some(Some("news_read")),
		"recently-updated" => Some(Some("editdate")),
		"just-added" => Some(None),
		_ => None,
	}
}

pub fn is_catalog_listing(id: &str) -> bool {
	sort_key(id).is_some()
}

fn catalog_url(page: i32) -> String {
	if page == 1 {
		format!("{BASE_URL}/comix/")
	} else {
		format!("{BASE_URL}/comix/page/{page}/")
	}
}

/// The request for one page of a full-catalog listing. Sorting only works as a
/// form post, and only on the unfiltered catalog.
pub fn catalog_request(id: &str, page: i32) -> Result<Request> {
	let Some(sort) = sort_key(id).filter(|_| page > 0) else {
		bail!("Invalid BatCave listing")
	};
	let url = catalog_url(page);
	Ok(match sort {
		Some(sort) => Request::post(url)?
			.header("Content-Type", "application/x-www-form-urlencoded")
			.body(format!(
				"dlenewssortby={sort}&dledirection=desc&set_new_sort=dle_sort_cat_1&set_direction_sort=dle_direction_cat_1"
			)),
		None => Request::get(url)?,
	})
}

pub fn parse_catalog(html: &Document, page: i32) -> Result<MangaPageResult> {
	let entries: Vec<Manga> = html
		.select("#dle-content > .readed")
		.map(|elements| elements.filter_map(|e| catalog_entry(&e)).collect())
		.unwrap_or_default();
	if entries.is_empty() {
		bail!("BatCave returned no comics. Verify access and retry.")
	}
	let next = page.checked_add(1).map(catalog_url);
	let has_next_page = html
		.select(".pagination__pages a")
		.is_some_and(|mut links| links.any(|link| link.attr("abs:href") == next));
	Ok(MangaPageResult {
		entries,
		has_next_page,
	})
}

fn cards(html: &Document, selector: &str, title_selector: &str) -> Vec<Manga> {
	html.select(selector)
		.map(|elements| elements.filter_map(|e| manga(&e, title_selector)).collect())
		.unwrap_or_default()
}

/// A sidebar block by its heading, as block positions change. Includes the
/// entries hidden by the website's show-all control.
fn sidebar(html: &Document, heading: &str) -> Vec<Manga> {
	let Some(block) = html.select(".side-block").and_then(|mut blocks| {
		blocks.find(|block| {
			text(block, ".side-block__title")
				.is_some_and(|title| title.trim().eq_ignore_ascii_case(heading))
		})
	}) else {
		return Vec::new();
	};
	block
		.select(".side-block__content > a.popular")
		.map(|elements| {
			elements
				.filter_map(|e| manga(&e, ".popular__title"))
				.collect()
		})
		.unwrap_or_default()
}

/// A row of the newest releases: a series and one of its issues.
fn newest_issue(row: &Element) -> Option<MangaWithChapter> {
	let series = row.select_first(".latest__title a")?;
	let series_url = series.attr("abs:href")?;
	let title = series.text()?;
	let issue = row.select_first(".latest__chapter a")?;
	let key = crate::guides::reader_key(&issue.attr("abs:href")?)?.to_string();
	// "31.12.2026 - Archie (2026-) #4"
	let label = issue.text()?;
	let (date, name) = label.split_once(" - ")?;
	let name = name.strip_prefix(title.as_str()).unwrap_or(name).trim();
	let chapter = Chapter {
		url: Some(format!("{BASE_URL}{key}")),
		chapter_number: name
			.find('#')
			.and_then(|index| name[index + 1..].parse::<f32>().ok()),
		title: Some(name.to_string()).filter(|name| !name.is_empty()),
		date_uploaded: parse_date(date.trim(), "dd.MM.yyyy"),
		key,
		..Default::default()
	};
	Some(MangaWithChapter {
		manga: Manga {
			key: series_key(&series_url)?.to_string(),
			cover: cover(row),
			url: Some(series_url),
			viewer: Viewer::LeftToRight,
			title,
			..Default::default()
		},
		chapter,
	})
}

fn genre_filters(html: &Document) -> Vec<FilterItem> {
	html.select(".sect--genres-home a")
		.map(|elements| {
			elements
				.filter_map(|element| {
					let href = element.attr("href")?;
					let id = href.strip_prefix("/ComicList/g=")?.strip_suffix('/')?;
					genre_listing(id, String::new())?;
					let title = element.text()?;
					Some(filter_button(genre_name(&title), "genre", id))
				})
				.collect()
		})
		.unwrap_or_default()
}

fn filter_button(title: &str, filter: &str, value: &str) -> FilterItem {
	FilterItem {
		title: title.into(),
		values: Some(vec![FilterValue::MultiSelect {
			id: filter.into(),
			included: vec![value.into()],
			excluded: Vec::new(),
		}]),
	}
}

const PUBLISHERS: &[(&str, &str)] = &[
	("Marvel", "80"),
	("DC Comics", "16"),
	("Image", "1805"),
	("Dark Horse", "97"),
	("IDW Publishing", "102"),
	("BOOM! Studios", "1835"),
	("Dynamite", "100"),
	("Valiant", "38"),
	("Vertigo", "1522"),
];

/// The IDs and names of a packaged search filter, so buttons and chips match it.
pub fn filter_options(filter: &str) -> Vec<(String, String)> {
	let Ok(filters) =
		serde_json::from_str::<serde_json::Value>(include_str!("../res/filters.json"))
	else {
		return Vec::new();
	};
	let Some(found) = filters
		.as_array()
		.and_then(|all| all.iter().find(|value| value["id"] == filter))
	else {
		return Vec::new();
	};
	let list = |key: &str| {
		found[key]
			.as_array()
			.into_iter()
			.flatten()
			.filter_map(|value| value.as_str().map(String::from))
	};
	list("ids").zip(list("options")).collect()
}

fn character_buttons() -> Vec<FilterItem> {
	filter_options("character")
		.into_iter()
		.filter(|(id, _)| !id.is_empty())
		.map(|(id, name)| FilterItem {
			title: name,
			values: Some(vec![FilterValue::Select {
				id: "character".into(),
				value: id,
			}]),
		})
		.collect()
}

/// Every comic on a character's page. The site puts them all on one page.
pub fn character(id: &str, page: i32) -> Result<MangaPageResult> {
	let mut entries: Vec<Manga> = Vec::new();
	if page == 1 {
		let html = Request::get(format!("{BASE_URL}/character/{id}/"))?
			.timeout(20.0)
			.batcave_html()?;
		let mut seen = BTreeSet::new();
		if let Some(cards) = html.select(".char-page a.char-card-link") {
			// Related characters use the same cards; only comics have a series key.
			entries.extend(
				cards
					.filter_map(|card| manga(&card, ".char-card-title"))
					.filter(|entry| seen.insert(entry.key.clone())),
			);
		}
		if entries.is_empty() {
			bail!("BatCave returned no comics for this character. Verify access and retry.")
		}
	}
	Ok(MangaPageResult {
		entries,
		has_next_page: false,
	})
}

/// Everything on Home that comes from the homepage itself. Missing sections are
/// left out; an empty result means the page had none of them.
pub fn home_sections(html: &Document) -> Vec<HomeComponent> {
	let mut components = Vec::new();
	let section = |title: &str, value: HomeComponentValue| HomeComponent {
		title: Some(title.into()),
		value,
		..Default::default()
	};

	let hot = cards(
		html,
		"section.sect--hot:not(.sect--worth-starting) .sect__content > a.grid-item",
		".poster__title",
	);
	components.extend(reel("Hot new releases".into(), home_links(hot), None));

	let latest: Vec<MangaWithChapter> = html
		.select(".sect--latest li.latest")
		.map(|rows| rows.filter_map(|row| newest_issue(&row)).collect())
		.unwrap_or_default();
	if !latest.is_empty() {
		components.push(section(
			"Newest issues",
			HomeComponentValue::MangaChapterList {
				page_size: Some(5),
				entries: latest,
				listing: listing("recently-updated", "Recently updated"),
			},
		));
	}

	let genres = genre_filters(html);
	if !genres.is_empty() {
		components.push(section(
			"Browse by genre",
			HomeComponentValue::Filters(genres),
		));
	}

	let top = sidebar(html, "Top-rated comics");
	if !top.is_empty() {
		components.push(section(
			"Top rated",
			HomeComponentValue::MangaList {
				ranking: true,
				page_size: Some(5),
				entries: home_links(top),
				listing: listing("top-rated", "Top rated"),
			},
		));
	}

	let worth = cards(
		html,
		"section.sect--worth-starting .sect__content > a.grid-item",
		".poster__title",
	);
	let added = sidebar(html, "Just added: fresh comics");
	if components.is_empty() && worth.is_empty() && added.is_empty() {
		return components;
	}
	// The publisher and character buttons are fixed, so they only join a page that had content.
	// Rows of covers separate the button blocks.
	let buttons = |title, filters| section(title, HomeComponentValue::Filters(filters));
	components.push(buttons(
		"Browse by publisher",
		PUBLISHERS
			.iter()
			.map(|(name, id)| filter_button(name, "publisher", id))
			.collect(),
	));
	components.extend(reel(
		"Series worth starting".into(),
		home_links(worth),
		None,
	));
	components.push(buttons("Browse by character", character_buttons()));
	components.extend(reel(
		"Just added".into(),
		home_links(added),
		listing("just-added", "Just added"),
	));
	components
}

fn genre_name(label: &str) -> &str {
	label
		.rsplit_once(" (")
		.map_or(label, |(name, _)| name)
		.trim()
}

fn genre_listing(id: &str, name: String) -> Option<Listing> {
	let value = id.parse::<u32>().ok()?;
	if !(1..=49).contains(&value) || value.to_string() != id {
		return None;
	}
	Some(Listing {
		id: format!("genre:{id}"),
		name,
		..Default::default()
	})
}

pub fn selected_genres(html: &Document, selected: &[String]) -> Vec<Listing> {
	let mut result = Vec::new();
	for id in selected {
		if result.len() == MAX_GENRE_REELS {
			break;
		}
		let Some(elements) = html.select(".sect--genres-home a") else {
			break;
		};
		let expected = format!("/ComicList/g={id}/");
		let Some(element) = elements
			.into_iter()
			.find(|e| e.attr("href").as_deref() == Some(&expected))
		else {
			continue;
		};
		let Some(title) = element.text() else {
			continue;
		};
		if let Some(listing) = genre_listing(id, genre_name(&title).into())
			&& !result.iter().any(|l: &Listing| l.id == listing.id)
		{
			result.push(listing);
		}
	}
	result
}

pub fn listing_url(listing: &Listing, page: i32) -> Option<String> {
	if page < 1 {
		return None;
	}
	let (kind, id) = listing.id.split_once(':')?;
	if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
		return None;
	}
	let path = match kind {
		"guide" => format!("/folder/{id}/"),
		"genre" => {
			genre_listing(id, String::new())?;
			format!("/ComicList/g={id}/")
		}
		_ => return None,
	};
	Some(if page == 1 {
		format!("{BASE_URL}{path}")
	} else {
		format!("{BASE_URL}{path}page/{page}/")
	})
}

pub fn parse_listing(html: &Document, listing: &Listing, page: i32) -> Result<MangaPageResult> {
	let guide = listing.id.starts_with("guide:");
	let selector = if guide {
		"#dle-content .folder-static .folder-item > a"
	} else {
		"#dle-content > .readed"
	};
	let mut entries = Vec::new();
	if let Some(elements) = html.select(selector) {
		for (index, element) in elements.enumerate() {
			let entry = if guide {
				manga(&element, ".poster__title").or_else(|| crate::guides::issue_entry(&element))
			} else {
				catalog_entry(&element)
			};
			// Keep malformed entries explicit instead of silently changing guide order.
			let Some(mut entry) = entry else {
				if guide {
					bail!("Unsupported guide entry. Open this reading guide on BatCave's website.")
				}
				bail!("BatCave returned an invalid comic entry. Verify access and retry.")
			};
			if guide {
				// Aidoku deduplicates whole Manga values when paging lists. A truthful
				// position label keeps intentional repeats distinct without changing keys.
				entry.description = Some(format!(
					"Reading order: page {page}, position {}.",
					index + 1
				));
			}
			entries.push(entry);
		}
	}
	if guide && html.select_first("#dle-content .folder-static").is_none() {
		bail!("Reading guide unavailable. Verify BatCave Access and retry.");
	}
	let has_next_page = page
		.checked_add(1)
		.and_then(|next| listing_url(listing, next))
		.is_some_and(|next_url| {
			html.select(".pagination__pages a")
				.is_some_and(|mut links| {
					links.any(|link| link.attr("abs:href").as_deref() == Some(next_url.as_str()))
				})
		});
	Ok(MangaPageResult {
		entries,
		has_next_page,
	})
}
