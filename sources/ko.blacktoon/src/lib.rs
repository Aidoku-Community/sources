#![no_std]

use core::cell::{Ref, RefCell};

use aidoku::{
	BaseUrlProvider, Chapter, ContentRating, DeepLinkHandler, DeepLinkResult, FilterValue,
	ImageRequestProvider, Manga, MangaPageResult, NotificationHandler, Page, PageContent,
	PageContext, Source, Viewer,
	alloc::{String, Vec, format},
	bail,
	helpers::{element::ElementHelpers, uri::encode_uri},
	imports::{
		error::Result,
		net::{Request, TimeUnit, set_rate_limit},
		std::send_partial_result,
	},
	register_source,
};

mod helpers;
mod models;

use models::{ChapterItem, Hosts, SeriesItem};

const PAGE_SIZE: usize = 24;

#[derive(Default)]
struct BaseUrlCache {
	configured: Option<String>,
	discovered: Option<String>,
}

#[derive(Default)]
pub struct BlackToon {
	base_url: RefCell<BaseUrlCache>,
	hosts: RefCell<Option<Hosts>>,
	ongoing_series: RefCell<Option<Vec<SeriesItem>>>,
	completed_series: RefCell<Option<Vec<SeriesItem>>>,
}

fn normalize_search(text: &str) -> String {
	let mut normalized = text.to_lowercase();
	normalized.retain(|c| !c.is_whitespace());
	normalized
}

impl BlackToon {
	fn current_base_url(&self) -> Ref<'_, str> {
		let configured = helpers::configured_base_url();
		let mut cache = self.base_url.borrow_mut();
		if cache.configured != configured {
			self.clear_content_cache();
			cache.configured = configured;
			cache.discovered = None;
		}
		if cache.configured.is_none() && cache.discovered.is_none() {
			cache.discovered = helpers::discover_base_url();
			if cache.discovered.is_some() {
				// A previous discovery failure may have populated the fallback domain's cache.
				self.clear_content_cache();
			}
		}
		drop(cache);
		Ref::map(self.base_url.borrow(), |cache| {
			cache
				.configured
				.as_deref()
				.or(cache.discovered.as_deref())
				.unwrap_or(helpers::DEFAULT_BASE_URL)
		})
	}

	fn clear_content_cache(&self) {
		*self.hosts.borrow_mut() = None;
		*self.ongoing_series.borrow_mut() = None;
		*self.completed_series.borrow_mut() = None;
	}

	fn get_hosts(&self, base_url: &str) -> Ref<'_, Hosts> {
		if self.hosts.borrow().is_none() {
			*self.hosts.borrow_mut() = Some(helpers::fetch_hosts(base_url));
		}
		Ref::map(self.hosts.borrow(), |h| h.as_ref().unwrap())
	}

	fn ensure_series(&self, completed: bool, base_url: &str) -> Result<()> {
		let cache = if completed {
			&self.completed_series
		} else {
			&self.ongoing_series
		};
		if cache.borrow().is_some() {
			return Ok(());
		}
		let file = if completed {
			"webtoon_0.js"
		} else {
			"webtoon_1.js"
		};
		let hosts = self.get_hosts(base_url);
		let url = format!("{}/{file}", hosts.webtoon);
		drop(hosts);

		let items = helpers::fetch_series_list(&url, base_url)?;
		*cache.borrow_mut() = Some(items);
		Ok(())
	}
}

impl Source for BlackToon {
	fn new() -> Self {
		set_rate_limit(5, 1, TimeUnit::Seconds);
		Self::default()
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let base_url = self.current_base_url();

		let mut sort_index = 0; // 0: 최신순, 1: 인기순
		let mut weekday = String::new();
		let mut filter_genre = None;
		let mut author = None;

		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => sort_index = index,
				FilterValue::Text { id, value } if id == "author" => {
					author = Some(normalize_search(&value)).filter(|s| !s.is_empty());
				}
				FilterValue::Select { id, value } if id == "weekday" => {
					weekday = value;
				}
				FilterValue::Select { id, value } if id == "genre" && !value.is_empty() => {
					filter_genre = Some(value);
				}
				_ => {}
			}
		}

		let is_finish = weekday == "finish";
		let is_weekday = !weekday.is_empty() && !is_finish;

		if !is_finish {
			self.ensure_series(false, &base_url)?;
		}
		if !is_weekday {
			self.ensure_series(true, &base_url)?;
		}

		let ongoing_borrow = self.ongoing_series.borrow();
		let completed_borrow = self.completed_series.borrow();

		let ongoing_slice = ongoing_borrow.as_deref().unwrap_or(&[]);
		let completed_slice = completed_borrow.as_deref().unwrap_or(&[]);

		let query = query
			.as_deref()
			.map(normalize_search)
			.filter(|s| !s.is_empty());

		let target_pday = match weekday.as_str() {
			"mon" => Some("1"),
			"tue" => Some("2"),
			"wed" => Some("3"),
			"thu" => Some("4"),
			"fri" => Some("5"),
			"sat" => Some("6"),
			"sun" => Some("7"),
			"ten" => Some("10"),
			_ => None,
		};

		let genre_pattern = filter_genre.as_deref().map(|g| format!(",{g},"));

		let matches = |item: &SeriesItem| -> bool {
			if let Some(pday) = target_pday
				&& item.pday != pday
			{
				return false;
			}

			if let Some(ref pattern) = genre_pattern
				&& !item.tag.contains(pattern)
			{
				return false;
			}

			if let Some(author) = author.as_deref()
				&& !(item.author.contains(author)
					|| normalize_search(&item.author).contains(author))
			{
				return false;
			}

			query.as_deref().is_none_or(|q| {
				item.title.contains(q)
					|| item.author.contains(q)
					|| normalize_search(&item.title).contains(q)
					|| normalize_search(&item.author).contains(q)
			})
		};

		let mut filtered: Vec<&SeriesItem> = Vec::new();
		if !is_finish {
			filtered.extend(ongoing_slice.iter().filter(|item| matches(item)));
		}
		if !is_weekday {
			filtered.extend(completed_slice.iter().filter(|item| matches(item)));
		}

		match sort_index {
			0 => filtered.sort_by_key(|a| core::cmp::Reverse(a.updated_at)),
			1 => filtered.sort_by_key(|a| core::cmp::Reverse(a.hot)),
			_ => {}
		}

		let total = filtered.len();
		let start = ((page - 1).max(0) as usize) * PAGE_SIZE;
		if start >= total {
			return Ok(MangaPageResult::default());
		}

		let end = (start + PAGE_SIZE).min(total);
		let hosts = self.get_hosts(&base_url);
		let entries: Vec<Manga> = filtered[start..end]
			.iter()
			.map(|item| item.to_manga(&hosts.image))
			.collect();

		Ok(MangaPageResult {
			entries,
			has_next_page: end < total,
		})
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let base_url = self.current_base_url();

		if needs_details {
			let url = format!("{base_url}/webtoon/{}.html", manga.key);
			let html = helpers::request_with_referer(&url, &base_url)?.html()?;

			if let Some(title) = html
				.select_first(".col-12.col-sm-5.col-md-5 h3, h3 b, h3")
				.and_then(|h3| h3.text())
				.filter(|t| !t.is_empty())
			{
				manga.title = title;
			}

			if let Some(p_nodes) = html.select(".col-12.col-sm-5.col-md-5 p") {
				for p in p_nodes {
					if let Some(text) = p.text()
						&& let Some((_, author_part)) = text.split_once("작가 :")
					{
						let clean_author = author_part
							.split(['\n', '\r', '\t'])
							.next()
							.unwrap_or(author_part)
							.trim();
						if !clean_author.is_empty() {
							let authors: Vec<String> = clean_author
								.split(',')
								.map(|s| s.trim().into())
								.filter(|s: &String| !s.is_empty())
								.collect();
							if !authors.is_empty() {
								manga.authors = Some(authors);
							}
						}
						break;
					}
				}
			}

			if let Some(desc_meta) = html
				.select_first("meta[name=\"description\"]")
				.and_then(|m| m.attr("content"))
			{
				let trimmed = desc_meta.trim();
				if !trimmed.is_empty() && !trimmed.contains("가장 많은 무료웹툰을 보유하고 있으며")
				{
					manga.description = Some(trimmed.into());
				}
			}
			if manga.description.is_none()
				&& let Some(desc_elem) = html
					.select_first(".col-12.col-sm-5.col-md-5 p[style*=\"color:#6c6f7a\"]")
					.and_then(|p| p.text_with_newlines())
			{
				let trimmed = desc_elem.trim();
				if !trimmed.is_empty() {
					manga.description = Some(trimmed.into());
				}
			}

			let mut is_completed = false;
			let mut is_nsfw = false;
			let mut has_weekday = false;

			if let Some(badge_nodes) = html.select(".col-12.col-sm-5.col-md-5 .badge") {
				let mut tags = Vec::new();
				for node in badge_nodes {
					let is_weekday_badge = node.has_class("badge-secondary");
					if is_weekday_badge {
						has_weekday = true;
					}
					if let Some(tag) = node.text()
						&& !tag.is_empty() && !tags.contains(&tag)
					{
						if tag == "성인" || tag.contains("19") {
							is_nsfw = true;
						}
						if tag == "완결" {
							is_completed = true;
						}
						if tag != "ALL"
							&& tag != "N" && tag != "성인"
							&& !tag.contains("19")
							&& !tag.contains("15")
							&& !is_weekday_badge
						{
							tags.push(tag);
						}
					}
				}
				if !tags.is_empty() {
					manga.tags = Some(tags);
				}
			}

			if !has_weekday {
				is_completed = true;
			}

			if let Some(ref completed) = *self.completed_series.borrow()
				&& completed.iter().any(|item| item.id == manga.key)
			{
				is_completed = true;
			}

			manga.content_rating = if is_nsfw {
				ContentRating::NSFW
			} else {
				ContentRating::Safe
			};

			manga.status = if is_completed {
				aidoku::MangaStatus::Completed
			} else {
				aidoku::MangaStatus::Ongoing
			};

			let hosts = self.get_hosts(&base_url);
			if let Some(o_src) = html
				.select_first("img.thumb2[o_src]")
				.and_then(|img| img.attr("o_src"))
			{
				manga.cover = Some(encode_uri(format!(
					"{}/{}",
					hosts.image,
					o_src.trim_start_matches('/')
				)));
			}

			manga.url = Some(url);
			manga.viewer = Viewer::Webtoon;

			if needs_chapters {
				send_partial_result(&manga);
			}
		}

		if needs_chapters {
			let hosts = self.get_hosts(&base_url);
			let url = format!("{}/data/toonlist/{}.js", hosts.toon_list, manga.key);
			drop(hosts);
			let content = helpers::request_with_referer(&url, &base_url)?.string()?;
			let Some(json_str) = helpers::extract_js_array(&content) else {
				bail!("회차 목록 데이터를 불러올 수 없습니다.");
			};
			let items: Vec<ChapterItem> = serde_json::from_str(json_str)?;

			let chapters: Vec<Chapter> = items
				.into_iter()
				.rev()
				.map(|c| Chapter {
					chapter_number: helpers::extract_chapter_number(&c.title),
					date_uploaded: helpers::parse_date_to_epoch(&c.date),
					url: Some(format!("{base_url}/webtoons/{}/{}.html", manga.key, c.id)),
					title: Some(c.title),
					key: c.id,
					..Default::default()
				})
				.collect();

			manga.chapters = Some(chapters);
		}

		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let base_url = self.current_base_url();
		let hosts = self.get_hosts(&base_url);
		let url = format!("{base_url}/webtoons/{}/{}.html", manga.key, chapter.key);
		let html = helpers::request_with_referer(&url, &base_url)?.html()?;

		let Some(imgs) = html.select("#toon_content_imgs img") else {
			bail!("회차 이미지를 불러올 수 없습니다.");
		};

		let pages: Vec<Page> = imgs
			.into_iter()
			.filter_map(|img| {
				let src = img.attr("o_src").or_else(|| img.attr("src"))?;
				let clean = src.trim();
				if clean.is_empty() {
					return None;
				}
				let full_url = if clean.starts_with("http") {
					encode_uri(clean)
				} else {
					encode_uri(format!("{}/{}", hosts.image, clean.trim_start_matches('/')))
				};
				Some(Page {
					content: PageContent::url(full_url),
					..Default::default()
				})
			})
			.collect();

		if pages.is_empty() {
			bail!("회차 이미지를 불러올 수 없습니다.");
		}

		Ok(pages)
	}
}

impl BaseUrlProvider for BlackToon {
	fn get_base_url(&self) -> Result<String> {
		Ok(String::from(&*self.current_base_url()))
	}
}

impl ImageRequestProvider for BlackToon {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		helpers::request_with_referer(&url, helpers::DEFAULT_BASE_URL)
	}
}

impl DeepLinkHandler for BlackToon {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let path = url.split(['?', '#']).next().unwrap_or(&url);
		if let Some((_, rest)) = path.split_once("/webtoons/") {
			if let Some((manga_id, file)) = rest.split_once('/') {
				let chap_id = file.strip_suffix(".html").unwrap_or(file);
				return Ok(Some(DeepLinkResult::Chapter {
					manga_key: manga_id.into(),
					key: chap_id.into(),
				}));
			}
		} else if let Some((_, file)) = path.split_once("/webtoon/") {
			let manga_id = file.strip_suffix(".html").unwrap_or(file);
			return Ok(Some(DeepLinkResult::Manga {
				key: manga_id.into(),
			}));
		}
		Ok(None)
	}
}

impl NotificationHandler for BlackToon {
	fn handle_notification(&self, notification: String) {
		if notification == "fetchLatestUrl"
			&& let Some(final_url) = helpers::discover_base_url()
		{
			helpers::set_base_url(final_url);
			self.clear_content_cache();
			*self.base_url.borrow_mut() = BaseUrlCache::default();
		}
	}
}

register_source!(
	BlackToon,
	BaseUrlProvider,
	ImageRequestProvider,
	DeepLinkHandler,
	NotificationHandler
);
