#![no_std]
use aidoku::{HomeLayout, Result, Source, prelude::*};
use vinetheme::{Impl, Params, VineTheme};

const BASE_URL: &str = "https://desirescans.com";

struct DesireScans;

impl Impl for DesireScans {
	const SORTS: &[&str] = &[
		"updated", "popular", "views", "longest", "trending", "rating", "newest",
	];

	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
		}
	}

	fn parse_home(&self, params: &Params, body: &str) -> Result<HomeLayout> {
		let mut home = vinetheme::home::parse(body, params)?;
		if let Some(hero) = home.components.first_mut()
			&& hero.title.is_none()
		{
			hero.title = Some("Featured".into());
		}
		Ok(vinetheme::home::reorder(
			home,
			&[
				("Featured", None),
				("Popular Today", None),
				("Latest Comic Updates", None),
				("New Comics", None),
				("Editor's Pick", None),
				("Top 10 Comics", Some(4)),
			],
		))
	}
}

register_source!(
	VineTheme<DesireScans>,
	Home,
	ListingProvider,
	DynamicFilters,
	ImageRequestProvider,
	DeepLinkHandler
);
