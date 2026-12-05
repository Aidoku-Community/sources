use super::*;
use aidoku::alloc::Vec;
use aidoku_test::aidoku_test;

#[aidoku_test]
fn catalog_and_chapters_on_new_domain() {
	let source = MangaWorldTemplate::<MangaWorldAdult>::new();
	let catalog = source
		.get_search_manga_list(None, 1, Vec::new())
		.expect("catalog should load");
	assert!(!catalog.entries.is_empty());
	assert!(
		catalog
			.entries
			.iter()
			.all(|manga| manga.key.starts_with("/manga/"))
	);

	let manga = source
		.get_manga_update(catalog.entries.into_iter().next().unwrap(), true, true)
		.expect("manga details should load");
	assert!(
		manga
			.url
			.as_deref()
			.is_some_and(|url| url.starts_with(BASE_URL))
	);
	let chapters = manga.chapters.expect("chapter list should load");
	assert!(!chapters.is_empty());
	assert!(
		chapters
			.iter()
			.all(|chapter| chapter.key.starts_with("/manga/"))
	);
}
