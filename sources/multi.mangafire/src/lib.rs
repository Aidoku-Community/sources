#![no_std]
use aidoku::{
	Chapter, ContentRating, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider,
	Listing, ListingProvider, Manga, MangaPageResult, MangaStatus, Page, PageContext, Result,
	Source, Viewer,
	alloc::{String, Vec, string::ToString},
	imports::{html::Html, net::Request, std::send_partial_result},
	prelude::*,
};

mod helpers;
mod home;
mod models;
mod settings;
mod vrf;

use helpers::*;
use models::*;

const BASE_URL: &str = "https://mangafire.to";

struct MangaFire;

impl Source for MangaFire {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut qs = Vec::new();

		// parse filters
		for filter in filters {
			match filter {
				FilterValue::Text { id, value } => match id.as_str() {
					"author" | "artist" => {
						if let Some(tag) = find_tag_id(&value, id.as_str())? {
							qs.push((
								if id == "author" {
									"authors[]"
								} else {
									"artists[]"
								}
								.into(),
								tag.into(),
							));
						}
					}
					"minchap" => qs.push(("min_chap".into(), value.into())),
					_ => bail!("Invalid text filter id"),
				},
				FilterValue::Sort { index, .. } => {
					let (key, value) = match index {
						0 => ("order[relevance]", "desc"),
						1 => ("order[chapter_updated_at]", "desc"),
						2 => ("order[created_at]", "desc"),
						3 => ("order[title]", "asc"),
						4 => ("order[title]", "desc"),
						5 => ("order[year]", "desc"),
						6 => ("order[year]", "asc"),
						7 => ("order[score]", "desc"),
						8 => ("order[rank]", "asc"),
						9 => ("order[trending]", "desc"),
						10 => ("order[views_7d]", "desc"),
						11 => ("order[views_30d]", "desc"),
						12 => ("order[views_total]", "desc"),
						13 => ("order[follows_total]", "desc"),
						_ => bail!("Invalid sort filter index"),
					};
					qs.push((key.into(), value.into()));
				}
				FilterValue::MultiSelect {
					id,
					included,
					excluded,
				} => match id.as_str() {
					"genres" => {
						for option in included {
							qs.push(("genres_in[]".into(), option.into()));
						}
						for option in excluded {
							qs.push(("genres_ex[]".into(), option.into()));
						}
					}
					_ => {
						for option in included {
							qs.push((id.clone().into(), option.into()));
						}
					}
				},
				FilterValue::Select { id, value } => qs.push((id.into(), value.into())),
				FilterValue::Range { from, to, .. } => {
					if let Some(from) = from {
						qs.push(("year_from".into(), from.to_string().into()));
					}
					if let Some(to) = to {
						qs.push(("year_to".into(), to.to_string().into()));
					}
				}
				_ => {}
			}
		}

		if let Some(query) = query {
			qs.push(("keyword".into(), query.into()));
		}
		for lang in settings::get_languages()? {
			qs.push(("languages[]".into(), lang.into()));
		}
		if !qs.iter().any(|(key, _)| key == "content_ratings[]") {
			for rating in settings::get_content_ratings()? {
				qs.push(("content_ratings[]".into(), rating.into()));
			}
		}
		qs.push(("page".into(), page.to_string().into()));
		qs.push(("limit".into(), "50".into()));

		api_get::<ApiResponse<ApiManga>>("/titles", &qs).map(|response| MangaPageResult {
			entries: response.data.into_iter().map(Manga::from).collect(),
			has_next_page: response.meta.is_some_and(|meta| meta.has_more),
		})
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if manga.key.starts_with("/manga") {
			bail!("Migrate this title to update details.")
		}

		if needs_details {
			let details =
				api_get::<ApiDetailsResponse>(&format!("/titles/{}", manga.key), &[])?.data;

			manga.title = details.title;
			manga.cover = details.poster.and_then(ApiPoster::url);
			manga.authors = details.authors.map(entity_titles);
			manga.artists = details.artists.map(entity_titles);
			manga.description = details.synopsis_html.and_then(|html| {
				Html::parse_fragment(&html)
					.ok()
					.and_then(|doc| doc.select_first("body").and_then(|body| body.text()))
			});
			manga.url = Some(format!("{BASE_URL}/title/{}", manga.key));
			manga.tags = Some(api_tags(details.genres, details.themes));
			manga.status = match details.status.as_deref() {
				Some("releasing") => MangaStatus::Ongoing,
				Some("finished") => MangaStatus::Completed,
				Some("on_hiatus") => MangaStatus::Hiatus,
				Some("discontinued") => MangaStatus::Cancelled,
				_ => MangaStatus::Unknown,
			};
			manga.content_rating = match details.content_rating.as_deref() {
				Some("safe") => ContentRating::Safe,
				Some("suggestive") => ContentRating::Suggestive,
				Some("erotica" | "pornographic") => ContentRating::NSFW,
				_ => ContentRating::Unknown,
			};
			manga.viewer = match details.manga_type.as_deref() {
				Some("manhua" | "manhwa") => Viewer::Webtoon,
				_ => Viewer::RightToLeft,
			};

			if needs_chapters {
				send_partial_result(&manga);
			}
		}

		if needs_chapters {
			let mut chapters = Vec::new();
			let languages = settings::get_languages()?;
			for lang in &languages {
				let mut language_chapters = Vec::new();
				let mut page = 1;
				loop {
					let response = api_get::<ApiResponse<ApiChapter>>(
						&format!("/titles/{}/chapters", manga.key),
						&[
							("language".into(), lang.into()),
							("sort".into(), "number".into()),
							("order".into(), "desc".into()),
							("page".into(), page.to_string().into()),
							("limit".into(), "200".into()),
						],
					)?;

					language_chapters.extend(response.data);

					if !response.meta.is_some_and(|meta| meta.has_more) {
						break;
					}
					page += 1;
				}
				if settings::merge_chapters() {
					language_chapters =
						merge_duplicates(language_chapters, settings::prefer_official());
				}
				chapters.extend(
					language_chapters
						.into_iter()
						.map(|chapter| chapter.into_chapter(&manga.key, lang)),
				);
			}
			if languages.len() > 1 {
				chapters.sort_by_key(|c| core::cmp::Reverse(c.chapter_number.map(|n| n as i32)));
			}

			manga.chapters = Some(chapters);
		}

		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		api_get::<ApiPagesResponse>(&format!("/chapters/{}", chapter.key), &[]).map(|response| {
			response
				.data
				.pages
				.items
				.into_iter()
				.map(Page::from)
				.collect()
		})
	}
}

impl ImageRequestProvider for MangaFire {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		Ok(Request::get(url)?.header("Referer", &format!("{BASE_URL}/")))
	}
}

impl ListingProvider for MangaFire {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let (path, params) = home::list_params(&listing.id, page, "60")?;
		api_get::<ApiResponse<ApiManga>>(path, &params).map(|response| MangaPageResult {
			entries: response.data.into_iter().map(Manga::from).collect(),
			has_next_page: response.meta.is_some_and(|meta| meta.has_more),
		})
	}
}

impl DeepLinkHandler for MangaFire {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url.strip_prefix(BASE_URL) else {
			return Ok(None);
		};

		const TITLE_PATH: &str = "/title/";

		if let Some(path) = path.strip_prefix(TITLE_PATH) {
			// ex: https://mangafire.to/title/dkw-one-piece -> dkw
			// ex: https://mangafire.to/title/pm666-haimiya-senpai-wa-kowakute-kawaii/chapter/o9r601 -> pm666, o9r601
			let key = path
				.split(['-', '/'])
				.next()
				.filter(|hid| !hid.is_empty())
				.map(String::from)
				.ok_or(error!("Missing manga hid"))?;
			if let Some((_, chapter)) = path.split_once("/chapter/")
				&& let Some(chapter) = chapter
					.split(['/', '?', '#'])
					.next()
					.filter(|id| !id.is_empty())
			{
				Ok(Some(DeepLinkResult::Chapter {
					manga_key: key,
					key: chapter.into(),
				}))
			} else {
				Ok(Some(DeepLinkResult::Manga { key }))
			}
		} else {
			Ok(None)
		}
	}
}

register_source!(
	MangaFire,
	Home,
	ListingProvider,
	ImageRequestProvider,
	DeepLinkHandler
);

#[cfg(test)]
mod tests {
	use super::*;
	use aidoku::alloc::vec;
	use aidoku_test::aidoku_test;

	#[aidoku_test]
	fn deep_links() {
		let link = |url: &str| MangaFire.handle_deep_link(url.into()).unwrap();
		assert_eq!(
			link("https://mangafire.to/title/dkw-one-piece"),
			Some(DeepLinkResult::Manga { key: "dkw".into() })
		);
		assert_eq!(
			link(
				"https://mangafire.to/title/pm666-haimiya-senpai-wa-kowakute-kawaii/chapter/o9r601?page=2"
			),
			Some(DeepLinkResult::Chapter {
				manga_key: "pm666".into(),
				key: "o9r601".into()
			})
		);
		assert_eq!(
			link(
				"https://mangafire.to/title/pm666-haimiya-senpai-is-scary-but-cute/7511141-chapter-34-en"
			),
			Some(DeepLinkResult::Manga {
				key: "pm666".into()
			})
		);
	}

	#[aidoku_test]
	fn merges_duplicate_chapters() {
		let chapter = |id: &str, number: f32, official: bool, created_at: i64| ApiChapter {
			id: id.into(),
			number,
			name: None,
			r#type: Some(if official { "official" } else { "unofficial" }.into()),
			created_at: Some(created_at),
		};
		let chapters = || {
			vec![
				chapter("a", 2.0, false, 5),
				chapter("b", 2.0, true, 9),
				chapter("c", 1.0, false, 3),
				chapter("d", 1.0, false, 1),
				chapter("e", 0.5, true, 2),
			]
		};
		let ids = |prefer_official| -> Vec<String> {
			merge_duplicates(chapters(), prefer_official)
				.into_iter()
				.map(|c| c.id)
				.collect()
		};
		assert_eq!(ids(true), ["b", "d", "e"]);
		assert_eq!(ids(false), ["a", "d", "e"]);
	}
}
