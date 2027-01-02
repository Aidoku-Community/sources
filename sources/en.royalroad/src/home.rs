use crate::{BASE_URL, RoyalRoad, helpers};
use aidoku::{
	AidokuError, Chapter, Home, HomeComponent, HomeComponentValue, HomeLayout, Link, Listing,
	Manga, MangaWithChapter, Result,
	alloc::Vec,
	imports::{
		html::{Document, Element},
		net::Request,
		std::parse_date_with_options,
	},
	prelude::*,
};

// The site's lists, under its home page's headings
pub const ROWS: [(&str, &str); 5] = [
	("weekly-popular", "Popular This Week"),
	("rising-stars", "Rising Stars"),
	("complete", "Best Completed"),
	("latest-updates", "Latest Updates"),
	("active-popular", "Best Ongoing"),
];

fn featured(card: &Element) -> Option<Manga> {
	Some(Manga {
		description: card
			.select_first("div[id^=description-]")
			.and_then(|description| helpers::plain_text(&description)),
		tags: helpers::tags(card),
		status: helpers::status(card),
		..helpers::card(card)?
	})
}

fn latest(card: &Element) -> Option<MangaWithChapter> {
	let link = card.select_first(".list-item a")?;
	let (number, title) = helpers::parse_chapter_name(&link.select_first("span")?.text()?);
	Some(MangaWithChapter {
		manga: helpers::card(card)?,
		chapter: Chapter {
			key: helpers::chapter_key(&link.attr("href")?)?,
			title,
			chapter_number: number,
			date_uploaded: link
				.select_first("time")
				.and_then(|time| time.attr("datetime"))
				.and_then(|date| {
					parse_date_with_options(
						date,
						"yyyy-MM-dd'T'HH:mm:ss.SSSSSSSXXX",
						"en_US_POSIX",
						"UTC",
					)
				}),
			..Default::default()
		},
	})
}

pub fn row(id: &str, title: &str, html: &Document) -> Option<HomeComponent> {
	let cards = || html.select(helpers::CARD).into_iter().flatten();
	cards().next()?;
	let links = || -> Vec<Link> {
		cards()
			.filter_map(|card| helpers::card(&card))
			.map(Into::into)
			.collect()
	};
	let listing = Some(Listing {
		id: id.into(),
		name: title.into(),
		..Default::default()
	});
	Some(HomeComponent {
		title: Some(title.into()),
		subtitle: None,
		value: match id {
			"weekly-popular" => HomeComponentValue::BigScroller {
				entries: cards().filter_map(|card| featured(&card)).collect(),
				auto_scroll_interval: Some(10.0),
			},
			"rising-stars" => HomeComponentValue::MangaList {
				ranking: true,
				page_size: Some(3),
				entries: links(),
				listing,
			},
			"latest-updates" => HomeComponentValue::MangaChapterList {
				page_size: Some(5),
				entries: cards().filter_map(|card| latest(&card)).collect(),
				listing,
			},
			_ => HomeComponentValue::Scroller {
				entries: links(),
				listing,
			},
		},
	})
}

impl Home for RoyalRoad {
	fn get_home(&self) -> Result<HomeLayout> {
		let requests = ROWS
			.iter()
			.map(|(id, _)| Ok(Request::get(format!("{BASE_URL}/fictions/{id}"))?))
			.collect::<Result<Vec<_>>>()?;
		let mut error = None;
		let components: Vec<HomeComponent> = Request::send_all(requests)
			.into_iter()
			.zip(ROWS)
			.filter_map(|(response, (id, title))| {
				response
					.map_err(AidokuError::from)
					.and_then(|response| helpers::checked_html(&response))
					.map_err(|failure| error = Some(failure))
					.ok()
					.and_then(|html| row(id, title, &html))
			})
			.collect();
		match error {
			Some(error) if components.is_empty() => Err(error),
			_ => Ok(HomeLayout { components }),
		}
	}
}
