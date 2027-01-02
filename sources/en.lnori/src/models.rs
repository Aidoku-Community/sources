use crate::helpers::{card, content_rating};
use aidoku::{
	Manga,
	alloc::{String, Vec},
	imports::html::Element,
};

pub struct Series {
	pub manga: Manga,
	pub author: String,
	pub genres: Vec<String>,
	pub year: String,
	pub volumes: u32,
}

impl Series {
	pub fn new(element: &Element) -> Option<Self> {
		let data = |name: &str| element.attr(name).unwrap_or_default();
		let genres: Vec<String> = data("data-tags").split(',').map(Into::into).collect();
		Some(Self {
			manga: Manga {
				content_rating: content_rating(&genres),
				..card(element)?
			},
			author: data("data-a"),
			genres,
			year: data("data-d"),
			volumes: data("data-v").parse().unwrap_or_default(),
		})
	}
}
