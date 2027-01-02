#![no_std]
use aidoku::{Source, prelude::*};
use dante::{Dante, Impl, Params, Row};

struct OpheliaScans;

impl Impl for OpheliaScans {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: "https://opheliascans.com",
			home_rows: &[
				("Pinned Collection", Row::Pinned),
				("Top Rated", Row::TopRated),
				("Most Popular", Row::Popular),
				("Latest Updates", Row::Updates),
				("Complete Collection", Row::Completed),
				("Newest", Row::Newest),
				("On Sale Now", Row::OnSale),
				("Latest Novels", Row::NovelUpdates),
			],
		}
	}
}

register_source!(Dante<OpheliaScans>, Home, ListingProvider, DeepLinkHandler);
