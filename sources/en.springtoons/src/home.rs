use crate::{
	SpringToons,
	helpers::{BASE_URL, comics_url, listing_params, page_field, parse},
	models::{Comic, ComicList, PageData},
	settings,
};
use aidoku::{
	Chapter, Home, HomeComponent, HomeComponentValue, HomeLayout, Listing, Manga, MangaWithChapter,
	Result,
	alloc::Vec,
	imports::net::{Request, RequestError, Response},
	prelude::*,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

pub fn layout(page: &[Value], trending: Vec<Comic>, hide_locked: bool) -> HomeLayout {
	let listing = |id: &str, name: &str| {
		Some(Listing {
			id: id.into(),
			name: name.into(),
			..Default::default()
		})
	};
	let scroller = |comics: Vec<Comic>, id, name| {
		(
			name,
			HomeComponentValue::Scroller {
				entries: comics
					.into_iter()
					.map(|comic| Manga::from(comic).into())
					.collect(),
				listing: listing(id, name),
			},
		)
	};
	let updates = page_field::<Comic>(page, "recentlyUpdated")
		.into_iter()
		.filter_map(|mut comic| {
			let chapter = core::mem::take(&mut comic.chapters)
				.into_iter()
				.find(|chapter| !hide_locked || !chapter.is_premium)?;
			Some(MangaWithChapter {
				manga: comic.into(),
				chapter: Chapter {
					url: None,
					..chapter.into()
				},
			})
		})
		.collect();
	let components = [
		(
			"Featured",
			HomeComponentValue::BigScroller {
				entries: page_field(page, "featured")
					.into_iter()
					.map(Comic::into_featured)
					.collect(),
				auto_scroll_interval: Some(8.0),
			},
		),
		scroller(page_field(page, "projectPopular"), "popular", "Popular"),
		scroller(trending, "trending", "Trending Weekly"),
		(
			"Recently Updated",
			HomeComponentValue::MangaChapterList {
				page_size: Some(4),
				entries: updates,
				listing: listing("updated", "Recently Updated"),
			},
		),
		scroller(
			page_field(page, "projectCompleted"),
			"completed",
			"Completed",
		),
		scroller(page_field(page, "recentlyAdded"), "added", "Recently Added"),
	]
	.into_iter()
	.filter(|(_, value)| match value {
		HomeComponentValue::BigScroller { entries, .. } => !entries.is_empty(),
		HomeComponentValue::MangaChapterList { entries, .. } => !entries.is_empty(),
		HomeComponentValue::Scroller { entries, .. } => !entries.is_empty(),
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

fn feed<T: DeserializeOwned>(
	response: Option<core::result::Result<Response, RequestError>>,
) -> Result<T> {
	parse(response.ok_or(error!("Spring Toons sent no home page"))??)
}

impl Home for SpringToons {
	fn get_home(&self) -> Result<HomeLayout> {
		// The page's own data has every row but the weekly trending one. The featured series are
		// chosen by hand and the API doesn't list them.
		let trending = listing_params("trending").unwrap_or_default();
		let mut responses = Request::send_all([
			Request::get(format!("{BASE_URL}/__data.json"))?,
			Request::get(comics_url(trending, 1))?,
		])
		.into_iter();
		let page = feed(responses.next()).and_then(|page: PageData| {
			page.nodes
				.into_iter()
				.map(|node| node.data)
				.find(|data| {
					data.first()
						.is_some_and(|page| page.get("featured").is_some())
				})
				.ok_or_else(|| error!("Spring Toons sent no home rows"))
		});
		let trending = feed(responses.next()).map(|results: ComicList| results.items);
		let (page, trending) = match (page, trending) {
			(Err(error), Err(_)) => return Err(error),
			(page, trending) => (page.unwrap_or_default(), trending.unwrap_or_default()),
		};
		Ok(layout(&page, trending, settings::hide_locked()))
	}
}
