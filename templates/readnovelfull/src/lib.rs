#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Home, HomeLayout, Listing,
	ListingProvider, Manga, MangaPageResult, Page, Result, Source,
	alloc::{String, Vec, borrow::Cow},
};

mod helpers;
mod home;
mod imp;
mod markdown;

pub use imp::Impl;

/// The markup a site serves.
#[derive(Clone, Copy, PartialEq)]
pub enum Theme {
	/// FreeWebNovel's restyle, also served by NovelFull.net.
	FreeWebNovel,
	/// The engine's original markup.
	ReadNovelFull,
}

/// Where a novel's whole chapter list comes from.
#[derive(Clone, Copy)]
pub enum Chapters {
	/// The novel page itself, a page of chapters at a time.
	Paged,
	/// `ajax-chapter-option`, every chapter in one select, by the novel page's id.
	Options,
	/// `ajax/chapter-archive`, every chapter in one list, by slug.
	Archive,
}

/// How a search reaches the site.
#[derive(Clone, Copy)]
pub enum Search {
	/// Keywords use `search`; filters browse this path, which ignores keywords.
	Separate(&'static str),
	/// Keywords and filters share this path. Each default goes out unless a filter sets its id.
	Combined(&'static str, &'static [(&'static str, &'static str)]),
	/// Keywords use `search`; a genre opens `genre/{genre}`, and no genre this list.
	Genres(&'static str),
}

pub struct Params {
	pub base_url: Cow<'static, str>,
	/// The path between the site and a novel's slug.
	pub novel_path: &'static str,
	/// Novel and chapter pages end in `.html`.
	pub html_pages: bool,
	/// Lists page as `list/2` rather than `list?page=2`.
	pub page_paths: bool,
	pub theme: Theme,
	pub chapters: Chapters,
	pub search: Search,
	/// Covers live at `{covers}{slug}.jpg`, for rows that show none.
	pub covers: Option<&'static str>,
}

pub struct ReadNovelFull<T: Impl> {
	inner: T,
	params: Params,
}

impl<T: Impl> Source for ReadNovelFull<T> {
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

impl<T: Impl> ListingProvider for ReadNovelFull<T> {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		self.inner.get_manga_list(&self.params, listing, page)
	}
}

impl<T: Impl> Home for ReadNovelFull<T> {
	fn get_home(&self) -> Result<HomeLayout> {
		self.inner.get_home(&self.params)
	}
}

impl<T: Impl> DeepLinkHandler for ReadNovelFull<T> {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		self.inner.handle_deep_link(&self.params, url)
	}
}
