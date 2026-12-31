use crate::{
	BASE_URL, discovery,
	helpers::{self, BatCaveHtml},
};
use aidoku::{
	Chapter, Listing, ListingKind, Manga, MangaPageResult, Result, UpdateStrategy, Viewer,
	alloc::{String, Vec, collections::BTreeSet, string::ToString, vec},
	helpers::uri::{decode_uri, encode_uri_component},
	imports::{
		html::{Document, Element},
		net::Request,
	},
	prelude::*,
};

pub fn reader_key(url: &str) -> Option<&str> {
	let path = url.strip_prefix(BASE_URL).unwrap_or(url);
	let (series, issue) = path.strip_prefix("/reader/")?.split_once('/')?;
	if [series, issue]
		.iter()
		.any(|value| value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()))
	{
		return None;
	}
	Some(path)
}

pub fn issue_entry(element: &Element) -> Option<Manga> {
	let url = element.attr("abs:href")?;
	Some(Manga {
		key: reader_key(&url)?.into(),
		title: discovery::text(element, ".poster__title")?,
		cover: discovery::cover(element),
		url: Some(url),
		viewer: Viewer::LeftToRight,
		..Default::default()
	})
}

pub fn update_issue(mut manga: Manga, needs_details: bool, needs_chapters: bool) -> Manga {
	if manga.title.trim().is_empty() {
		manga.title = "Comic issue".into();
	}
	manga.url = Some(format!("{BASE_URL}{}", manga.key));
	manga.viewer = Viewer::LeftToRight;
	if needs_details && manga.description.is_none() {
		manga.description = Some("An individual issue from a BatCave reading guide.".into());
	}
	if needs_chapters {
		manga.chapters = Some(vec![Chapter {
			key: manga.key.clone(),
			title: Some(manga.title.clone()),
			url: manga.url.clone(),
			thumbnail: manga.cover.clone(),
			..Default::default()
		}]);
	}
	manga
}

/// The guide ID in a `/folder/{id}/` path or URL.
pub fn folder_id(url: &str) -> Option<&str> {
	let path = url.strip_prefix(BASE_URL).unwrap_or(url);
	let id = path.strip_prefix("/folder/")?.strip_suffix('/')?;
	if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
		return None;
	}
	Some(id)
}

pub fn listing(id: &str, name: String) -> Listing {
	Listing {
		id: format!("guide:{id}"),
		name,
		kind: ListingKind::List,
	}
}

/// A guide shown as a comic. Its page holds only a link to the reading order.
pub fn guide_manga(id: &str, title: String, cover: Option<String>) -> Manga {
	Manga {
		key: format!("/folder/{id}/"),
		title,
		cover,
		url: Some(format!("{BASE_URL}/folder/{id}/")),
		..Default::default()
	}
}

// A guide page lists its whole reading order, so these bound the requests per open.
// The page cap covers about 6,000 entries; each series entry costs one more request.
const MAX_GUIDE_PAGES: i32 = 100;
const MAX_SERIES: usize = 60;
const BATCH_SIZE: usize = 5;

struct Contents {
	intro: Option<String>,
	/// The site's count of comics in the guide.
	total: Option<u32>,
	/// `None` when the guide is too large to list.
	chapters: Option<Vec<Chapter>>,
}

/// Fills a guide page with its description and reading order as chapters.
pub fn update_guide(mut manga: Manga, needs_details: bool, needs_chapters: bool) -> Result<Manga> {
	if manga.title.trim().is_empty() {
		manga.title = "Reading guide".into();
	}
	manga.url = Some(format!("{BASE_URL}{}", manga.key));
	manga.viewer = Viewer::LeftToRight;
	manga.update_strategy = UpdateStrategy::Never;
	let id = folder_id(&manga.key).ok_or(error!("Invalid reading guide"))?;
	if needs_chapters {
		let contents = contents(id)?;
		if let Some(chapters) = contents.chapters {
			let summary = format!("{} issues in reading order.", chapters.len());
			manga.description = Some(match contents.intro {
				Some(intro) => format!("{intro}\n\n{summary}"),
				None => summary,
			});
			manga.chapters = Some(chapters);
		} else {
			// Too many requests to list here, so link to the paged reading order. Aidoku
			// collapses long descriptions, so the link has to be the first line.
			let label = match contents.total {
				Some(total) => format!("Browse all {total} comics →"),
				None => "Browse the full list →".into(),
			};
			let mut description = format!(
				"[{label}]({})  \nToo big to show as chapters, so it opens as a list.",
				list_url(&manga.key, &manga.title)
			);
			if let Some(intro) = contents.intro {
				description.push_str("\n\n");
				description.push_str(&intro);
			}
			manga.description = Some(description);
			manga.chapters = Some(Vec::new());
		}
	} else if needs_details {
		let url = discovery::listing_url(&listing(id, String::new()), 1)
			.ok_or(error!("Invalid reading guide"))?;
		if let Some(intro) = intro(&fetch(url)?) {
			manga.description = Some(intro);
		}
	}
	Ok(manga)
}

/// A link to the guide's list that carries its name, as the app only passes
/// the address back to the source.
fn list_url(key: &str, name: &str) -> String {
	// Parentheses would end the Markdown link early.
	let name = encode_uri_component(name)
		.replace('(', "%28")
		.replace(')', "%29");
	format!("{BASE_URL}{key}?name={name}")
}

/// The guide ID and name in a guide link.
pub fn guide_link(path: &str) -> Option<(&str, String)> {
	let (path, query) = path.split_once('?').unwrap_or((path, ""));
	let name = query
		.split('&')
		.find_map(|pair| pair.strip_prefix("name="))
		.map(decode_uri)
		.filter(|name| !name.trim().is_empty());
	Some((
		folder_id(path)?,
		name.unwrap_or_else(|| "Reading order".into()),
	))
}

/// A Markdown link to each reading guide that includes a series.
pub fn series_guides(html: &Document) -> Vec<String> {
	html.select(".page__tags > a")
		.map(|elements| {
			elements
				.filter_map(|element| {
					let url = element.attr("abs:href")?;
					folder_id(&url)?;
					// The guide's size sits in a nested span, outside its own text.
					let name = element.own_text()?;
					let name = name.trim();
					if name.is_empty() {
						return None;
					}
					let label = name.replace('[', "\\[").replace(']', "\\]");
					let path = url.strip_prefix(BASE_URL)?;
					Some(format!("[{label} →]({})", list_url(path, name)))
				})
				.collect()
		})
		.unwrap_or_default()
}

/// The curator's own description of the guide.
fn intro(html: &Document) -> Option<String> {
	html.select_first("#dle-content .p8h-fintro")?
		.text()
		.filter(|text| !text.trim().is_empty())
}

/// The highest page number the pagination links to.
fn linked_pages(html: &Document) -> i32 {
	html.select(".pagination__pages a")
		.and_then(|links| {
			links
				.filter_map(|link| link.attr("abs:href"))
				.map(|url| last_page(&url))
				.max()
		})
		.unwrap_or(1)
}

fn series_count(entries: &[Manga]) -> usize {
	entries
		.iter()
		.filter(|entry| reader_key(&entry.key).is_none())
		.count()
}

/// Reads every guide page, several at a time, then lists its issues. Any failed
/// request fails the whole guide, so Aidoku never drops saved chapters.
fn contents(id: &str) -> Result<Contents> {
	let listing = listing(id, String::new());
	let url = |page| discovery::listing_url(&listing, page).ok_or(error!("Invalid reading guide"));

	let html = fetch(url(1)?)?;
	let intro = intro(&html);
	let total = discovery::select_text(&html, "#dle-content .p8h-fmeta")
		.and_then(|meta| meta.split_whitespace().next()?.parse().ok());
	let mut last = linked_pages(&html);
	let first = discovery::parse_listing(&html, &listing, 1)?;
	let mut entries = first.entries;
	let mut has_next = first.has_next_page;
	let mut next = 2;
	while has_next && next <= MAX_GUIDE_PAGES && last <= MAX_GUIDE_PAGES {
		let end = last.max(next).min(next + BATCH_SIZE as i32 - 1);
		let mut requests = Vec::new();
		for page in next..=end {
			requests.push(helpers::prepare(Request::get(url(page)?)?.timeout(15.0)));
		}
		for (page, response) in (next..=end).zip(Request::send_all(requests)) {
			let Ok(response) = response else {
				bail!("Could not load a page of this guide. Try again.");
			};
			let html = helpers::check(response.get_html()?)?;
			last = last.max(linked_pages(&html));
			let result = discovery::parse_listing(&html, &listing, page)?;
			has_next = result.has_next_page;
			entries.extend(result.entries);
		}
		if series_count(&entries) > MAX_SERIES {
			break;
		}
		next = end + 1;
	}

	let complete = !has_next && last <= MAX_GUIDE_PAGES && series_count(&entries) <= MAX_SERIES;
	let chapters = if complete {
		Some(chapters(&entries)?)
	} else {
		None
	};
	Ok(Contents {
		intro,
		total,
		chapters,
	})
}

fn last_page(url: &str) -> i32 {
	url.trim_end_matches('/')
		.rsplit_once("/page/")
		.and_then(|(_, page)| page.parse().ok())
		.unwrap_or(1)
}

/// Every issue in the guide, newest first as Aidoku expects (last in the guide first).
fn chapters(entries: &[Manga]) -> Result<Vec<Chapter>> {
	let series: Vec<&Manga> = entries
		.iter()
		.filter(|entry| reader_key(&entry.key).is_none())
		.collect();

	let mut series_lists = Vec::new();
	for batch in series.chunks(BATCH_SIZE) {
		let mut requests = Vec::new();
		for entry in batch {
			let request = Request::get(format!("{BASE_URL}{}", entry.key))?.timeout(15.0);
			requests.push(helpers::prepare(request));
		}
		for response in Request::send_all(requests) {
			let Ok(response) = response else {
				bail!("Could not load a series in this guide. Try again.");
			};
			let html = helpers::check(response.get_html()?)?;
			let mut list = crate::series_chapters(&html, "")?;
			list.reverse();
			series_lists.push(list);
		}
	}

	let mut series_lists = series_lists.into_iter();
	let mut ordered: Vec<Chapter> = Vec::new();
	let mut seen = BTreeSet::new();
	for entry in entries {
		let list = if reader_key(&entry.key).is_some() {
			vec![Chapter {
				key: entry.key.clone(),
				title: Some(entry.title.clone()),
				url: entry.url.clone(),
				..Default::default()
			}]
		} else {
			series_lists
				.next()
				.ok_or(error!("Missing series in reading guide"))?
		};
		for chapter in list {
			// Aidoku stores one chapter per key, so a repeat keeps its first position.
			if seen.insert(chapter.key.clone()) {
				ordered.push(chapter);
			}
		}
	}

	for (index, chapter) in ordered.iter_mut().enumerate() {
		let title = chapter.title.take().unwrap_or_default();
		chapter.title = Some(format!("{:03} · {title}", index + 1));
		// Numbers repeat between series, and the reader would skip them as duplicates.
		chapter.chapter_number = None;
		chapter.date_uploaded = None;
	}
	ordered.reverse();
	Ok(ordered)
}

fn tile(element: &Element) -> Option<(String, String, Option<String>)> {
	let url = element.attr("abs:href")?;
	let id = folder_id(url.strip_prefix(BASE_URL)?)?.to_string();
	let title = discovery::text(element, ".folder-tile__title")?;
	let image_url = element
		.select_first("img.folder-tile__poster")
		.and_then(|image| {
			["abs:data-src", "abs:src"].into_iter().find_map(|attr| {
				image
					.attr(attr)
					.filter(|v| v.starts_with("http://") || v.starts_with("https://"))
			})
		});
	Some((id, title, image_url))
}

// Signed out, catalog page one is a single grid: the starter packs, then as many
// community guides as every later page holds. Who made a guide says nothing.
const COMMUNITY_PAGE_SIZE: usize = 24;

fn grid_tiles(html: &Document) -> Vec<Element> {
	html.select("#dle-content .js-folder-catalog a.folder-tile__link")
		.map(|cards| cards.collect())
		.unwrap_or_default()
}

/// The labelled "Starter packs" section, when the catalog has one.
fn starter_section(html: &Document) -> Option<Element> {
	html.select("#dle-content .folder-static")?.find(|section| {
		discovery::text(section, ".sect__title")
			.is_some_and(|title| title.trim().eq_ignore_ascii_case("Starter packs"))
	})
}

/// Starter packs on catalog page one, from their own section when it has one.
fn starter_tiles(html: &Document) -> Vec<Element> {
	if let Some(section) = starter_section(html) {
		return section
			.select("a.folder-tile__link")
			.map(|cards| cards.collect())
			.unwrap_or_default();
	}
	let mut tiles = grid_tiles(html);
	tiles.truncate(tiles.len().saturating_sub(COMMUNITY_PAGE_SIZE));
	tiles
}

fn community_tiles(html: &Document, page: i32) -> Vec<Element> {
	let mut tiles = grid_tiles(html);
	// A labelled starter section can share the grid class, so leave its packs out.
	if let Some(section) = starter_section(html) {
		let starters: Vec<String> = section
			.select("a.folder-tile__link")
			.map(|cards| cards.filter_map(|card| card.attr("href")).collect())
			.unwrap_or_default();
		tiles.retain(|card| !card.attr("href").is_some_and(|url| starters.contains(&url)));
	} else if page == 1 {
		tiles.drain(..tiles.len().saturating_sub(COMMUNITY_PAGE_SIZE));
	}
	tiles
}

fn mangas(tiles: Vec<Element>) -> Vec<Manga> {
	tiles
		.iter()
		.filter_map(|element| {
			let (id, title, cover) = tile(element)?;
			Some(guide_manga(&id, title, cover))
		})
		.collect()
}

fn fetch(url: String) -> Result<Document> {
	Request::get(url)?.timeout(15.0).batcave_html()
}

/// The Starter guides or Community guides catalog, optionally searched.
pub fn catalog(starter: bool, query: Option<&str>, page: i32) -> Result<MangaPageResult> {
	let mut result = MangaPageResult {
		entries: Vec::new(),
		has_next_page: false,
	};
	if page < 1 || (page > 1 && (starter || query.is_some())) {
		return Ok(result);
	}
	if starter {
		let html = fetch(format!("{BASE_URL}/folder/"))?;
		result.entries = mangas(starter_tiles(&html));
		if let Some(query) = query {
			let query = query.to_lowercase();
			result
				.entries
				.retain(|guide| guide.title.to_lowercase().contains(&query));
		} else if result.entries.is_empty() {
			bail!("Starter packs unavailable. Verify BatCave Access and retry.")
		}
	} else if let Some(query) = query {
		// The website accepts 2 to 60 characters and returns a single page.
		if !(2..=60).contains(&query.chars().count()) {
			return Ok(result);
		}
		let html = fetch(format!(
			"{BASE_URL}/folder/?q={}",
			encode_uri_component(query)
		))?;
		result.entries = mangas(community_tiles(&html, 0));
	} else {
		let url = if page == 1 {
			format!("{BASE_URL}/folder/")
		} else {
			format!("{BASE_URL}/folder/page/{page}/")
		};
		let html = fetch(url)?;
		result.entries = mangas(community_tiles(&html, page));
		if result.entries.is_empty() {
			bail!("Reading guides unavailable. Verify BatCave Access and retry.")
		}
		let next = page
			.checked_add(1)
			.map(|next| format!("{BASE_URL}/folder/page/{next}/"));
		result.has_next_page = html
			.select(".pagination__pages a")
			.is_some_and(|mut links| links.any(|link| link.attr("abs:href") == next));
	}
	Ok(result)
}
