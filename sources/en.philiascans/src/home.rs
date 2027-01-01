use crate::{
	PhiliaScans,
	helpers::{api_request, cards, flight, page_request, parse},
	models::{Card, CardList},
};
use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, Link, Listing, Manga, MangaWithChapter,
	Result, alloc::Vec, imports::net::Request, prelude::*,
};

#[derive(Default)]
pub struct Feeds {
	pub hot: Vec<Card>,
	pub free: Vec<Card>,
	pub updated: Vec<Card>,
	pub opened: Vec<Card>,
	pub finished: Vec<Card>,
	pub near: Vec<Card>,
}

pub fn layout(feeds: Feeds) -> HomeLayout {
	let listing = |id: &str, name: &str| {
		Some(Listing {
			id: id.into(),
			name: name.into(),
			..Default::default()
		})
	};
	let links = |cards: Vec<Card>| -> Vec<Link> {
		cards
			.into_iter()
			.map(|card| Manga::from(card).into())
			.collect()
	};
	let updates = feeds
		.updated
		.into_iter()
		.filter_map(|mut card| {
			Some(MangaWithChapter {
				chapter: card.latest_chapter()?,
				manga: card.into(),
			})
		})
		.collect();
	let components = [
		(
			"Hot This Week",
			HomeComponentValue::Scroller {
				entries: links(feeds.hot),
				listing: listing("trending", "Hot This Week"),
			},
		),
		(
			"Most Free",
			HomeComponentValue::Scroller {
				entries: links(feeds.free),
				listing: listing("free", "Most Free"),
			},
		),
		(
			"Just Updated",
			HomeComponentValue::MangaChapterList {
				page_size: Some(4),
				entries: updates,
				listing: listing("recently-updated", "Just Updated"),
			},
		),
		(
			"Opened Today",
			HomeComponentValue::Scroller {
				entries: links(feeds.opened),
				listing: None,
			},
		),
		(
			"Finished and Loved",
			HomeComponentValue::Scroller {
				entries: links(feeds.finished),
				listing: None,
			},
		),
		(
			"Near You",
			HomeComponentValue::MangaList {
				ranking: true,
				page_size: Some(4),
				entries: links(feeds.near),
				listing: None,
			},
		),
	]
	.into_iter()
	.filter(|(_, value)| match value {
		HomeComponentValue::MangaChapterList { entries, .. } => !entries.is_empty(),
		HomeComponentValue::MangaList { entries, .. }
		| HomeComponentValue::Scroller { entries, .. } => !entries.is_empty(),
		_ => true,
	})
	.map(|(title, value)| HomeComponent {
		title: Some(title.into()),
		subtitle: None,
		value,
	})
	.collect();
	HomeLayout { components }
}

pub fn finished(home: &str) -> Result<Vec<Card>> {
	let (_, section) = home
		.split_once(r#""id":"completed_series""#)
		.ok_or_else(|| error!("Philia Scans sent no finished series"))?;
	cards(section, r#""items":"#)
}

impl Home for PhiliaScans {
	fn get_home(&self) -> Result<HomeLayout> {
		let mut responses = Request::send_all([
			page_request("/all-mangas?m_orderby=trending")?,
			page_request("/all-mangas?m_orderby=free")?,
			page_request("/all-mangas?m_orderby=recently-updated")?,
			page_request("/")?,
			api_request("home-feed/near-you")?,
		])
		.into_iter();
		let mut next = || {
			responses
				.next()
				.ok_or(error!("Philia Scans sent no home page"))
				.and_then(|response| Ok(response?))
		};
		let mut failure = None;
		let mut keep = |row: Result<Vec<Card>>| {
			row.unwrap_or_else(|error| {
				failure = Some(error);
				Vec::new()
			})
		};
		let list = |response: Result<_>| cards(&flight(response?)?, r#""items":"#);
		let hot = keep(list(next()));
		let free = keep(list(next()));
		let updated = keep(list(next()));
		let (opened, finished) = match next().and_then(flight) {
			Ok(home) => (cards(&home, r#""freeToday":"#), finished(&home)),
			Err(error) => (Err(error), Ok(Vec::new())),
		};
		let layout = layout(Feeds {
			hot,
			free,
			updated,
			opened: keep(opened),
			finished: keep(finished),
			near: keep(next().and_then(parse::<CardList>).map(|list| list.items)),
		});
		match failure {
			Some(error) if layout.components.is_empty() => Err(error),
			_ => Ok(layout),
		}
	}
}
