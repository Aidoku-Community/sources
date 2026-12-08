use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link, Listing,
	MangaWithChapter, Result,
	alloc::{Vec, collections::BTreeSet, format, vec},
	imports::{html::Document, net::Request, std::send_partial_result},
	prelude::*,
};

use crate::{
	MangaKatana,
	helpers::{BASE_URL, card, chapter_from_row, checked_html},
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

fn hot_updates(doc: &Document) -> Vec<Link> {
	let mut seen = BTreeSet::new();
	doc.select("#hot_update .item")
		.map(|items| {
			items
				.filter_map(|item| card(&item))
				.filter(|manga| seen.insert(manga.key.clone()))
				.map(Link::from)
				.collect()
		})
		.unwrap_or_default()
}

fn new_manga(doc: &Document) -> Vec<Link> {
	doc.select("#book_list > .item")
		.map(|items| {
			items
				.filter_map(|item| card(&item).map(Link::from))
				.collect()
		})
		.unwrap_or_default()
}

fn latest_updates(doc: &Document) -> Vec<MangaWithChapter> {
	doc.select("#book_list > .item")
		.map(|items| {
			items
				.filter_map(|item| {
					Some(MangaWithChapter {
						manga: card(&item)?,
						chapter: chapter_from_row(&item, false)?,
					})
				})
				.collect()
		})
		.unwrap_or_default()
}

pub fn layout(homepage: Option<&Document>, new_page: Option<&Document>) -> HomeLayout {
	let mut components = Vec::new();

	if let Some(doc) = homepage {
		let entries = hot_updates(doc);
		if !entries.is_empty() {
			components.push(component(
				"Hot Updates",
				HomeComponentValue::MangaList {
					ranking: true,
					page_size: Some(3),
					entries,
					listing: None,
				},
			));
		}
	}

	if let Some(doc) = new_page {
		let entries = new_manga(doc);
		if !entries.is_empty() {
			components.push(component(
				"New Manga",
				HomeComponentValue::Scroller {
					entries,
					listing: Some(listing("new", "New Manga")),
				},
			));
		}
	}

	if let Some(doc) = homepage {
		let entries = latest_updates(doc);
		if !entries.is_empty() {
			components.push(component(
				"Latest Updates",
				HomeComponentValue::MangaChapterList {
					page_size: Some(5),
					entries,
					listing: Some(listing("latest", "Latest Updates")),
				},
			));
		}
	}

	HomeLayout { components }
}

impl Home for MangaKatana {
	fn get_home(&self) -> Result<HomeLayout> {
		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components: vec![
				component("Hot Updates", HomeComponentValue::empty_manga_list()),
				component("New Manga", HomeComponentValue::empty_scroller()),
				component(
					"Latest Updates",
					HomeComponentValue::empty_manga_chapter_list(),
				),
			],
		}));

		let requests = [
			Request::get(BASE_URL)?,
			Request::get(format!("{BASE_URL}/new-manga"))?,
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
			return Err(last_error.unwrap_or_else(|| error!("MangaKatana home page was empty")));
		}
		Ok(built)
	}
}
