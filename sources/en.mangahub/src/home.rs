use crate::{
	MangaHub,
	api::{SearchParams, fetch, hide_arguments},
	helpers::has_genre,
	models::{HomeData, MangaItem},
	settings,
};
use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, Listing, ListingKind, Manga,
	MangaWithChapter, Result,
	alloc::{Vec, vec},
	prelude::*,
};

fn listing(id: &str, name: &str) -> Listing {
	Listing {
		id: id.into(),
		name: name.into(),
		kind: ListingKind::Default,
	}
}

fn scroller(items: Vec<MangaItem>, listing: Listing) -> HomeComponentValue {
	HomeComponentValue::Scroller {
		entries: items
			.into_iter()
			.filter_map(|item| Manga::try_from(item).ok())
			.map(Into::into)
			.collect(),
		listing: Some(listing),
	}
}

pub fn layout(data: HomeData) -> HomeLayout {
	let latest = data
		.latest
		.into_iter()
		.filter_map(|mut item| {
			let chapter = item.chapters.take()?.into_iter().next()?.into();
			Some(MangaWithChapter {
				manga: item.try_into().ok()?,
				chapter,
			})
		})
		.collect();

	HomeLayout {
		components: vec![
			HomeComponent {
				title: Some("Popular Manga Updates".into()),
				subtitle: None,
				value: scroller(data.latest_popular, listing("POPULAR", "Popular Manga")),
			},
			HomeComponent {
				title: Some("New Manga".into()),
				subtitle: None,
				value: scroller(data.new.rows, listing("NEW", "New Manga")),
			},
			HomeComponent {
				title: Some("Latest Manga".into()),
				subtitle: None,
				value: HomeComponentValue::MangaChapterList {
					page_size: Some(5),
					entries: latest,
					listing: Some(listing("LATEST", "Latest Updates")),
				},
			},
			HomeComponent {
				title: Some("Popular Manga".into()),
				subtitle: None,
				value: scroller(data.popular.rows, listing("POPULAR", "Popular Manga")),
			},
		],
	}
}

impl Home for MangaHub {
	fn get_home(&self) -> Result<HomeLayout> {
		let search = |sort| {
			SearchParams {
				sort,
				..Default::default()
			}
			.field(1, false)
		};
		// The two update feeds take no excluded genres, so theirs are dropped here
		let excluded = settings::excluded_genres();
		let genres = if excluded.is_empty() { "" } else { ",genres" };
		let hide = hide_arguments(&[]);
		let mut data: HomeData = fetch(
			&format!(
				"{{latestPopular(x:m01,{hide}){{slug,title,image{genres}}},new:{},latest(x:m01,{hide},limit:50,offset:0){{slug,title,image{genres},chapters{{number,title,date}}}},popular:{}}}",
				search("NEW"),
				search("POPULAR"),
			),
			None,
		)?;
		for feed in [&mut data.latest_popular, &mut data.latest] {
			feed.retain(|item| !has_genre(item.genres.as_deref(), &excluded));
		}

		Ok(layout(data))
	}
}
