use aidoku::{
	Chapter, Home, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link, Listing,
	MangaWithChapter, Result,
	alloc::{Vec, format, vec},
	imports::{
		html::{Document, ElementList},
		net::Request,
		std::{parse_date_with_options, send_partial_result},
	},
	prelude::*,
};

use crate::{
	MangaPill,
	helpers::{BASE_URL, attr, card, chapter_key, checked_html, parse_chapter_label, unique_cards},
};

fn component(title: &str, value: HomeComponentValue) -> HomeComponent {
	HomeComponent {
		title: Some(title.into()),
		subtitle: None,
		value,
	}
}

fn listing(id: &str, name: &str) -> Listing {
	Listing {
		id: id.into(),
		name: name.into(),
		..Default::default()
	}
}

// Match `h4` headings in Rust instead of `:contains(...)`, which `scraper` rejects in tests.
fn section_items(doc: &Document, heading: &str) -> Option<ElementList> {
	let section = doc.select("div")?.rfind(|div| {
		div.select_first("h4").and_then(|h| h.text()).as_deref() == Some(heading)
			&& div.select_first(".grid > div").is_some()
	})?;
	section.select(".grid > div")
}

fn new_chapters(doc: &Document) -> Vec<MangaWithChapter> {
	let Some(items) = section_items(doc, "New Chapters") else {
		return Vec::new();
	};
	items
		.filter_map(|item| {
			let manga = card(&item)?;
			let link = item.select_first("a[href^='/chapters/']")?;
			let key = chapter_key(&attr(&link, "href")?)?;
			let label = item
				.select_first("a[href^='/chapters/'] div")
				.and_then(|el| el.text())
				.unwrap_or_default();
			let (chapter_number, title, scanlators) = parse_chapter_label(&label);
			let date_uploaded = item
				.select_first("time-ago")
				.and_then(|el| attr(&el, "datetime"))
				.and_then(|d| {
					parse_date_with_options(&d, "yyyy-MM-dd'T'HH:mm:ssXXX", "en_US_POSIX", "UTC")
				});
			Some(MangaWithChapter {
				manga,
				chapter: Chapter {
					key,
					title,
					chapter_number,
					scanlators,
					date_uploaded,
					..Default::default()
				},
			})
		})
		.collect()
}

pub fn layout(homepage: Option<&Document>, new_page: Option<&Document>) -> HomeLayout {
	let mut components = Vec::new();

	if let Some(doc) = homepage {
		let featured: Vec<Link> = doc
			.select(".featured-grid > div")
			.map(unique_cards)
			.unwrap_or_default()
			.into_iter()
			.map(Link::from)
			.collect();
		if !featured.is_empty() {
			components.push(component(
				"Featured Chapters",
				HomeComponentValue::Scroller {
					entries: featured,
					listing: None,
				},
			));
		}

		let latest = new_chapters(doc);
		if !latest.is_empty() {
			components.push(component(
				"New Chapters",
				HomeComponentValue::MangaChapterList {
					page_size: Some(5),
					entries: latest,
					listing: Some(listing("chapters", "Recent Chapters")),
				},
			));
		}
	}

	if let Some(doc) = new_page {
		let entries: Vec<Link> = doc
			.select(".grid > div:not([class])")
			.map(unique_cards)
			.unwrap_or_default()
			.into_iter()
			.map(Link::from)
			.collect();
		if !entries.is_empty() {
			components.push(component(
				"Recently Added Mangas",
				HomeComponentValue::Scroller {
					entries,
					listing: Some(listing("new", "New Mangas")),
				},
			));
		}
	}

	if let Some(doc) = homepage
		&& let Some(items) = section_items(doc, "Trending Mangas")
	{
		let entries: Vec<Link> = unique_cards(items).into_iter().map(Link::from).collect();
		if !entries.is_empty() {
			components.push(component(
				"Trending Mangas",
				HomeComponentValue::MangaList {
					ranking: true,
					page_size: Some(5),
					entries,
					listing: None,
				},
			));
		}
	}

	HomeLayout { components }
}

impl Home for MangaPill {
	fn get_home(&self) -> Result<HomeLayout> {
		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components: vec![
				component("Featured Chapters", HomeComponentValue::empty_scroller()),
				component(
					"New Chapters",
					HomeComponentValue::empty_manga_chapter_list(),
				),
				component(
					"Recently Added Mangas",
					HomeComponentValue::empty_scroller(),
				),
				component("Trending Mangas", HomeComponentValue::empty_manga_list()),
			],
		}));

		let requests = [
			Request::get(BASE_URL)?,
			Request::get(format!("{BASE_URL}/mangas/new"))?,
		];
		let mut last_error = None;
		let docs: Vec<Option<Document>> = Request::send_all(requests)
			.into_iter()
			.map(|res| {
				res.map_err(Into::into)
					.and_then(|r| checked_html(&r))
					.map_err(|err| last_error = Some(err))
					.ok()
			})
			.collect();
		let mut docs = docs.into_iter();
		let home_doc = docs.next().flatten();
		let new_doc = docs.next().flatten();
		let built = layout(home_doc.as_ref(), new_doc.as_ref());
		if built.components.is_empty() {
			return Err(last_error.unwrap_or_else(|| error!("MangaPill home page was empty")));
		}
		Ok(built)
	}
}
