use crate::{
	BASE_URL, TempleScan,
	helpers::fetch,
	models::Comic,
	rsc::{decode, extract},
	settings,
};
use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, Link, Listing, Manga, MangaWithChapter,
	Result,
	alloc::{String, Vec},
	imports::html::Document,
	prelude::*,
};

fn listing(id: &str, name: &str) -> Listing {
	Listing {
		id: id.into(),
		name: name.into(),
		..Default::default()
	}
}

pub fn layout(page: &Document, show_locked: bool) -> HomeLayout {
	let flight = decode(page);
	let links = |property| -> Vec<Link> {
		extract::<Vec<Comic>>(&flight, property)
			.into_iter()
			.flatten()
			.map(|comic| Manga::from(comic).into())
			.collect()
	};
	let latest = extract::<Vec<Comic>>(&flight, r#""series":"#)
		.into_iter()
		.flatten()
		.filter_map(|mut comic| {
			let chapter = core::mem::take(&mut comic.chapters)
				.into_iter()
				.find(|chapter| show_locked || chapter.price == 0)?;
			Some(MangaWithChapter {
				manga: comic.into(),
				chapter: chapter.into(),
			})
		})
		.collect();
	let components = [
		(
			"Featured",
			HomeComponentValue::Scroller {
				entries: links(r#""banners":"#),
				listing: None,
			},
		),
		(
			"Trending Series",
			HomeComponentValue::MangaList {
				ranking: true,
				page_size: Some(3),
				entries: links(r#""weekRes":"#),
				listing: None,
			},
		),
		(
			"One Shot",
			HomeComponentValue::Scroller {
				entries: links(r#""headingId":"one-shots-heading","items":"#),
				listing: None,
			},
		),
		(
			"Latest Updates",
			HomeComponentValue::MangaChapterList {
				page_size: Some(5),
				entries: latest,
				listing: Some(listing("updated", "Latest Updates")),
			},
		),
		(
			"New Series",
			HomeComponentValue::Scroller {
				entries: links(r#"{"data":"#),
				listing: Some(listing("created", "New Series")),
			},
		),
		(
			"Staff Picks",
			HomeComponentValue::Scroller {
				entries: links(r#""headingId":"staff-picks-heading","items":"#),
				listing: None,
			},
		),
	]
	.into_iter()
	.filter(|(_, value)| match value {
		HomeComponentValue::Scroller { entries, .. }
		| HomeComponentValue::MangaList { entries, .. } => !entries.is_empty(),
		HomeComponentValue::MangaChapterList { entries, .. } => !entries.is_empty(),
		_ => true,
	})
	.map(|(title, value)| HomeComponent {
		title: Some(String::from(title)),
		subtitle: None,
		value,
	})
	.collect();
	HomeLayout { components }
}

impl Home for TempleScan {
	fn get_home(&self) -> Result<HomeLayout> {
		let layout = layout(&fetch(BASE_URL)?, settings::show_locked_chapters());
		if layout.components.is_empty() {
			bail!("Temple Scan's home page had no sections");
		}
		Ok(layout)
	}
}
