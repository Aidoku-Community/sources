#![no_std]
use aidoku::{Source, prelude::*};
use obsidian::{Impl, Obsidian, Params, Row};

const BASE_URL: &str = "https://renascans.net";

struct Renascans;

impl Impl for Renascans {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL,
			home_rows: &[
				Row::Carousel,
				Row::Trending("Trending"),
				Row::Latest("Latest Releases"),
				Row::MostPopular("Most Popular"),
			],
		}
	}
}

register_source!(
	Obsidian<Renascans>,
	Home,
	ListingProvider,
	DynamicFilters,
	DeepLinkHandler,
	ImageRequestProvider
);
