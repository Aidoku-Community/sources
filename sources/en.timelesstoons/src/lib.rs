#![no_std]
use aidoku::{Source, prelude::*};
use keyoapp::{Feed, ImplV2, KeyoappV2, Layout, Params};

const BASE_URL: &str = "https://timelesstoons.net";

struct TimelessToons;

impl ImplV2 for TimelessToons {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			home_rows: &[
				("Featured Series", Feed::Heading, Layout::Big),
				("Trending Now", Feed::Heading, Layout::Row),
				("Recently Updated", Feed::Heading, Layout::Chapters),
				("Editor's Choice", Feed::Heading, Layout::Row),
				("Newly Added Series", Feed::Heading, Layout::Big),
			],
			..Default::default()
		}
	}
}

register_source!(KeyoappV2<TimelessToons>, Home, DeepLinkHandler);
