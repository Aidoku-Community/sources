#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, DynamicFilters, Filter, FilterValue, Home,
	HomeLayout, ImageRequestProvider, Listing, ListingProvider, Manga, MangaPageResult, Page,
	PageContext, Result, Source,
	alloc::{String, Vec},
	imports::net::Request,
};
use core::cell::RefCell;

mod helpers;
mod home;
mod imp;
mod models;
mod rsc;
mod settings;

pub use imp::Impl;

const PAGE_SIZE: usize = 24;
const SORTS: [&str; 4] = ["newest", "rating", "title", "chapters"];

#[derive(Clone, Copy)]
pub enum Row {
	Carousel,
	HeroSlides,
	Trending(&'static str),
	MostPopular(&'static str),
	// A section of tiles, by its heading and element id.
	Tiles(&'static str, &'static str),
	Picks(&'static str),
	Latest(&'static str),
}

pub struct Params {
	pub base_url: &'static str,
	pub home_rows: &'static [Row],
}

pub struct Obsidian<T: Impl> {
	inner: T,
	params: Params,
	renewed: RefCell<Option<(String, Vec<String>)>>,
}

impl<T: Impl> Source for Obsidian<T> {
	fn new() -> Self {
		let inner = T::new();
		let params = inner.params();
		Self {
			inner,
			params,
			renewed: RefCell::new(None),
		}
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		self.inner
			.get_search_manga_list(&self.params, query, page, filters)
	}

	fn get_manga_update(
		&self,
		manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		self.inner
			.get_manga_update(&self.params, manga, needs_details, needs_chapters)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		self.inner.get_page_list(&self.params, manga, chapter)
	}
}

impl<T: Impl> Home for Obsidian<T> {
	fn get_home(&self) -> Result<HomeLayout> {
		self.inner.get_home(&self.params)
	}
}

impl<T: Impl> ListingProvider for Obsidian<T> {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		self.inner.get_manga_list(&self.params, listing, page)
	}
}

impl<T: Impl> DynamicFilters for Obsidian<T> {
	fn get_dynamic_filters(&self) -> Result<Vec<Filter>> {
		self.inner.get_dynamic_filters(&self.params)
	}
}

impl<T: Impl> ImageRequestProvider for Obsidian<T> {
	fn get_image_request(&self, url: String, context: Option<PageContext>) -> Result<Request> {
		self.inner
			.get_image_request(&self.params, &self.renewed, url, context)
	}
}

impl<T: Impl> DeepLinkHandler for Obsidian<T> {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		self.inner.handle_deep_link(&self.params, url)
	}
}
