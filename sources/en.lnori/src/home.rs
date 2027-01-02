use crate::{
	BASE_URL, LNori,
	helpers::{card, title_case},
};
use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, Link, Listing, Manga, Result,
	alloc::{Vec, vec},
	imports::{
		html::{Document, Element},
		net::Request,
	},
	prelude::*,
};

fn slide(element: &Element) -> Option<Manga> {
	Some(Manga {
		key: element.attr("data-link")?.strip_prefix("/series/")?.into(),
		title: element.attr("data-title")?,
		cover: element.attr("data-image"),
		authors: element.attr("data-author").map(|author| vec![author]),
		description: element.attr("data-desc"),
		..Default::default()
	})
}

// Rows keep the site's headings, since one is renamed every season
fn row(section: &Element) -> Option<HomeComponent> {
	let title = title_case(&section.select_first("h2")?.text()?);
	let entries: Vec<Link> = section
		.select(".catalog-grid > div")?
		.filter_map(|item| Some(card(&item)?.into()))
		.collect();
	if entries.is_empty() {
		return None;
	}
	let value = if section.attr("id").as_deref() == Some("library") {
		HomeComponentValue::MangaList {
			ranking: true,
			page_size: Some(5),
			entries,
			listing: Some(Listing {
				id: "popular".into(),
				name: title.clone(),
				..Default::default()
			}),
		}
	} else {
		HomeComponentValue::Scroller {
			entries,
			listing: None,
		}
	};
	Some(HomeComponent {
		title: Some(title),
		subtitle: None,
		value,
	})
}

pub fn layout(html: &Document) -> HomeLayout {
	let entries: Vec<Manga> = html
		.select("#hero-stack [data-link]")
		.into_iter()
		.flatten()
		.filter_map(|item| slide(&item))
		.collect();
	let featured = (!entries.is_empty()).then(|| HomeComponent {
		title: Some("Featured".into()),
		subtitle: None,
		value: HomeComponentValue::BigScroller {
			entries,
			auto_scroll_interval: Some(6.0),
		},
	});
	HomeLayout {
		components: featured
			.into_iter()
			.chain(
				html.select("section:has(.catalog-grid)")
					.into_iter()
					.flatten()
					.filter_map(|section| row(&section)),
			)
			.collect(),
	}
}

impl Home for LNori {
	fn get_home(&self) -> Result<HomeLayout> {
		let layout = layout(&Request::get(BASE_URL)?.html()?);
		if layout.components.is_empty() {
			bail!("LNori's home page has no series");
		}
		Ok(layout)
	}
}
