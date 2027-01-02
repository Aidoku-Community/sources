#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, ImageResponse, Listing, ListingProvider,
	Manga, MangaPageResult, Page, PageContext, PageImageProcessor, Result, Source,
	alloc::{String, Vec, vec},
	helpers::uri::QueryParameters,
	imports::{canvas::ImageRef, net::Request},
	prelude::*,
};
use core::cell::RefCell;

mod epub;
mod helpers;
mod home;
mod markdown;
mod models;
mod settings;

use epub::Book;
use helpers::{Section, catalog_query};
use models::{BookDetails, CatalogResponse, Series};

const BASE_URL: &str = "https://bunkobon.moe";
const PAGE_SIZE: i32 = 40;

struct Bunkobon {
	// Two volumes, since the app opens the next while the last one's pictures still load
	books: RefCell<Vec<(String, Vec<u8>)>>,
}

impl Bunkobon {
	fn read_book<T>(&self, url: &str, read: impl FnOnce(Book) -> Result<T>) -> Result<T> {
		let is_open = self.books.borrow().iter().any(|(open, _)| open == url);
		if !is_open {
			// Three volumes are never in memory together
			self.books.borrow_mut().truncate(1);
			let data = helpers::download(url)?;
			self.books.borrow_mut().insert(0, (url.into(), data));
		}
		let books = self.books.borrow();
		let Some(book) = books
			.iter()
			.find(|(open, _)| open == url)
			.and_then(|(_, data)| Book::new(data))
		else {
			bail!("This volume isn't a readable EPUB");
		};
		read(book)
	}
}

impl Source for Bunkobon {
	fn new() -> Self {
		Self {
			books: RefCell::default(),
		}
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut qs = QueryParameters::new();
		let mut sort = "popular";
		let mut categories = settings::categories();
		let mut show_mature = settings::show_mature();
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => {
					sort = match index {
						1 => "trending",
						2 => "newest",
						3 => "oldest",
						4 => "az",
						_ => "popular",
					};
				}
				FilterValue::MultiSelect {
					id,
					included,
					excluded,
				} => {
					if id == "category" {
						// Excluding alone narrows the categories from the settings
						if !included.is_empty() {
							categories = included;
						}
						categories.retain(|category| !excluded.contains(category));
						continue;
					}
					show_mature |= included.iter().any(|genre| genre == "hentai");
					for value in included {
						qs.push(&id, Some(&value));
					}
					for value in excluded {
						qs.push(&format!("exclude_{id}"), Some(&value));
					}
				}
				_ => {}
			}
		}
		if categories.is_empty() {
			return Ok(MangaPageResult::default());
		}
		if query.is_some() {
			qs.push("q", query.as_deref());
		}
		let offset = (page - 1) * PAGE_SIZE;
		qs.push("offset", Some(&format!("{offset}")));
		catalog_query(&mut qs, sort, &categories, show_mature);

		let response: CatalogResponse =
			Request::get(format!("{BASE_URL}/api/catalog?{qs}"))?.json_owned()?;
		let label_editions = settings::label_editions();
		Ok(MangaPageResult {
			has_next_page: offset + PAGE_SIZE < response.total,
			entries: response
				.items
				.into_iter()
				.map(|item| item.into_manga(label_editions))
				.collect(),
		})
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let Some((id, category)) = manga.key.split_once('/') else {
			bail!("This isn't a Bunkobon series");
		};
		let mut series: Series =
			Request::get(format!("{BASE_URL}/api/series?id={id}&lang={category}"))?.json_owned()?;
		let chapters = needs_chapters.then(|| series.take_chapters(category));
		if needs_details {
			manga = series.into_manga(category, settings::label_editions());
		}
		manga.chapters = chapters;
		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let Some((_, category)) = manga.key.split_once('/') else {
			bail!("This isn't a Bunkobon series");
		};
		let (id, section) = Section::from_key(&chapter.key);
		let url = format!("{BASE_URL}/api/reader-epub?id={id}&lang={category}");
		self.read_book(&url, |book| match section {
			Section::Illustrations => book.illustrations(&url),
			Section::Part(part, count) => book.pages(&url, part, count),
		})
	}
}

impl PageImageProcessor for Bunkobon {
	fn process_page_image(
		&self,
		response: ImageResponse,
		context: Option<PageContext>,
	) -> Result<ImageRef> {
		let Some((url, start)) = context.as_ref().and_then(|context| {
			Some((context.get("book")?, context.get("picture")?.parse().ok()?))
		}) else {
			return Ok(response.image);
		};
		self.read_book(url, |book| book.picture(start))
	}
}

impl ListingProvider for Bunkobon {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let filter = if listing.id == "trending" {
			FilterValue::Sort {
				id: "sort".into(),
				index: 1,
				ascending: false,
			}
		} else {
			FilterValue::MultiSelect {
				id: "category".into(),
				included: vec![listing.id],
				excluded: Vec::new(),
			}
		};
		self.get_search_manga_list(None, page, vec![filter])
	}
}

impl DeepLinkHandler for Bunkobon {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url.strip_prefix(BASE_URL) else {
			return Ok(None);
		};
		let mut segments = path
			.split(['?', '#'])
			.next()
			.unwrap_or_default()
			.split('/')
			.filter(|segment| !segment.is_empty());
		let (Some(kind), Some(id)) = (segments.next(), segments.next()) else {
			return Ok(None);
		};
		let category = segments.next().unwrap_or("en");
		Ok(match kind {
			"series" => Some(DeepLinkResult::Manga {
				key: format!("{id}/{category}"),
			}),
			"book" => {
				let book: BookDetails =
					Request::get(format!("{BASE_URL}/api/books?id={id}&lang={category}"))?
						.json_owned()?;
				Some(DeepLinkResult::Chapter {
					manga_key: format!("{}/{category}", book.series.id),
					key: Section::all()[0].key(id),
				})
			}
			_ => None,
		})
	}
}

register_source!(
	Bunkobon,
	Home,
	ListingProvider,
	PageImageProcessor,
	DeepLinkHandler
);
