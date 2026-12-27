use super::*;
use aidoku::alloc::vec;
use aidoku_test::aidoku_test;

const SORT_UPDATED: i32 = 0;
const SORT_RANKING: i32 = 1;

fn sort(index: i32) -> Vec<FilterValue> {
	vec![FilterValue::Sort {
		id: String::from("sort"),
		index,
		ascending: false,
	}]
}

fn browse(index: i32, page: i32) -> MangaPageResult {
	MangaRawJP
		.get_search_manga_list(None, page, sort(index))
		.expect("browse request should succeed")
}

fn leading_keys(result: &MangaPageResult) -> Vec<&String> {
	result
		.entries
		.iter()
		.take(5)
		.map(|manga| &manga.key)
		.collect()
}

#[aidoku_test]
fn test_pages() {
	let manga = browse(SORT_RANKING, 1).entries.remove(0);
	let mut manga = MangaRawJP
		.get_manga_update(manga, false, true)
		.expect("failed to fetch chapters");
	let chapter = manga.chapters.take().expect("no chapters").remove(0);
	let pages = MangaRawJP
		.get_page_list(manga, chapter)
		.expect("failed to fetch pages");
	assert!(!pages.is_empty());
	assert!(matches!(
		&pages[0].content,
		PageContent::Url(url, Some(context))
			if url.starts_with(IMG_CDN) && context.contains_key("key")
	));
}

#[aidoku_test]
fn test_read_window_number() {
	let data = "window.MangaId =  133 ;window.CNumber =  10.5 </script>";
	let read = |name, fractional| read_window_number(data, name, fractional);
	assert_eq!(read("window.MangaId", false).as_deref(), Some("133"));
	assert_eq!(read("window.CNumber", true).as_deref(), Some("10.5"));
	assert_eq!(read("window.CNumber", false).as_deref(), Some("10"));
	assert_eq!(read("window.Other", false), None);
	assert_eq!(
		read_window_number("window.MangaId = ;", "window.MangaId", false),
		None
	);
}

// the app sends no filter value until one is picked
#[aidoku_test]
fn test_sort_index_falls_back_to_the_first_option() {
	assert_eq!(sort_index(&[]), SORT_UPDATED);
	assert_eq!(sort_index(&sort(SORT_RANKING)), SORT_RANKING);
}

#[aidoku_test]
fn test_sort_updated() {
	assert!(
		!browse(SORT_UPDATED, 1).entries.is_empty(),
		"updates ordering should return entries"
	);
}

#[aidoku_test]
fn test_sort_updated_page_2() {
	assert!(
		!browse(SORT_UPDATED, 2).entries.is_empty(),
		"updates ordering page 2 should return entries"
	);
}

#[aidoku_test]
fn test_sort_ranking() {
	assert!(
		!browse(SORT_RANKING, 1).entries.is_empty(),
		"ranking ordering should return entries"
	);
}

#[aidoku_test]
fn test_browse_without_filters() {
	let result = MangaRawJP
		.get_search_manga_list(None, 1, Vec::new())
		.expect("browse request should succeed");
	assert!(!result.entries.is_empty(), "browse should return entries");
}

#[aidoku_test]
fn test_search() {
	let result = MangaRawJP
		.get_search_manga_list(Some(String::from("ワンピース")), 1, Vec::new())
		.expect("search request should succeed");
	assert!(!result.entries.is_empty(), "search should return entries");
}

// the query is also the top ranking entry, so matching it against the titles wouldn't catch a
// fallback to the sort paths. the result is compared against the ranking page instead
#[aidoku_test]
fn test_query_takes_precedence_over_sort() {
	let searched = MangaRawJP
		.get_search_manga_list(Some(String::from("ワンピース")), 1, sort(SORT_RANKING))
		.expect("search request should succeed");
	let ranking = browse(SORT_RANKING, 1);
	assert!(!searched.entries.is_empty(), "search should return entries");
	assert_ne!(
		leading_keys(&searched),
		leading_keys(&ranking),
		"a query should search rather than fall back to the ranking path"
	);
}

// an empty query has to fall through to the ordering paths
#[aidoku_test]
fn test_empty_query_falls_through_to_the_sort() {
	let result = MangaRawJP
		.get_search_manga_list(Some(String::new()), 1, sort(SORT_RANKING))
		.expect("browse request should succeed");
	let ranking = browse(SORT_RANKING, 1);
	assert!(!result.entries.is_empty(), "browse should return entries");
	assert_eq!(
		leading_keys(&result),
		leading_keys(&ranking),
		"an empty query should use the sort path"
	);
}

// scraping every ".post-list" of the home page mixes all four blocks in and repeats entries
#[aidoku_test]
fn test_updated_page_1_holds_only_the_updates_block() {
	let result = browse(SORT_UPDATED, 1);

	let mut keys = result
		.entries
		.iter()
		.map(|manga| manga.key.as_str())
		.collect::<Vec<_>>();
	let total = keys.len();
	keys.sort_unstable();
	keys.dedup();
	assert_eq!(keys.len(), total, "a page should not repeat entries");

	// one block currently holds 24 entries; the mixed-in version yields 84
	assert!(
		total <= 40,
		"a page should hold a single block, got {total} entries"
	);
}

// keys stay as the site-relative paths the hrefs hold, covers are joined into absolute urls
#[aidoku_test]
fn test_keys_stay_relative_and_covers_absolute() {
	let result = browse(SORT_UPDATED, 1);

	for manga in &result.entries {
		assert!(
			manga.key.starts_with("/manga-raw/"),
			"key should be a site-relative path, got {}",
			manga.key
		);
		let cover = manga.cover.as_ref().expect("entry should have a cover");
		assert!(
			cover.starts_with(BASE_URL),
			"cover should be an absolute url, got {cover}"
		);
	}
}

#[aidoku_test]
fn test_pagination_ends() {
	let result = browse(SORT_UPDATED, 9999);
	assert!(
		result.entries.is_empty() && !result.has_next_page,
		"out of range page should end pagination"
	);
}

// an option that doesn't change the order means the filter is a no-op
#[aidoku_test]
fn test_sorts_return_different_orders() {
	let updated = browse(SORT_UPDATED, 1);
	let ranking = browse(SORT_RANKING, 1);
	assert_ne!(
		leading_keys(&updated),
		leading_keys(&ranking),
		"the sort options should not resolve to the same order"
	);
}
