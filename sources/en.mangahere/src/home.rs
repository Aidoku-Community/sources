use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link, Listing,
	MangaWithChapter, Result,
	alloc::{Vec, format},
	imports::{html::Document, net::Request, std::send_partial_result},
	prelude::*,
};

use crate::{
	MangaHere,
	helpers::{
		BASE_URL, HOME_URL, attr, card, chapter_from_key, chapter_key, checked_html, parse_date,
		request,
	},
};

// Listing id and title of each row, in order.
const ROWS: [(&str, &str); 6] = [
	("hot", "Hot Manga Releases"),
	("recommended", "Recommended"),
	("new", "New Manga Releases"),
	("latest", "Latest Updates"),
	("trending", "Trending Manga"),
	("ranking", "Ranking (Weekly)"),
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
		let value = match id {
			"latest" => HomeComponentValue::empty_manga_chapter_list(),
			"ranking" => HomeComponentValue::empty_manga_list(),
			_ => HomeComponentValue::empty_scroller(),
		};
		component(title, value)
	});
	HomeLayout {
		components: rows.collect(),
	}
}

fn row(doc: &Document, title: &str) -> Vec<Link> {
	doc.select(".manga-list")
		.and_then(|mut rows| {
			rows.find(|row| {
				row.select_first(".manga-list-title")
					.and_then(|heading| heading.text())
					.is_some_and(|heading| heading == title)
			})
		})
		.and_then(|row| row.select("ul.manga-list-2 > li"))
		.map(|items| {
			items
				.filter_map(|item| card(&item).map(Link::from))
				.collect()
		})
		.unwrap_or_default()
}

// The ranking slides hold five series each: two for the week, then the month's and the total's.
fn weekly_ranking(doc: &Document) -> Vec<Link> {
	doc.select("#rank_list .swiper-slide")
		.into_iter()
		.flatten()
		.take(2)
		.filter_map(|slide| slide.select("li"))
		.flatten()
		.filter_map(|item| card(&item).map(Link::from))
		.collect()
}

fn latest_updates(doc: &Document) -> Vec<MangaWithChapter> {
	doc.select("ul.manga-list-4-list > li")
		.map(|items| {
			items
				.filter_map(|item| {
					let link = item.select_first(".manga-list-4-item-part a")?;
					let mut chapter = chapter_from_key(chapter_key(&attr(&link, "href")?)?);
					chapter.date_uploaded = item
						.select_first(".manga-list-4-item-subtitle span")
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
			name: title.into(),
			..Default::default()
		});
		let value = match id {
			"latest" => {
				let entries = latest_updates(latest?);
				if entries.is_empty() {
					return None;
				}
				HomeComponentValue::MangaChapterList {
					page_size: Some(4),
					entries,
					listing,
				}
			}
			"ranking" => {
				let entries = weekly_ranking(home?);
				if entries.is_empty() {
					return None;
				}
				HomeComponentValue::MangaList {
					ranking: true,
					page_size: Some(4),
					entries,
					listing,
				}
			}
			_ => {
				let entries = row(home?, title);
				if entries.is_empty() {
					return None;
				}
				HomeComponentValue::Scroller { entries, listing }
			}
		};
		Some(component(title, value))
	});
	HomeLayout {
		components: rows.collect(),
	}
}

impl Home for MangaHere {
	fn get_home(&self) -> Result<HomeLayout> {
		send_partial_result(&HomePartialResult::Layout(skeleton()));

		let requests = [request(HOME_URL)?, request(&format!("{BASE_URL}/latest/"))?];
		let mut last_error = None;
		let docs: Vec<Option<Document>> = Request::send_all(requests)
			.into_iter()
			.map(|response| {
				response
					.map_err(Into::into)
					.and_then(|response| checked_html(&response))
					.map_err(|err| last_error = Some(err))
					.ok()
			})
			.collect();
		let mut docs = docs.into_iter();
		let home = docs.next().flatten();
		let latest = docs.next().flatten();
		let layout = layout(home.as_ref(), latest.as_ref());
		if layout.components.is_empty() {
			return Err(last_error.unwrap_or_else(|| error!("MangaHere home page was empty")));
		}
		Ok(layout)
	}
}
