use crate::{
	Chapters, Params, Search,
	helpers::{
		cards, chapter_url, chapters, details, has_next_page, html, link_keys, list_url, novel_page,
	},
	home, markdown,
};
use aidoku::{
	Chapter, DeepLinkResult, FilterValue, HomeLayout, Listing, Manga, MangaPageResult, Page,
	PageContent, Result,
	alloc::{String, Vec, string::ToString, vec},
	helpers::uri::QueryParameters,
	imports::std::send_partial_result,
	prelude::*,
};

// Filter ids are the site's own parameters: an exclusion goes in `{id}_exclude`, and a range's id
// names its lower and upper parameters as `from,to`.
fn push_filters<'a>(
	query: &mut QueryParameters,
	filters: &'a [FilterValue],
	sorts: &[&str],
) -> Vec<&'a str> {
	let mut set = Vec::new();
	for filter in filters {
		match filter {
			FilterValue::Sort { id, index, .. } => {
				if let Some(sort) = usize::try_from(*index).ok().and_then(|i| sorts.get(i)) {
					query.push_encoded(id, Some(sort));
					set.push(id.as_str());
				}
			}
			FilterValue::Select { id, value } if !value.is_empty() => {
				query.push_encoded(id, Some(value));
				set.push(id.as_str());
			}
			FilterValue::Text { id, value } if !value.is_empty() => {
				query.push(id, Some(value));
				set.push(id.as_str());
			}
			FilterValue::Range { id, from, to } => {
				let Some((from_id, to_id)) = id.split_once(',') else {
					continue;
				};
				for (name, bound) in [(from_id, from), (to_id, to)] {
					if let Some(bound) = bound {
						query.push_encoded(name, Some(&(*bound as i64).to_string()));
						set.push(name);
					}
				}
			}
			FilterValue::MultiSelect {
				id,
				included,
				excluded,
			} => {
				for value in included {
					query.push(id, Some(value));
				}
				for value in excluded {
					query.push(&format!("{id}_exclude"), Some(value));
				}
			}
			_ => {}
		}
	}
	set
}

pub trait Impl {
	/// The site's value for each option of the sort filter, in order.
	const SORTS: &[&str] = &[];

	fn new() -> Self;

	fn params(&self) -> Params;

	fn get_search_manga_list(
		&self,
		params: &Params,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let keywords = query.as_deref();
		let mut qs = QueryParameters::new();
		let path = match params.search {
			Search::Separate(_) | Search::Genres(_) if keywords.is_some() => {
				qs.push("keyword", keywords);
				"search"
			}
			Search::Separate(path) => {
				push_filters(&mut qs, &filters, Self::SORTS);
				path
			}
			Search::Combined(path, defaults) => {
				if keywords.is_some() {
					qs.push("keyword", keywords);
				}
				let set = push_filters(&mut qs, &filters, Self::SORTS);
				for (id, value) in defaults {
					if !set.contains(id) {
						qs.push_encoded(id, Some(value));
					}
				}
				path
			}
			Search::Genres(list) => {
				let genre = filters.iter().find_map(|filter| match filter {
					FilterValue::Select { id, value } if id == "genre" && !value.is_empty() => {
						Some(format!("genre/{value}"))
					}
					_ => None,
				});
				let url = list_url(params, genre.as_deref().unwrap_or(list), page);
				return self.parse_list(params, &url);
			}
		};
		if page > 1 {
			qs.push_encoded("page", Some(&page.to_string()));
		}
		let separator = if path.contains('?') { '&' } else { '?' };
		self.parse_list(
			params,
			&format!("{}/{path}{separator}{qs}", params.base_url),
		)
	}

	fn get_manga_list(
		&self,
		params: &Params,
		listing: Listing,
		page: i32,
	) -> Result<MangaPageResult> {
		self.parse_list(params, &list_url(params, &listing.id, page))
	}

	fn parse_list(&self, params: &Params, url: &str) -> Result<MangaPageResult> {
		let html = html(url)?;
		Ok(MangaPageResult {
			entries: cards(params, &html),
			has_next_page: has_next_page(params, &html),
		})
	}

	fn get_manga_update(
		&self,
		params: &Params,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let lists_on_page = matches!(params.chapters, Chapters::Paged | Chapters::Options);
		let page = if needs_details || needs_chapters && lists_on_page {
			Some(novel_page(params, &manga.key)?)
		} else {
			None
		};
		if needs_details && let Some(page) = &page {
			details(params, page, &mut manga)?;
			if needs_chapters {
				send_partial_result(&manga);
			}
		}
		if needs_chapters {
			manga.chapters = Some(chapters(params, &manga.key, page.as_ref())?);
		}
		Ok(manga)
	}

	fn get_page_list(&self, params: &Params, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let html = html(&chapter_url(params, &manga.key, &chapter.key))?;
		let content = html
			.select_first("#article, #chapter-content, #chr-content")
			.ok_or(error!("Chapter text not found"))?;
		// Ads and scripts sit in their own blocks between the paragraphs.
		if let Some(blocks) = content.select("div, script, ins, subtxt") {
			blocks.remove();
		}
		let text = markdown::parse(&content);
		if text.is_empty() {
			bail!("Chapter text not found");
		}
		Ok(vec![Page {
			content: PageContent::text(text),
			..Default::default()
		}])
	}

	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		Ok(HomeLayout {
			components: home::parse(params, &html(&params.base_url)?),
		})
	}

	fn handle_deep_link(&self, params: &Params, url: String) -> Result<Option<DeepLinkResult>> {
		Ok(
			link_keys(params, &url).map(|(manga_key, chapter)| match chapter {
				Some(key) => DeepLinkResult::Chapter { manga_key, key },
				None => DeepLinkResult::Manga { key: manga_key },
			}),
		)
	}
}
