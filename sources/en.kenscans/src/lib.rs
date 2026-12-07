#![no_std]
use aidoku::{Source, prelude::*};
use obsidian::{Impl, Obsidian, Params, Row};

const BASE_URL: &str = "https://kencomics.com";

struct KenScans;

impl Impl for KenScans {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL,
			home_rows: &[
				Row::HeroSlides,
				Row::Tiles("Popular Today", "s-trend"),
				Row::Latest("Latest Releases"),
				Row::Tiles("Top Rated", "s-top"),
				Row::Tiles("Recently Added", "s-new"),
				Row::Picks("Editor's Choice"),
				Row::Tiles("Completed Series", "s-done"),
			],
		}
	}
}

register_source!(
	Obsidian<KenScans>,
	Home,
	ListingProvider,
	DynamicFilters,
	DeepLinkHandler,
	ImageRequestProvider
);
