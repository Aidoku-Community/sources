#![no_std]
use aidoku::{
	HomeComponent, HomeComponentValue, HomeLayout, Link, Listing, MangaWithChapter, Result, Source,
	alloc::Vec, imports::net::Request, prelude::*,
};
use madara::{Impl, Madara, Params, child_theme, helpers, home};

const BASE_URL: &str = "https://www.zazamanga.com";

struct ZazaManga;

impl Impl for ZazaManga {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			search_manga_selector: ".page-item-detail".into(),
			search_manga_url_selector: ".widget-title a".into(),
			search_manga_title_selector: ".widget-title a".into(),
			search_manga_cover_selector: ".comic-thumbnail img".into(),
			details_description_selector: "div.summary__content h2:contains(Highlights) ~ p".into(),
			details_tag_selector: "div.post-content div.tags a".into(),
			chapter_selector: "div.wp-manga-chapter".into(),
			..child_theme::params(BASE_URL)
		}
	}

	// A restyled home: the slider, chart and latest cards keep their titles in `p.widget-title`.
	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		let html = helpers::get_html(Request::get(BASE_URL)?)?;
		let cards = |items: &str, cover: &str| -> Vec<Link> {
			html.select(items)
				.into_iter()
				.flatten()
				.filter_map(|item| home::card(params, &item, ".widget-title a", cover))
				.map(Into::into)
				.collect()
		};
		let new_volumes = cards("#popular-carousel .slider-item", "img.img-slider");
		let top_day = cards(".widget-manga-recent .comic-item", ".popular-img img");
		let latest: Vec<MangaWithChapter> = html
			.select(".page-listing-item .page-item-detail")
			.into_iter()
			.flatten()
			.filter_map(|item| {
				home::chapter_entry(
					params,
					&item,
					".widget-title a",
					".comic-thumbnail img",
					"i",
				)
			})
			.collect();
		let mut components = Vec::new();
		if !new_volumes.is_empty() {
			components.push(HomeComponent {
				title: Some("New Volumes".into()),
				subtitle: Some("Popular Manga Update".into()),
				value: HomeComponentValue::Scroller {
					entries: new_volumes,
					listing: None,
				},
			});
		}
		if !top_day.is_empty() {
			components.push(HomeComponent {
				title: Some("TOP DAY".into()),
				subtitle: None,
				value: home::ranked(top_day),
			});
		}
		if !latest.is_empty() {
			let title = html
				.select_first(".entry-title h2")
				.and_then(|el| el.text())
				.unwrap_or_else(|| "Latest Updates".into());
			components.push(HomeComponent {
				title: Some(title.clone()),
				subtitle: None,
				value: HomeComponentValue::MangaChapterList {
					page_size: Some(5),
					entries: latest,
					listing: Some(Listing {
						id: "latest".into(),
						name: title,
						..Default::default()
					}),
				},
			});
		}
		if components.is_empty() {
			bail!("The home page had no sections");
		}
		Ok(HomeLayout { components })
	}
}

register_source!(
	Madara<ZazaManga>,
	ListingProvider,
	Home,
	DynamicFilters,
	DeepLinkHandler,
	ImageRequestProvider
);
