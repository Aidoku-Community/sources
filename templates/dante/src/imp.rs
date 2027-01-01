use crate::{
	Params,
	helpers::{SORTS, SearchParams, catalogue, parse_path},
	home,
	models::{DetailsPage, NovelPage, ReaderPage},
	rsc, settings,
};
use aidoku::{
	Chapter, DeepLinkResult, FilterValue, HomeLayout, Listing, Manga, MangaPageResult, Page,
	PageContent, Result,
	alloc::{String, Vec, vec},
	prelude::*,
};

pub trait Impl {
	fn new() -> Self;

	fn params(&self) -> Params;

	fn get_search_manga_list(
		&self,
		params: &Params,
		query: Option<String>,
		_page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		if let Some((key, _)) = query.as_deref().and_then(|query| parse_path(params, query))
			&& let Some(entry) = catalogue(params)?
				.into_iter()
				.find(|entry| entry.key() == key)
		{
			return Ok(MangaPageResult {
				entries: vec![entry.card(params.base_url)],
				has_next_page: false,
			});
		}

		let mut search = SearchParams::new(query);
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => {
					if let Some(sort) = SORTS.get(index as usize) {
						search.sort = sort;
					}
				}
				FilterValue::Select { id, value } if id == "status" && !value.is_empty() => {
					search.status = Some(value);
				}
				FilterValue::MultiSelect { id, included, .. } => match id.as_str() {
					"genre" => search.genres = included,
					"type" => search.types = included,
					_ => {}
				},
				_ => {}
			}
		}
		// A genre included in a search overrides its exclusion in settings.
		let genres = &search.genres;
		search
			.excluded_genres
			.retain(|genre| !genres.contains(genre));

		search.search(params)
	}

	fn get_manga_list(
		&self,
		params: &Params,
		listing: Listing,
		_page: i32,
	) -> Result<MangaPageResult> {
		let mut search = SearchParams::new(None);
		match listing.id.as_str() {
			"latest" => search.novels = Some(false),
			"novels" => search.novels = Some(true),
			"completed" => search.status = Some("completed".into()),
			"sale" => search.on_sale = true,
			_ => bail!("Unknown listing"),
		}
		search.search(params)
	}

	fn get_manga_update(
		&self,
		params: &Params,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let Some(DetailsPage { data_details }) =
			rsc::objects(&rsc::fetch(params, &manga.key)?, &["dataDetails"]).pop()
		else {
			bail!("Series not found");
		};
		if needs_details {
			manga.copy_from(data_details.details(params.base_url));
		}
		if needs_chapters {
			let hide_locked = settings::hide_locked();
			manga.chapters = Some(
				data_details
					.chapters
					.iter()
					.rev()
					.filter(|chapter| !hide_locked || !chapter.is_locked)
					.map(|chapter| {
						let chapter = chapter.chapter(&manga.key);
						Chapter {
							url: Some(format!("{}{}", params.base_url, chapter.key)),
							..chapter
						}
					})
					.collect(),
			);
		}
		Ok(manga)
	}

	fn get_page_list(&self, params: &Params, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let flight = rsc::fetch(params, &chapter.key)?;
		if chapter.key.starts_with("/novel/") {
			let Some(NovelPage { document }) = rsc::objects(&flight, &["document"])
				.pop()
				.filter(|page: &NovelPage| !page.document.blocks.is_empty())
			else {
				bail!("This chapter is locked or has no text");
			};
			let paragraphs: Vec<_> = document
				.blocks
				.iter()
				.map(|block| block.markdown())
				.collect();
			return Ok(vec![Page {
				content: PageContent::text(paragraphs.join("\n\n")),
				..Default::default()
			}]);
		}
		let Some(ReaderPage { data_read }) = rsc::objects(&flight, &["dataRead"]).pop() else {
			bail!("Chapter not found");
		};
		// The site lists a locked chapter's pages but refuses their images.
		if data_read.is_locked {
			bail!("This chapter is locked on the site");
		}
		if data_read.pages.is_empty() || data_read.pages.iter().any(String::is_empty) {
			bail!("This chapter has no pages");
		}
		Ok(data_read
			.pages
			.into_iter()
			.map(|path| Page {
				content: PageContent::url(format!("{}{path}", params.base_url)),
				..Default::default()
			})
			.collect())
	}

	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		home::get_home(params)
	}

	fn handle_deep_link(&self, params: &Params, url: String) -> Result<Option<DeepLinkResult>> {
		Ok(
			parse_path(params, &url).map(|(manga_key, chapter)| match chapter {
				Some(key) => DeepLinkResult::Chapter { manga_key, key },
				None => DeepLinkResult::Manga { key: manga_key },
			}),
		)
	}
}
