#![no_std]
use aidoku::{
	Chapter, ContentRating, DeepLinkHandler, DeepLinkResult, FilterValue, ImageRequestProvider,
	ImageResponse, Manga, MangaPageResult, Page, PageContent, PageContext, PageImageProcessor,
	Result, Source, Viewer,
	alloc::{string::String, vec::Vec},
	canvas::Rect,
	helpers::uri::encode_uri_component,
	imports::{
		canvas::{Canvas, ImageRef},
		net::Request,
		std::send_partial_result,
	},
	prelude::*,
};

mod helpers;
mod models;

use helpers::*;
use models::*;

const BASE_URL: &str = "https://mangarawjp.tv";
const IMG_CDN: &str = "https://img-cdn.stackpathcdn.app";

struct MangaRawJP;

impl Source for MangaRawJP {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		// searching has its own endpoint that the ordering paths cannot be applied
		// to, so a query takes precedence over the sort filter, which the app hides
		// while searching
		if let Some(query) = query.filter(|query| !query.is_empty()) {
			let query = encode_uri_component(query);
			return parse_listing_page(&format!("{BASE_URL}?s={query}&page={page}"));
		}

		// the site has no sort parameter: each ordering is served from its own path
		let url = match sort_index(&filters) {
			// all-time view count, descending
			1 => format!("{BASE_URL}/ranking/{page}/"),
			// most recently updated chapters first; page 1 is the site home page
			_ => format!("{BASE_URL}/page/{page}/"),
		};
		parse_listing_page(&url)
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let manga_url = format!("{BASE_URL}{}", manga.key);
		let html = Request::get(&manga_url)?.html()?;

		if needs_details {
			manga.title = clean_title(
				html.select_first("h1")
					.and_then(|e| e.text())
					.unwrap_or(manga.title),
			);
			manga.cover = html
				.select_first(".post-cover > img")
				.and_then(|el| el.attr("abs:src"));
			manga.description = html.select(".page-h p").and_then(|els| {
				let texts: Vec<String> = els.filter_map(|el| el.own_text()).collect();
				if texts.is_empty() {
					None
				} else {
					Some(texts.join("\n "))
				}
			});
			manga.url = Some(manga_url);
			manga.tags = html.select(".category-warp > a, .tag-list > a").map(|els| {
				let mut tags = els.filter_map(|el| el.text()).collect::<Vec<String>>();
				tags.sort();
				tags.dedup();
				tags
			});
			let tags = manga.tags.as_deref().unwrap_or(&[]);
			manga.content_rating = if tags.iter().any(|e| e == "オトナ" || e.contains("エロ"))
			{
				ContentRating::NSFW
			} else if tags.iter().any(|e| e == "Ecchi") {
				ContentRating::Suggestive
			} else {
				ContentRating::Safe
			};
			manga.viewer = Viewer::RightToLeft;

			if needs_chapters {
				send_partial_result(&manga);
			}
		}

		if needs_chapters {
			manga.chapters = html.select(".ch-list li a").map(|elements| {
				elements
					.filter_map(|element| {
						let url = element.attr("abs:href")?;
						let key = url.strip_prefix(BASE_URL)?.into();
						let title_text = element.text()?;
						let chapter_number = extract_ch_number(&title_text);
						Some(Chapter {
							key,
							chapter_number,
							url: Some(url),
							..Default::default()
						})
					})
					.collect::<Vec<_>>()
			});
		}

		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let url = format!("{BASE_URL}{}", chapter.key);
		let html = Request::get(&url)?.html()?;

		// the reader is empty and pulls the image list from the api, keyed by ids an inline
		// script declares
		// e.g. <script>window.MangaId =  133 ;window.CNumber =  10 </script>
		let read_id = |name, fractional| {
			html.select("script")?
				.filter_map(|script| script.data().or_else(|| script.html()))
				.find_map(|data| read_window_number(&data, name, fractional))
		};
		let manga_id =
			read_id("window.MangaId", false).ok_or_else(|| error!("Manga ID not found"))?;
		let chapter_num =
			read_id("window.CNumber", true).ok_or_else(|| error!("Chapter number not found"))?;

		let api_url = format!("{BASE_URL}/api/v1/get/c");
		let body = format!("{{\"m\":{manga_id},\"n\":{chapter_num}}}");

		let response = Request::post(&api_url)?
			.body(body)
			.header("Content-Type", "application/json")
			.header("Accept", "application/json, text/plain, */*")
			.header("Referer", &url)
			.send()?
			.get_json::<ChapterApiResponse>()?;

		if response.e.is_empty() {
			bail!("No pages found");
		}

		let pages = response
			.e
			.into_iter()
			.map(|path| {
				let img_url = format!("{IMG_CDN}{path}");
				let mut context = PageContext::new();
				context.insert("key".into(), response.c.clone());
				Page {
					content: PageContent::url_context(img_url, context),
					..Default::default()
				}
			})
			.collect::<Vec<_>>();

		Ok(pages)
	}
}

fn sort_index(filters: &[FilterValue]) -> i32 {
	filters
		.iter()
		.find_map(|filter| match filter {
			FilterValue::Sort { index, .. } => Some(*index),
			_ => None,
		})
		.unwrap_or(0)
}

// the updates ordering starts at the home page, which stacks several ".post-list" blocks: the
// updates list, then the ranking and one per featured genre. entries are scoped to the first
// block, since scraping every one of them mixes the rankings and genre picks into the order
fn parse_listing_page(url: &str) -> Result<MangaPageResult> {
	let html = Request::get(url)?.html()?;

	// an exhausted listing still renders an empty block, so a missing block means
	// the page did not load rather than that there is nothing left to show
	let list = html
		.select_first(".post-list")
		.ok_or_else(|| error!("Manga list not found"))?;

	let entries = list
		.select("a")
		.map(|elements| {
			elements
				.filter_map(|element| {
					let url = element.attr("abs:href")?;
					let key = url.strip_prefix(BASE_URL).map(String::from)?;
					let title = element.select_first("h3")?.text()?;
					// the plain src is a base64 placeholder until the lazy loader runs
					let cover = element
						.select_first("img")
						.and_then(|img| img.attr("abs:data-src"));
					Some(Manga {
						key,
						title: clean_title(title),
						cover,
						url: Some(url),
						..Default::default()
					})
				})
				.collect::<Vec<Manga>>()
		})
		.unwrap_or_default();

	let has_next_page = !entries.is_empty();

	Ok(MangaPageResult {
		entries,
		has_next_page,
	})
}

impl PageImageProcessor for MangaRawJP {
	fn process_page_image(
		&self,
		response: ImageResponse,
		context: Option<PageContext>,
	) -> Result<ImageRef> {
		let Some(context) = context else {
			return Ok(response.image);
		};
		let Some(order_key) = context.get("key").filter(|s| !s.is_empty()) else {
			return Ok(response.image);
		};

		const XOR_KEY: &str = "mangarawjp.tv";

		let order_bytes = order_key
			.as_bytes()
			.chunks(2)
			.map(|chunk| {
				core::str::from_utf8(chunk)
					.ok()
					.and_then(|hex| u8::from_str_radix(hex, 16).ok())
					.ok_or_else(|| error!("Invalid order key"))
			})
			.collect::<Result<Vec<u8>>>()?;

		let key_bytes = XOR_KEY.as_bytes();
		let decoded_bytes = order_bytes
			.into_iter()
			.map(|mut byte| {
				for &k in key_bytes {
					byte ^= k;
				}
				Ok(byte)
			})
			.collect::<Result<Vec<u8>>>()?;

		let parts: Vec<i32> = String::from_utf8(decoded_bytes)
			.map_err(|_| error!("Invalid decoded result"))?
			.split(",")
			.filter_map(|s| s.parse().ok())
			.collect();

		let cols = parts.len().isqrt();

		let image_width = response.image.width();
		let image_height = response.image.height();

		// on ios copy_image decodes a downloaded image again on every call, so the tiles are copied
		// from a decoded one. get_image reads the current context, so this canvas is finished first
		let mut canvas = Canvas::new(image_width, image_height);
		canvas.draw_image(
			&response.image,
			Rect::new(0.0, 0.0, image_width, image_height),
		);
		let image = canvas.get_image();

		let mut canvas = Canvas::new(image_width, image_height);

		let unit_width = image_width / cols as f32;
		let unit_height = image_height / cols as f32;

		for (i, pos) in parts.iter().enumerate() {
			let sx = (*pos % cols as i32) as f32 * unit_width;
			let sy = (*pos / cols as i32) as f32 * unit_height;

			let dx = (i % cols) as f32 * unit_width;
			let dy = (i / cols) as f32 * unit_height;

			let src_rect = Rect::new(sx, sy, unit_width, unit_height);
			let dst_rect = Rect::new(dx, dy, unit_width, unit_height);

			canvas.copy_image(&image, src_rect, dst_rect);
		}

		Ok(canvas.get_image())
	}
}

impl ImageRequestProvider for MangaRawJP {
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		Ok(Request::get(url)?.header("Referer", &format!("{BASE_URL}/")))
	}
}

impl DeepLinkHandler for MangaRawJP {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(key) = url.strip_prefix(BASE_URL) else {
			return Ok(None);
		};

		const SERIES_PATH: &str = "/manga-raw/";

		if key.starts_with(SERIES_PATH) {
			// series: /manga-raw/TITLE-raw-free/, chapter: /manga-raw/TITLE-raw-free/第N話/
			let trimmed = key.trim_end_matches('/');
			let segments: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();

			if segments.len() > 2 {
				let manga_key = segments[..2].join("/");
				let manga_key = format!("/{manga_key}/");
				Ok(Some(DeepLinkResult::Chapter {
					manga_key,
					key: key.into(),
				}))
			} else {
				Ok(Some(DeepLinkResult::Manga { key: key.into() }))
			}
		} else {
			Ok(None)
		}
	}
}

register_source!(
	MangaRawJP,
	PageImageProcessor,
	ImageRequestProvider,
	DeepLinkHandler
);

#[cfg(test)]
mod test;
