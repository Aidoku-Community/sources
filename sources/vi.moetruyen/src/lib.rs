#![no_std]
use aidoku::{
	AidokuError, BaseUrlProvider, Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Home,
	HomeComponent, HomeLayout, HomePartialResult, ImageResponse, Listing, ListingKind,
	ListingProvider, Manga, MangaPageResult, MangaWithChapter, Page, PageContent, PageContext,
	PageImageProcessor, Result, Source,
	alloc::{String, Vec, borrow::ToOwned, format, vec},
	helpers::uri::QueryParameters,
	imports::{
		canvas::ImageRef,
		defaults::defaults_get,
		net::{Request, TimeUnit, set_rate_limit},
		std::send_partial_result,
	},
	prelude::*,
};

mod ciphers;
mod helpers;
mod imgx;
mod models;
mod parser;
use imgx::ImgxAccessClient;
use models::ImgxGrant;

struct MoeTruyen;

impl Source for MoeTruyen {
	fn new() -> Self {
		set_rate_limit(3, 1, TimeUnit::Seconds);
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let base_url = self.get_base_url()?;
		let mut qs = QueryParameters::new();

		if query.is_some() {
			qs.push("q", query.as_deref());
		}
		for filter in filters {
			match filter {
				FilterValue::Text { id: _, value } => qs.push("q", Some(&value)),
				FilterValue::Sort {
					index, ascending, ..
				} => {
					let key = match index {
						0 => "updated",
						1 => "views",
						2 => "bookmarks",
						3 => "title",
						4 => "chapters",
						5 => "comments",
						_ => bail!("Invalid sort filter index"),
					};
					let suffix = if ascending { "asc" } else { "desc" };
					let sort_param = format!("{key}_{suffix}");
					qs.push("sort", Some(&sort_param));
				}
				FilterValue::MultiSelect {
					id: _,
					included,
					excluded,
				} => {
					for id in included {
						qs.push("include", Some(&id));
					}
					for id in excluded {
						qs.push("exclude", Some(&id));
					}
				}
				FilterValue::Select { id, value } => {
					qs.push(&id, Some(&value));
				}
				_ => continue,
			}
		}
		let url = format!("{}/manga?page={}&{}", base_url, page, qs);

		let html = Request::get(&url)?
			.header("Accept-Encoding", "identity")
			.header("Referer", &format!("{base_url}/"))
			.html()?;

		let entries = html
			.select("article.manga-card--list")
			.map(|elements| {
				elements
					.filter_map(|element| {
						let link = element.select_first("a")?;

						let manga = element.select_first("img")?;

						let title = manga.attr("alt")?.strip_prefix("Bìa ").map(String::from)?;

						let cover = manga.attr("abs:src");

						let key = link
							.attr("abs:href")
							.and_then(|url| helpers::get_manga_key(&url))?;

						Some(Manga {
							key,
							title,
							cover,
							..Default::default()
						})
					})
					.collect::<Vec<Manga>>()
			})
			.unwrap_or_default();

		let has_next_page = html
			.select_first(
				"nav[aria-label='Phân trang truyện'] a[aria-label='Trang sau']:not(.is-disabled)",
			)
			.and_then(|el| el.attr("href"))
			.map(|href| {
				let trimmed = href.trim();
				!trimmed.is_empty() && trimmed != "#"
			})
			.unwrap_or(false);

		Ok(MangaPageResult {
			entries,
			has_next_page,
		})
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let base_url = self.get_base_url()?;
		let manga_url = format!("{}/manga/{}", base_url, manga.key);

		let doc_html = Request::get(&manga_url)?
			.header("Accept-Encoding", "identity")
			.header("Referer", &format!("{base_url}/"))
			.html()?;

		if needs_details {
			let description = {
				let mut info_parts = Vec::new();

				if let Some(description) = parser::parse_description(&doc_html) {
					info_parts.push(description);
				}
				let alternative_names = parser::parse_altnative_names(&doc_html);
				if !alternative_names.is_empty() {
					let alternative_names = alternative_names
						.split('•')
						.map(str::trim)
						.filter(|name| !name.is_empty())
						.map(|name| format!("- {}", name))
						.collect::<Vec<String>>()
						.join("\n");
					if !alternative_names.is_empty() {
						info_parts.push(format!("\nTên khác:\n{}", alternative_names));
					}
				}
				info_parts.join("  \n")
			};

			manga.title = doc_html
				.select_first("h1.manga-detail-title")
				.and_then(|el| el.text())
				.unwrap_or(manga.title);

			manga.cover = doc_html
				.select_first(".detail-cover img")
				.and_then(|el| el.attr("abs:src"));
			if !description.trim().is_empty() {
				manga.description = Some(description);
			}
			manga.authors = parser::parse_authors(&doc_html);
			manga.tags = parser::parse_genres(&doc_html);
			manga.status = parser::parse_manga_status(
				doc_html
					.select_first(".manga-status-pill")
					.and_then(|el| el.text()),
			);
			manga.url = Some(manga_url.clone());

			if needs_chapters {
				send_partial_result(&manga);
			}
		}

		if needs_chapters {
			manga.chapters = Some(parser::fetch_chapter_list(&manga_url, &doc_html)?);
		}

		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let base_url = self.get_base_url()?;
		let chapter_url = format!("{}/manga/{}/chapters/{}", base_url, manga.key, chapter.key);
		let document = Request::get(&chapter_url)?
			.header("Accept-Encoding", "identity")
			.header("Referer", &format!("{base_url}/"))
			.header("Sec-Fetch-Dest", "document")
			.header("Sec-Fetch-Mode", "navigate")
			.html()?;

		let plain_urls = helpers::plain_page_urls(&document);
		let has_real_plain = plain_urls.iter().any(|url| helpers::is_real_page_url(url));
		let reader_pages = document.select_first("[data-reader-lazy-pages]");
		let total_pages = reader_pages
			.as_ref()
			.and_then(|element| element.attr("data-reader-total-pages"))
			.and_then(|value| value.parse::<usize>().ok())
			.unwrap_or(0);
		let access_url = reader_pages
			.as_ref()
			.and_then(|element| element.attr("data-reader-imgx-access-url"))
			.unwrap_or_default();
		let encrypted_media = ImgxAccessClient::encrypted_media(&document)
			.map_err(|error| error!("Failed to parse IMGX media: {error}"))?;
		let has_encrypted_media = encrypted_media.iter().any(|media| {
			helpers::is_real_page_url(&media.storage_key)
				|| helpers::is_real_page_url(&media.download_url)
		});
		let should_try_imgx = !access_url.trim().is_empty()
			&& (has_encrypted_media || (!has_real_plain && total_pages > 0));

		if should_try_imgx {
			let imgx_result = (|| -> core::result::Result<Vec<Page>, String> {
				let mut access = ImgxAccessClient::new(base_url, &chapter_url, document)?;
				let mut imgx_pages = access.fetch_pages(&encrypted_media, total_pages)?;
				imgx_pages.retain(|page| {
					helpers::is_real_page_url(&page.storage_key)
						&& helpers::is_real_page_url(&page.download_url)
				});
				imgx_pages.sort_by_key(|page| page.page_index);

				imgx_pages
					.into_iter()
					.map(|page| {
						let grant = page.grant.ok_or_else(|| {
							format!("IMGX grant missing page={}", page.page_index + 1)
						})?;
						let grant = serde_json::to_string(&grant)
							.map_err(|error| format!("Failed to serialize IMGX grant: {error}"))?;
						let mut context = PageContext::new();
						context.insert("imgx_grant".into(), grant);
						context.insert("imgx_storage_key".into(), page.storage_key);

						Ok(Page {
							content: PageContent::url_context(page.download_url, context),
							..Default::default()
						})
					})
					.collect()
			})();

			match imgx_result {
				Ok(pages) if !pages.is_empty() => return Ok(pages),
				Err(error) if !has_real_plain => bail!("IMGX page access failed: {error}"),
				_ => {}
			}
		}

		Ok(plain_urls
			.into_iter()
			.filter(|url| helpers::is_real_page_url(url))
			.map(|url| Page {
				content: PageContent::Url(url, None),
				..Default::default()
			})
			.collect())
	}
}

impl PageImageProcessor for MoeTruyen {
	fn process_page_image(
		&self,
		response: ImageResponse,
		context: Option<PageContext>,
	) -> Result<ImageRef> {
		let Some(context) = context else {
			return Ok(response.image);
		};
		let Some(grant) = context.get("imgx_grant") else {
			return Ok(response.image);
		};
		let storage_key = context
			.get("imgx_storage_key")
			.ok_or_else(|| error!("IMGX storage key missing"))?;
		let grant: ImgxGrant = serde_json::from_str(grant)
			.map_err(|error| error!("Failed to parse IMGX grant: {error}"))?;
		let encrypted = response.image.data();
		if encrypted.len() <= 13 || !encrypted.starts_with(b"IMGX") {
			return Ok(response.image);
		}
		let decoded = imgx::decode_protected_page(&encrypted, &grant, storage_key)
			.map_err(|error| error!("Failed to decode IMGX page: {error}"))?;

		Ok(ImageRef::new(&decoded))
	}
}

impl DeepLinkHandler for MoeTruyen {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(manga_key) = helpers::get_manga_key(&url) else {
			return Ok(None);
		};

		if let Some(chapter_key) = helpers::get_chapter_key(&url) {
			Ok(Some(DeepLinkResult::Chapter {
				manga_key,
				key: chapter_key,
			}))
		} else {
			Ok(Some(DeepLinkResult::Manga { key: manga_key }))
		}
	}
}

impl BaseUrlProvider for MoeTruyen {
	fn get_base_url(&self) -> Result<String> {
		Ok(defaults_get::<String>("url").unwrap_or_default())
	}
}

impl ListingProvider for MoeTruyen {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		match listing.id.as_str() {
			"latest" => self.get_search_manga_list(None, page, vec![]),
			_ => Err(AidokuError::Unimplemented),
		}
	}
}

impl Home for MoeTruyen {
	fn get_home(&self) -> Result<HomeLayout> {
		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components: vec![
				HomeComponent {
					title: Some("Truyện Nổi Bật".into()),
					subtitle: None,
					value: aidoku::HomeComponentValue::empty_big_scroller(),
				},
				HomeComponent {
					title: Some("Mới Cập Nhật".into()),
					subtitle: None,
					value: aidoku::HomeComponentValue::empty_manga_chapter_list(),
				},
			],
		}));

		let base_url = self.get_base_url()?;
		let doc_html = Request::get(base_url)?
			.header("Accept-Encoding", "identity")
			.html()?;

		let featured_manga = doc_html
			.select("article.featured-slide")
			.map(|elements| {
				elements
					.filter_map(|element| {
						let title = element
							.select_first(".featured-slide__content h3 a")
							.and_then(|el| el.text())
							.unwrap_or_default();

						let cover_image = element.select_first(".featured-slide__poster img")?;
						let cover = cover_image
							.attr("abs:src")
							.or_else(|| cover_image.attr("data-featured-src"));

						let description = element
							.select_first("p.featured-slide__description")
							.and_then(|el| el.text());

						let key = element
							.select_first("a")?
							.attr("abs:href")
							.and_then(|url| helpers::get_manga_key(&url))?;

						Some(Manga {
							key,
							title,
							cover,
							description,
							..Default::default()
						})
					})
					.collect::<Vec<Manga>>()
			})
			.unwrap_or_default();

		send_partial_result(&HomePartialResult::Component(HomeComponent {
			title: Some(String::from("Truyện Nổi Bật")),
			subtitle: None,
			value: aidoku::HomeComponentValue::BigScroller {
				entries: featured_manga,
				auto_scroll_interval: Some(10.0),
			},
		}));

		let latest_manga = doc_html
			.select("section:has(h2:contains(Mới Cập Nhật)) article")
			.map(|elements| {
				elements
					.filter_map(|element| {
						let manga = element.select_first("img")?;
						let title = manga.attr("alt")?.strip_prefix("Bìa ").map(String::from)?;
						let cover = manga.attr("abs:src");
						let key = element
							.select_first("a")?
							.attr("abs:href")
							.and_then(|url| helpers::get_manga_key(&url))?;

						let chapter = element.select_first(".manga-chapter-label")?;
						let chapter_url = chapter.attr("abs:href")?;
						let chapter_key = helpers::get_chapter_key(&chapter_url)?;
						let number = chapter
							.text()
							.and_then(|text| text.split_whitespace().last().map(ToOwned::to_owned))
							.filter(|number| !number.trim().is_empty())?;
						let chapter_number = number.parse::<f32>().ok();

						let chapter_title = match chapter_number {
							None => Some(format!("Chương {number}")),
							Some(_) => None,
						};

						Some(MangaWithChapter {
							manga: Manga {
								key,
								title,
								cover,
								..Default::default()
							},
							chapter: Chapter {
								key: chapter_key,
								title: chapter_title,
								chapter_number,
								url: Some(chapter_url),
								..Default::default()
							},
						})
					})
					.collect::<Vec<MangaWithChapter>>()
			})
			.unwrap_or_default();

		send_partial_result(&HomePartialResult::Component(HomeComponent {
			title: Some(String::from("Mới Cập Nhật")),
			subtitle: None,
			value: aidoku::HomeComponentValue::MangaChapterList {
				page_size: Some(5),
				entries: latest_manga,
				listing: Some(Listing {
					id: String::from("latest"),
					name: String::from("Mới Cập Nhật"),
					kind: ListingKind::Default,
				}),
			},
		}));

		Ok(HomeLayout::default())
	}
}

register_source!(
	MoeTruyen,
	Home,
	ListingProvider,
	DeepLinkHandler,
	PageImageProcessor,
	BaseUrlProvider
);
