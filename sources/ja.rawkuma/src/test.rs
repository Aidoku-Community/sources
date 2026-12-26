use super::*;
use aidoku_test::aidoku_test;

const MANGA_KEY: &str = "/manga/one-piece/";
// the key this chapter had before the redesign
const CHAPTER_KEY: &str = "/manga/one-piece/chapter-999.128019/";

fn update(needs_details: bool, needs_chapters: bool) -> Manga {
	let manga = Manga {
		key: MANGA_KEY.into(),
		..Default::default()
	};
	Rawkuma
		.get_manga_update(manga, needs_details, needs_chapters)
		.expect("failed to update")
}

#[aidoku_test]
fn test_keys() {
	assert_eq!(manga_slug(MANGA_KEY), "one-piece");
	assert_eq!(chapter_number(CHAPTER_KEY), Some("999"));
	let key = chapter_key("kouiu-no-gaii", 65.5, 442654);
	assert_eq!(key, "/manga/kouiu-no-gaii/chapter-65.5.442654/");
	assert_eq!(chapter_number(&key), Some("65.5"));
	assert_eq!(chapter_number(MANGA_KEY), None);
}

#[aidoku_test]
fn test_update() {
	let manga = update(true, true);
	assert_eq!(manga.title, "One Piece");
	assert!(manga.cover.is_some());
	assert!(
		manga
			.authors
			.is_some_and(|authors| authors.iter().any(|name| name == "ODA Eiichiro"))
	);

	let mut keys = manga
		.chapters
		.expect("no chapters")
		.into_iter()
		.map(|chapter| chapter.key)
		.collect::<Vec<String>>();
	let count = keys.len();
	// more than a few pages of the api
	assert!(count > 1000, "only {count} chapters");
	assert!(keys.iter().any(|key| key == CHAPTER_KEY));
	keys.sort_unstable();
	keys.dedup();
	assert_eq!(keys.len(), count, "chapters are repeated");
}

#[aidoku_test]
fn test_partial_updates() {
	let details = update(true, false);
	assert_eq!(details.title, "One Piece");
	assert!(details.chapters.is_none());

	let chapters = update(false, true);
	assert!(chapters.title.is_empty());
	assert!(chapters.chapters.is_some());
}

#[aidoku_test]
fn test_missing_series() {
	let manga = Manga {
		key: manga_key("no-such-series"),
		..Default::default()
	};
	assert!(Rawkuma.get_manga_update(manga, true, true).is_err());
}

#[aidoku_test]
fn test_pages() {
	let manga = Manga {
		key: MANGA_KEY.into(),
		..Default::default()
	};
	let chapter = Chapter {
		key: CHAPTER_KEY.into(),
		..Default::default()
	};
	let pages = Rawkuma.get_page_list(manga, chapter).expect("no pages");
	assert!(pages.len() > 10);
	assert!(matches!(&pages[0].content, PageContent::Url(url, _) if url.starts_with("https://")));
}

#[aidoku_test]
fn test_filters() {
	let filters = Rawkuma.get_dynamic_filters().expect("no filters");
	assert_eq!(filters.len(), 1);

	let select = |id: &str, value: &str| FilterValue::Select {
		id: id.into(),
		value: value.into(),
	};
	let result = Rawkuma
		.get_search_manga_list(
			Some("love".into()),
			1,
			vec![
				select("genre", "romance"),
				select("type", "manga"),
				select("status", "completed"),
			],
		)
		.expect("failed to search");
	assert!(!result.entries.is_empty());

	for index in 0..SORT_VALUES.len() as i32 {
		let sort = FilterValue::Sort {
			id: "sort".into(),
			index,
			ascending: false,
		};
		let result = Rawkuma
			.get_search_manga_list(None, 2, vec![sort])
			.expect("failed to sort");
		assert!(!result.entries.is_empty());
		assert!(result.has_next_page);
	}
}

#[aidoku_test]
fn test_home() {
	let home = Rawkuma.get_home().expect("no home");
	assert_eq!(home.components.len(), 5);
	for component in home.components {
		assert!(match component.value {
			HomeComponentValue::BigScroller { entries, .. } => !entries.is_empty(),
			HomeComponentValue::Scroller { entries, .. } => !entries.is_empty(),
			HomeComponentValue::MangaList { entries, .. } => !entries.is_empty(),
			HomeComponentValue::MangaChapterList { entries, .. } => !entries.is_empty(),
			_ => false,
		});
	}
}

#[aidoku_test]
fn test_listings() {
	for id in ["/latest-update/", "daily", "weekly", "monthly", "views"] {
		let listing = Listing {
			id: id.into(),
			..Default::default()
		};
		let result = Rawkuma.get_manga_list(listing, 1).expect("failed listing");
		assert!(!result.entries.is_empty(), "{id} is empty");
		assert!(result.has_next_page);
	}
}

#[aidoku_test]
fn test_deep_links() {
	let handle = |url: &str| Rawkuma.handle_deep_link(url.into()).expect("failed link");
	assert!(matches!(
		handle("https://rawkuma.net/series/one-piece?ref=x"),
		Some(DeepLinkResult::Manga { key }) if key == MANGA_KEY
	));
	assert!(matches!(
		handle("https://rawkuma.net/series/one-piece/chapter/999"),
		Some(DeepLinkResult::Chapter { manga_key, key })
			if manga_key == MANGA_KEY && key == CHAPTER_KEY
	));
	assert!(handle("https://rawkuma.net/library").is_none());
}
