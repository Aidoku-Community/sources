use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link, Listing,
	MangaWithChapter, Result,
	alloc::{Vec, format},
	imports::{html::Document, net::Request, std::send_partial_result},
	prelude::*,
};

use crate::{
	MangaHome,
	helpers::{BASE_URL, card, chapter_from_key, chapter_key, checked_html, parse_date},
};

// Listing id and title of each row, in order.
const ROWS: [(&str, &str); 5] = [
	("featured", "Featured Manga"),
	("hotyaoi", "Hot Yaoi Manga Releases"),
	("latest", "Latest Releases"),
	("new", "New Shoujo Manga"),
	("completed", "Completed Shoujo Manga"),
];

fn component(title: &str, value: HomeComponentValue) -> HomeComponent {
	HomeComponent {
		title: Some(title.into()),
		subtitle: None,
		value,
	}
}

fn skeleton() -> HomeLayout {
	let rows = ROWS.into_iter().map(|(id, title)| {
		let value = if id == "latest" {
			HomeComponentValue::empty_manga_chapter_list()
		} else {
			HomeComponentValue::empty_scroller()
		};
		component(title, value)
	});
	HomeLayout {
		components: rows.collect(),
	}
}

fn row(doc: &Document, id: &str) -> Vec<Link> {
	doc.select(format!(".recommend-{id} li"))
		.map(|items| {
			items
				.filter_map(|item| card(&item).map(Link::from))
				.collect()
		})
		.unwrap_or_default()
}

fn latest_releases(doc: &Document) -> Vec<MangaWithChapter> {
	doc.select("ul.manga-list > li")
		.map(|items| {
			items
				.filter_map(|item| {
					let link = item.select_first(".m-title a")?;
					let mut chapter = chapter_from_key(chapter_key(&link.attr("href")?)?);
					chapter.date_uploaded = item
						.select_first(".time")
						.and_then(|date| date.text())
						.and_then(|date| parse_date(&date));
					Some(MangaWithChapter {
						manga: card(&item)?,
						chapter,
					})
				})
				.collect()
		})
		.unwrap_or_default()
}

pub fn layout(home: Option<&Document>, latest: Option<&Document>) -> HomeLayout {
	let rows = ROWS.into_iter().filter_map(|(id, title)| {
		let listing = Some(Listing {
			id: id.into(),
			// The list behind this row has every genre.
			name: if id == "new" { "New Manga" } else { title }.into(),
			..Default::default()
		});
		let value = if id == "latest" {
			let entries = latest_releases(latest?);
			if entries.is_empty() {
				return None;
			}
			HomeComponentValue::MangaChapterList {
				page_size: Some(4),
				entries,
				listing,
			}
		} else {
			let entries = row(home?, id);
			if entries.is_empty() {
				return None;
			}
			HomeComponentValue::Scroller { entries, listing }
		};
		Some(component(title, value))
	});
	HomeLayout {
		components: rows.collect(),
	}
}

impl Home for MangaHome {
	fn get_home(&self) -> Result<HomeLayout> {
		send_partial_result(&HomePartialResult::Layout(skeleton()));

		let requests = [
			Request::get(BASE_URL)?,
			Request::get(format!("{BASE_URL}/latest/1.html"))?,
		];
		let mut last_error = None;
		let mut docs = Request::send_all(requests).into_iter().map(|response| {
			response
				.map_err(Into::into)
				.and_then(|response| checked_html(&response))
				.map_err(|err| last_error = Some(err))
				.ok()
		});
		let home = docs.next().flatten();
		let latest = docs.next().flatten();
		let layout = layout(home.as_ref(), latest.as_ref());
		if layout.components.is_empty() {
			return Err(last_error.unwrap_or_else(|| error!("MangaHome home page was empty")));
		}
		Ok(layout)
	}
}
