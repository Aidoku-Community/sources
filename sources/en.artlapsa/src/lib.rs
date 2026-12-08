#![no_std]
use aidoku::{Source, prelude::*};
use keyoapp::{Feed, ImplLivewire, KeyoappLivewire, Layout, Params};

const BASE_URL: &str = "https://artlapsa.com";

struct ArtLapsa;

impl ImplLivewire for ArtLapsa {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			home_rows: &[
				("Featured", Feed::Featured, Layout::Row),
				("Popular", Feed::Heading, Layout::Ranked(3)),
				("Trending Free", Feed::Heading, Layout::Row),
				("New", Feed::Tab("new"), Layout::Row),
				("Latest Chapters", Feed::Heading, Layout::Chapters),
				("One-Shot", Feed::Tab("one_shot"), Layout::Row),
				("Complete", Feed::Tab("complete"), Layout::Row),
				("Adult", Feed::Tab("adult"), Layout::Row),
				("The Best", Feed::Heading, Layout::Ranked(5)),
			],
			..Default::default()
		}
	}
}

register_source!(KeyoappLivewire<ArtLapsa>, Home, DeepLinkHandler);
