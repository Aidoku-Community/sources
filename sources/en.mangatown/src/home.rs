use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link, Listing,
	MangaWithChapter, Result,
	alloc::{Vec, format},
	imports::{html::Document, net::Request, std::send_partial_result},
	prelude::*,
};

use crate::{
	MangaTown,
	helpers::{
		BASE_URL, MOBILE_URL, attr, card, cards, chapter_from_key, chapter_key, checked_html,
		parse_date,
	},
};

// Listing id and title of each row, in order.
const ROWS: [(&str, &str); 9] = [
	("hot_total", "Hot Manga Releases"),
	("new", "New Manga Releases"),
	("featured", "Featured Manga Releases"),
	("romance", "Romance Manga Releases"),
	("shounen", "Shounen Manga Releases"),
	("latest", "Latest Releases"),
	("seinen", "Seinen Manga Releases"),
	("shoujo", "Shoujo Manga Releases"),
	("hot_week", "Hot This Week"),
];

fn component(title: &str, value: HomeComponentValue) -> HomeComponent {
	HomeComponent {
		title: Some(title.into()),
		subtitle: None,
		value,
	}
}

fn skeleton() -> HomeLayout {
	HomeLayout {
		components: ROWS
			.into_iter()
			.map(|(id, title)| {
				let value = match id {
					"featured" | "hot_week" => HomeComponentValue::empty_manga_list(),
					"latest" => HomeComponentValue::empty_manga_chapter_list(),
					_ => HomeComponentValue::empty_scroller(),
				};
				component(title, value)
			})
			.collect(),
	}
}

// The site heads its rows "HOT", "NEW" and so on, each followed by "Manga releases".
fn home_row(doc: &Document, title: &str) -> Vec<Link> {
	let name = title.split(' ').next().unwrap_or(title);
	doc.select(".cartoon")
		.and_then(|mut rows| {
			rows.find(|row| {
				row.select_first(".cartoon-left")
					.and_then(|heading| heading.text())
					.and_then(|heading| {
						heading
							.get(..name.len())
							.map(|start| start.eq_ignore_ascii_case(name))
					})
					.unwrap_or_default()
			})
		})
		.and_then(|row| row.select("li"))
		.map(|items| {
			items
				.filter_map(|item| card(&item).map(Link::from))
				.collect()
		})
		.unwrap_or_default()
}

fn latest_releases(doc: &Document) -> Vec<MangaWithChapter> {
	doc.select("ul.manga_pic_list > li")
		.map(|items| {
			items
				.filter_map(|item| {
					let link = item.select_first(".new_chapter a")?;
					let mut chapter = chapter_from_key(chapter_key(&attr(&link, "href")?)?);
					chapter.date_uploaded = item
						.select_first(".new_chapter ~ p.view")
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

pub fn layout(
	home: Option<&Document>,
	latest: Option<&Document>,
	hot_week: Option<&Document>,
) -> HomeLayout {
	let components = ROWS
		.into_iter()
		.filter_map(|(id, title)| {
			let listing = Some(Listing {
				id: id.into(),
				name: title.into(),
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
				let entries = if id == "hot_week" {
					cards(hot_week?).into_iter().map(Link::from).collect()
				} else {
					home_row(home?, title)
				};
				if entries.is_empty() {
					return None;
				}
				if matches!(id, "featured" | "hot_week") {
					HomeComponentValue::MangaList {
						ranking: true,
						page_size: Some(4),
						entries,
						listing,
					}
				} else {
					HomeComponentValue::Scroller { entries, listing }
				}
			};
			Some(component(title, value))
		})
		.collect();
	HomeLayout { components }
}

impl Home for MangaTown {
	fn get_home(&self) -> Result<HomeLayout> {
		send_partial_result(&HomePartialResult::Layout(skeleton()));

		let requests = [
			Request::get(MOBILE_URL)?,
			Request::get(format!("{BASE_URL}/latest/"))?,
			Request::get(format!("{BASE_URL}/hot/?wviews.za"))?,
		];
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
		let hot_week = docs.next().flatten();
		let layout = layout(home.as_ref(), latest.as_ref(), hot_week.as_ref());
		if layout.components.is_empty() {
			return Err(last_error.unwrap_or_else(|| error!("MangaTown home page was empty")));
		}
		Ok(layout)
	}
}
