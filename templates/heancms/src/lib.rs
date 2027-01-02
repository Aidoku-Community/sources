#![no_std]
use aidoku::{
	Chapter, ContentRating, DeepLinkHandler, DeepLinkResult, FilterValue, Home, HomeLayout,
	ImageResponse, Listing, ListingProvider, Manga, MangaPageResult, Page, PageContext,
	PageImageProcessor, Result, Source,
	alloc::{String, Vec},
	imports::canvas::ImageRef,
};

mod helpers;
mod home;
mod imp;
mod markdown;
mod models;
mod rsc;
mod settings;

pub use helpers::{fetch, text_page};
pub use imp::Impl;
pub use models::{Paginated, SeriesChapter};
pub use settings::show_locked;

#[derive(Clone, Copy)]
pub enum Layout {
	Banners,
	BigScroller,
	Scroller,
	Ranking,
	Updates,
}

#[derive(Clone, Copy)]
pub enum Feed {
	// A path of the API, with a JSON pointer after "#" when the series aren't at the top
	Api(&'static str),
	// The lists of the home page section with the row's title
	Page(&'static [&'static str]),
	// The lists of a home page section without a title
	Untitled(&'static [&'static str]),
}

pub struct Row {
	pub title: Option<&'static str>,
	pub layout: Layout,
	pub feed: Feed,
	pub listing: Option<&'static str>,
}

impl Row {
	fn new(title: Option<&'static str>, layout: Layout, feed: Feed) -> Self {
		Self {
			title,
			layout,
			feed,
			listing: None,
		}
	}

	pub fn banners(feed: Feed) -> Self {
		Self::new(None, Layout::Banners, feed)
	}

	pub fn big_scroller(title: &'static str, feed: Feed) -> Self {
		Self::new(Some(title), Layout::BigScroller, feed)
	}

	pub fn scroller(title: &'static str, feed: Feed) -> Self {
		Self::new(Some(title), Layout::Scroller, feed)
	}

	pub fn ranking(title: &'static str, feed: Feed) -> Self {
		Self::new(Some(title), Layout::Ranking, feed)
	}

	pub fn updates(title: &'static str, feed: Feed) -> Self {
		Self::new(Some(title), Layout::Updates, feed)
	}

	pub fn opens(self, listing: &'static str) -> Self {
		Self {
			listing: Some(listing),
			..self
		}
	}
}

#[derive(Default)]
pub struct Params {
	pub base_url: &'static str,
	pub api_url: &'static str,
	// `orderBy` and `order` of each option of the sort filter
	pub sorts: &'static [(&'static str, &'static str)],
	pub home_rows: Vec<Row>,
	// Loads covers through the site's image resizer
	pub resize_covers: bool,
	// For a site that has only one
	pub content_rating: Option<ContentRating>,
	// Ids of the tags the adult content setting hides, comma-separated
	pub adult_tags: Option<&'static str>,
}

pub struct HeanCms<T: Impl> {
	inner: T,
	params: Params,
}

impl<T: Impl> Source for HeanCms<T> {
	fn new() -> Self {
		let inner = T::new();
		let params = inner.params();
		Self { inner, params }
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

impl<T: Impl> ListingProvider for HeanCms<T> {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		self.inner.get_manga_list(&self.params, listing, page)
	}
}

impl<T: Impl> Home for HeanCms<T> {
	fn get_home(&self) -> Result<HomeLayout> {
		self.inner.get_home(&self.params)
	}
}

impl<T: Impl> PageImageProcessor for HeanCms<T> {
	fn process_page_image(
		&self,
		response: ImageResponse,
		context: Option<PageContext>,
	) -> Result<ImageRef> {
		self.inner
			.process_page_image(&self.params, response, context)
	}
}

impl<T: Impl> DeepLinkHandler for HeanCms<T> {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		self.inner.handle_deep_link(&self.params, url)
	}
}
