use crate::{
	BASE_URL, Mangago,
	helpers::{content_rating, field, listing_url, parse_card, parse_cards, parse_chapter_title},
};
use aidoku::{
	Chapter, Home, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link, Listing,
	Manga, MangaStatus, MangaWithChapter, Result,
	alloc::{string::String, vec, vec::Vec},
	imports::{
		html::{Document, Element},
		net::Request,
		std::{current_date, send_partial_result},
	},
	prelude::*,
};

const NEW: &str = "list/new/all";
const LATEST: &str = "list/latest/all";
const POPULAR: &str = "genre/all";

fn component(title: &str, value: HomeComponentValue) -> HomeComponent {
	HomeComponent {
		title: Some(title.into()),
		subtitle: None,
		value,
	}
}

fn scroller(title: &str, cards: Vec<Manga>, listing: Option<Listing>) -> Option<HomeComponent> {
	(!cards.is_empty()).then(|| {
		component(
			title,
			HomeComponentValue::Scroller {
				entries: cards.into_iter().map(Link::from).collect(),
				listing,
			},
		)
	})
}

fn listing(id: &str, name: &str) -> Listing {
	Listing {
		id: id.into(),
		name: name.into(),
		..Default::default()
	}
}

fn split_names(text: &str) -> Vec<String> {
	text.split([',', '/'])
		.map(str::trim)
		.filter(|name| !name.is_empty())
		.map(Into::into)
		.collect()
}

fn parse_new(row: &Element) -> Option<Manga> {
	let tags = row
		.select_first(".row-4 .gray")
		.and_then(|el| el.text())
		.map(|text| split_names(&text))
		.unwrap_or_default();
	// The list marks a series' status only with the icon behind its title.
	let status = row
		.select_first(".tit a")
		.and_then(|el| el.attr("style"))
		.map(|style| {
			if style.contains("manga_opened") {
				MangaStatus::Ongoing
			} else if style.contains("manga_closed") {
				MangaStatus::Completed
			} else {
				MangaStatus::Unknown
			}
		})
		.unwrap_or_default();
	Some(Manga {
		authors: field(row, "Author:").map(|text| split_names(&text)),
		// The desktop page ends each summary with its expand button.
		description: field(row, "Summary:")
			.map(|text| text.strip_suffix(" +").unwrap_or(&text).into()),
		content_rating: content_rating(&tags),
		tags: Some(tags),
		status,
		..parse_card(row)?
	})
}

fn parse_latest(row: &Element) -> Option<MangaWithChapter> {
	let link = row.select_first("a.chico")?;
	let (volume_number, chapter_number, title) = parse_chapter_title(&link.text()?);
	Some(MangaWithChapter {
		manga: parse_card(row)?,
		chapter: Chapter {
			key: link.attr("abs:href")?.strip_prefix(BASE_URL)?.into(),
			title,
			volume_number,
			chapter_number,
			date_uploaded: field(row, "Update Date:").and_then(|age| {
				let (amount, unit) = age.split_once(' ')?;
				let seconds = match unit.trim_end_matches('s') {
					"second" => 1,
					"minute" => 60,
					"hour" => 3600,
					"day" => 86400,
					_ => return None,
				};
				Some(current_date() - amount.parse::<i64>().ok()? * seconds)
			}),
			..Default::default()
		},
	})
}

pub fn layout(mut pages: impl Iterator<Item = Option<Document>>) -> HomeLayout {
	let mut page = || pages.next().flatten();
	let mut components = Vec::new();

	let entries: Vec<_> = page()
		.and_then(|html| html.select(".pic_list > li"))
		.map(|rows| rows.filter_map(|row| parse_new(&row)).collect())
		.unwrap_or_default();
	if !entries.is_empty() {
		components.push(component(
			"New Manga",
			HomeComponentValue::BigScroller {
				entries,
				auto_scroll_interval: Some(5.0),
			},
		));
	}

	let entries: Vec<_> = page()
		.and_then(|html| {
			html.select("div:has(> h2)")?
				.find(|heading| heading.text().as_deref() == Some("Week's Top"))?
				.next()
		})
		.map(|section| parse_cards(section.select(".updatesli")))
		.unwrap_or_default()
		.into_iter()
		.map(Link::from)
		.collect();
	if !entries.is_empty() {
		components.push(component(
			"Week's Top",
			HomeComponentValue::MangaList {
				ranking: true,
				page_size: Some(3),
				entries,
				listing: None,
			},
		));
	}

	let front = page();
	if let Some(html) = &front {
		// The phone page's row goes on for 250 series.
		let mut featured =
			parse_cards(html.select("#popular_manga_list .updatesli, #recommand li"));
		featured.truncate(20);
		components.extend(scroller("Featured Manga", featured, None));
	}

	if let Some(html) = page() {
		components.extend(scroller(
			"Popular Manga",
			parse_cards(html.select(".updatesli")),
			Some(listing(POPULAR, "Popular Manga")),
		));
	}

	let entries: Vec<_> = page()
		.and_then(|html| html.select(".pic_list > li"))
		.map(|rows| rows.filter_map(|row| parse_latest(&row)).collect())
		.unwrap_or_default();
	if !entries.is_empty() {
		components.push(component(
			"Latest Update",
			HomeComponentValue::MangaChapterList {
				page_size: Some(5),
				entries,
				listing: Some(listing(LATEST, "Latest Update")),
			},
		));
	}

	if let Some(sections) = front.and_then(|html| html.select("#top_genres > ul")) {
		components.extend(sections.filter_map(|section| {
			let link = section.select_first(".li_title a")?;
			let title = link.text()?;
			// The phone page's links hold raw spaces, which `abs:href` can't read before iOS 17.
			let href = link.attr("href")?;
			let id = href
				.strip_prefix(BASE_URL)
				.unwrap_or(&href)
				.trim_matches('/');
			scroller(
				&title,
				parse_cards(section.select(".updatesli")),
				Some(listing(id, &title)),
			)
		}));
	}

	HomeLayout { components }
}

impl Home for Mangago {
	fn get_home(&self) -> Result<HomeLayout> {
		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components: vec![
				component("New Manga", HomeComponentValue::empty_big_scroller()),
				component("Week's Top", HomeComponentValue::empty_manga_list()),
				component("Featured Manga", HomeComponentValue::empty_scroller()),
				component("Popular Manga", HomeComponentValue::empty_scroller()),
				component(
					"Latest Update",
					HomeComponentValue::empty_manga_chapter_list(),
				),
			],
		}));

		let mut last_error = None;
		let pages = Request::send_all([
			Request::get(listing_url(NEW, 1))?,
			Request::get(format!("{BASE_URL}/topmanga/"))?,
			Request::get(BASE_URL)?,
			Request::get(listing_url(POPULAR, 1))?,
			Request::get(listing_url(LATEST, 1))?,
		])
		.into_iter()
		.map(|response| {
			let response = response?;
			let status = response.status_code();
			if status != 200 {
				bail!("The site answered HTTP {status}");
			}
			Ok(response.get_html()?)
		})
		.map(|page: Result<Document>| page.map_err(|error| last_error = Some(error)).ok());

		let layout = layout(pages);
		if layout.components.is_empty() {
			return Err(last_error.unwrap_or_else(|| error!("No home sections")));
		}
		Ok(layout)
	}
}
