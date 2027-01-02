#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, Home, HomeLayout, ImageRequestProvider, Manga,
	MangaPageResult, Page, PageContext, Result, Source,
	alloc::{String, Vec},
	imports::net::Request,
	prelude::*,
};

mod helpers;
mod rsc;

const BASE_URL: &str = "https://silentquill.net";

struct Armageddon;

impl Source for Armageddon {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<aidoku::FilterValue>,
	) -> Result<MangaPageResult> {
		helpers::search(query, page, filters)
	}

	fn get_manga_update(
		&self,
		manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		helpers::update_manga(manga, needs_details, needs_chapters)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		helpers::pages(&chapter.key)
	}
}

impl Home for Armageddon {
	fn get_home(&self) -> Result<HomeLayout> {
		helpers::home()
	}
}

impl ImageRequestProvider for Armageddon {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		Ok(Request::get(url)?
			.header("User-Agent", helpers::USER_AGENT)
			.header("Referer", &format!("{BASE_URL}/")))
	}
}

impl DeepLinkHandler for Armageddon {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let rest = url
			.strip_prefix("https://www.")
			.or_else(|| url.strip_prefix("https://"))
			.unwrap_or(&url);
		let Some(path) = rest
			.strip_prefix("silentquill.net")
			.or_else(|| rest.strip_prefix("www.silentquill.net"))
		else {
			return Ok(None);
		};
		let path = path
			.split(['?', '#'])
			.next()
			.unwrap_or_default()
			.trim_matches('/');
		if let Some(rest) = path.strip_prefix("series/") {
			let mut parts = rest.split('/').filter(|part| !part.is_empty());
			let (Some(series), chapter) = (parts.next(), parts.next()) else {
				return Ok(None);
			};
			if parts.next().is_some() {
				return Ok(None);
			}
			return Ok(Some(match chapter {
				Some(chapter) => DeepLinkResult::Chapter {
					manga_key: series.into(),
					key: chapter.into(),
				},
				None => DeepLinkResult::Manga { key: series.into() },
			}));
		}
		let Some((chapter, manga)) = helpers::chapter_manga(path) else {
			return Ok(None);
		};
		Ok(Some(DeepLinkResult::Chapter {
			manga_key: manga,
			key: chapter,
		}))
	}
}

register_source!(Armageddon, Home, ImageRequestProvider, DeepLinkHandler);

#[cfg(test)]
mod tests {
	use super::*;
	use aidoku::{DeepLinkHandler, FilterValue, Home, Manga, Source, alloc::vec};
	use aidoku_test::aidoku_test;

	#[aidoku_test]
	fn deep_links_resolve() {
		let source = Armageddon::new();
		assert!(matches!(
			source
				.handle_deep_link("https://silentquill.net/series/c-level-magic-student-who-thinks-he-is-sss-class/".into())
				.unwrap(),
			Some(DeepLinkResult::Manga { key }) if key == "c-level-magic-student-who-thinks-he-is-sss-class"
		));
		assert!(matches!(
			source
				.handle_deep_link("https://silentquill.net/series/c-level-magic-student-who-thinks-he-is-sss-class/c-level-magic-student-who-thinks-he-is-sss-class-chapter-9/".into())
				.unwrap(),
			Some(DeepLinkResult::Chapter { manga_key, key })
				if manga_key == "c-level-magic-student-who-thinks-he-is-sss-class"
					&& key == "c-level-magic-student-who-thinks-he-is-sss-class-chapter-9"
		));
		assert!(matches!(
			source
				.handle_deep_link("https://www.silentquill.net/doing-secret-things-with-the-holy-maidens-ch-62/?x=1".into())
				.unwrap(),
			Some(DeepLinkResult::Chapter { manga_key, key })
				if manga_key == "doing-secret-things-with-the-holy-maidens"
					&& key == "doing-secret-things-with-the-holy-maidens-ch-62"
		));
		assert!(
			source
				.handle_deep_link("https://example.com/series/foo/".into())
				.unwrap()
				.is_none()
		);
	}

	#[aidoku_test]
	fn searches_and_loads_live_pages() {
		let source = Armageddon::new();
		let result = source
			.get_search_manga_list(Some("c-level".into()), 1, Vec::new())
			.expect("search failed");
		assert!(
			result
				.entries
				.iter()
				.any(|entry| entry.key == "c-level-magic-student-who-thinks-he-is-sss-class")
		);
		let filtered = source
			.get_search_manga_list(
				None,
				1,
				vec![FilterValue::Select {
					id: "status".into(),
					value: "completed".into(),
				}],
			)
			.expect("filtered search failed");
		assert!(!filtered.entries.is_empty());

		let manga = source
			.get_manga_update(
				Manga {
					key: "c-level-magic-student-who-thinks-he-is-sss-class".into(),
					..Default::default()
				},
				true,
				true,
			)
			.expect("update failed");
		assert_eq!(
			manga.title,
			"C-level Magic Student Who Thinks He Is SSS Class"
		);
		assert_eq!(manga.status, aidoku::MangaStatus::Ongoing);
		assert!(manga.description.is_some());
		let chapters = manga.chapters.clone().expect("chapters missing");
		assert_eq!(chapters.len(), 9);
		assert_eq!(chapters[0].chapter_number, Some(9.0));
		let pages = source
			.get_page_list(manga, chapters[0].clone())
			.expect("pages failed");
		assert_eq!(pages.len(), 39);

		let home = source.get_home().expect("home failed");
		assert!(!home.components.is_empty());
	}
}
