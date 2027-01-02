#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Home, HomeLayout, Listing,
	ListingProvider, Manga, MangaPageResult, Page, Result, Source,
	alloc::{String, Vec, borrow::Cow},
};

mod helpers;
mod home;
mod imp;

pub use imp::Impl;

/// How a home row shows its series.
#[derive(Clone, Copy)]
pub enum RowStyle {
	Scroller,
	/// Each series with its newest chapter.
	Chapters,
}

/// A row of the site's home page.
#[derive(Clone, Copy)]
pub struct Row {
	/// The heading the site prints above it.
	pub heading: &'static str,
	pub title: &'static str,
	/// The path of the list its "see all" opens.
	pub listing: &'static str,
	pub style: RowStyle,
}

/// Where the big row that opens the home gets its series.
#[derive(Clone, Copy)]
pub enum Featured {
	/// The slides at the top of the site's home page.
	Slides { title: &'static str },
	/// One of the site's lists, which takes a second request.
	List {
		title: &'static str,
		path: &'static str,
	},
}

pub struct Params {
	pub base_url: Cow<'static, str>,
	pub home_path: &'static str,
	pub featured: Option<Featured>,
	pub rows: &'static [Row],
	/// Reader links are `read/{series}/{chapter}` rather than `read/{chapter}`.
	pub series_in_reader: bool,
}

pub struct MangaFruit<T: Impl> {
	inner: T,
	params: Params,
}

impl<T: Impl> Source for MangaFruit<T> {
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

impl<T: Impl> ListingProvider for MangaFruit<T> {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		self.inner.get_manga_list(&self.params, listing, page)
	}
}

impl<T: Impl> Home for MangaFruit<T> {
	fn get_home(&self) -> Result<HomeLayout> {
		self.inner.get_home(&self.params)
	}
}

impl<T: Impl> DeepLinkHandler for MangaFruit<T> {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		self.inner.handle_deep_link(&self.params, url)
	}
}
