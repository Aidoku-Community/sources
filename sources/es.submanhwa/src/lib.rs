#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, DynamicFilters, Filter, FilterValue, Home,
	HomeComponent, HomeComponentValue, HomeLayout, Link, Listing, ListingProvider, Manga,
	MangaPageResult, Page, PageContent, Result, SelectFilter, Source,
	alloc::{String, Vec, borrow::Cow, string::ToString, vec},
	imports::{html::Html, std::send_partial_result},
	prelude::*,
};

mod helpers;
mod parser;

use crate::{
	helpers::{
		BASE_URL, ChapterListDto, LibraryParams, chapter_url, fetch_html, fetch_json, library_url,
		manga_url, path_segments,
	},
	parser::{
		parse_chapters, parse_hero, parse_library, parse_manga_details, parse_manga_id,
		parse_page_urls, parse_update_mangas,
	},
};

const SORTS: &[&str] = &["", "new", "popular", "az"];
const CHAPTERS_PER_PAGE: i32 = 50;

struct SubManhwa;

impl Source for SubManhwa {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut params = LibraryParams::sorted("");
		params.query = query.as_deref().map(str::trim).filter(|q| !q.is_empty());
		for filter in &filters {
			match filter {
				FilterValue::Sort { index, .. } => {
					if let Some(sort) = SORTS.get(*index as usize) {
						params.sort = *sort;
					}
				}
				FilterValue::Select { id, value } => match id.as_str() {
					"type" => params.kind = value,
					"status" => params.status = value,
					"genre" => params.genre = value,
					_ => {}
				},
				_ => {}
			}
		}
		Ok(parse_library(&fetch_html(&library_url(&params, page))?))
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if !needs_details && !needs_chapters {
			return Ok(manga);
		}

		let html = fetch_html(&manga_url(&manga.key))?;

		if needs_details {
			parse_manga_details(&html, &mut manga);
			if needs_chapters {
				send_partial_result(&manga);
			}
		}

		if needs_chapters {
			let manga_id = parse_manga_id(&html)
				.ok_or_else(|| error!("No se pudo encontrar el ID del manga"))?;

			let mut chapters = Vec::new();
			let mut page = 1;
			loop {
				let offset = (page - 1) * CHAPTERS_PER_PAGE;
				let url = format!(
					"{BASE_URL}/lista-capitulos/serie/{manga_id}?orden=desc&offset={offset}&limit={CHAPTERS_PER_PAGE}"
				);
				let dto: ChapterListDto = fetch_json(&url)?;
				let fragment = Html::parse_fragment_with_url(dto.html, BASE_URL)?;
				let parsed = parse_chapters(&fragment, &manga.key);
				if parsed.is_empty() {
					break;
				}
				chapters.extend(parsed);
				if !dto.has_next {
					break;
				}
				page += 1;
			}
			manga.chapters = Some(chapters);
		}

		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let html = fetch_html(&chapter_url(&manga.key, &chapter.key))?;
		let urls = parse_page_urls(&html);
		if urls.is_empty() {
			bail!("No se encontraron páginas");
		}
		Ok(urls
			.into_iter()
			.map(|url| Page {
				content: PageContent::url(url),
				..Default::default()
			})
			.collect())
	}
}

impl ListingProvider for SubManhwa {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let sort = match listing.id.as_str() {
			"Popular" => "popular",
			"Latest" => "",
			_ => bail!("Listado no válido: {}", listing.id),
		};
		let url = library_url(&LibraryParams::sorted(sort), page);
		Ok(parse_library(&fetch_html(&url)?))
	}
}

impl Home for SubManhwa {
	fn get_home(&self) -> Result<HomeLayout> {
		let html = fetch_html(BASE_URL)?;

		let mut components = Vec::new();
		let hero = parse_hero(&html);
		if !hero.is_empty() {
			components.push(HomeComponent {
				title: Some("🔥 Más vistos hoy".to_string()),
				subtitle: None,
				value: HomeComponentValue::BigScroller {
					entries: hero,
					auto_scroll_interval: Some(8.0),
				},
			});
		}

		for (panel_id, title, listing) in [
			("up-general", "📜 Últimas actualizaciones (+15)", None),
			("up-adult", "🔞 Últimas actualizaciones (+18)", None),
			("up-manga", "📖 Últimas actualizaciones (Manga)", None),
			("up-shoujo", "🌸 Últimas actualizaciones (Shoujo)", None),
			("up-bl", "💜 Últimas actualizaciones (BL)", None),
			("up-comic", "📘 Últimas actualizaciones (Comic)", None),
		] {
			let entries: Vec<Link> = parse_update_mangas(&html, panel_id)
				.into_iter()
				.map(Link::from)
				.collect();
			if !entries.is_empty() {
				components.push(HomeComponent {
					title: Some(title.into()),
					subtitle: None,
					value: HomeComponentValue::Scroller { entries, listing },
				});
			}
		}

		Ok(HomeLayout { components })
	}
}

impl DeepLinkHandler for SubManhwa {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		Ok(match path_segments(&url).as_slice() {
			["serie", slug] => Some(DeepLinkResult::Manga {
				key: (*slug).into(),
			}),
			["serie", manga_key, key] => Some(DeepLinkResult::Chapter {
				manga_key: (*manga_key).into(),
				key: (*key).into(),
			}),
			_ => None,
		})
	}
}

impl DynamicFilters for SubManhwa {
	fn get_dynamic_filters(&self) -> Result<Vec<Filter>> {
		let html = fetch_html(&format!("{BASE_URL}/biblioteca"))?;
		let mut options: Vec<Cow<'static, str>> = vec!["Todos".into()];
		let mut ids: Vec<Cow<'static, str>> = vec!["".into()];

		for a in html.select("#tag-chips > a").into_iter().flatten() {
			let Some(raw_name) = a.own_text() else {
				continue;
			};
			let name = raw_name.trim();
			let Some(key) = a.attr("data-name") else {
				continue;
			};
			let key = key.trim();
			if name.is_empty() || key.is_empty() {
				continue;
			}
			options.push(String::from(name).into());
			ids.push(format!("tag_{key}").into());
		}

		Ok(vec![
			SelectFilter {
				id: "genre".into(),
				title: Some("Géneros".into()),
				is_genre: true,
				options,
				ids: Some(ids),
				..Default::default()
			}
			.into(),
		])
	}
}

register_source!(
	SubManhwa,
	ListingProvider,
	Home,
	DeepLinkHandler,
	DynamicFilters
);
