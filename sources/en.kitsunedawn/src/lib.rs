#![no_std]
use aidoku::{Source, prelude::*};
use keyoapp::{Feed, ImplLivewire, KeyoappLivewire, Layout, Params};

const BASE_URL: &str = "https://kitsunedawn.com";

struct KitsuneDawn;

impl ImplLivewire for KitsuneDawn {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			home_rows: &[
				("Featured", Feed::Featured, Layout::Row),
				("Popular", Feed::Heading, Layout::Ranked(3)),
				("New", Feed::Tab("new"), Layout::Row),
				("Latest Chapters", Feed::Heading, Layout::Chapters),
				("One-Shot", Feed::Tab("one_shot"), Layout::Row),
				("Complete", Feed::Tab("complete"), Layout::Row),
				("The Best", Feed::Heading, Layout::Ranked(5)),
			],
			mark_all_nsfw: true,
			..Default::default()
		}
	}
}

register_source!(KeyoappLivewire<KitsuneDawn>, Home, DeepLinkHandler);
