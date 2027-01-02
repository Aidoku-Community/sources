#![no_std]

use aidoku::{
	ContentRating, HashMap, HomeComponent, HomeComponentValue, HomeLayout, Link, Listing, Manga,
	MangaStatus, Result, Source, Viewer,
	alloc::{String, Vec},
	imports::{defaults::defaults_get_map, html::Document, net::Request},
	prelude::*,
};
use madara::{Impl, LoadMoreStrategy, Madara, Params};

const BASE_URL: &str = "https://miwumh.com";
const LOGIN_KEY: &str = "login";

fn cookie_header(cookies: &HashMap<String, String>) -> Option<String> {
	let mut pairs: Vec<String> = cookies
		.iter()
		.filter(|(_, value)| !value.is_empty())
		.map(|(name, value)| format!("{name}={value}"))
		.collect();
	pairs.sort();
	(!pairs.is_empty()).then(|| pairs.join("; "))
}

fn login_cookie_header() -> Option<String> {
	cookie_header(&defaults_get_map(LOGIN_KEY)?)
}

struct Miwumh;

impl Miwumh {
	fn listing(id: &'static str, name: &'static str) -> Listing {
		Listing {
			id: id.into(),
			name: name.into(),
			..Default::default()
		}
	}
}

impl Impl for Miwumh {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			source_path: "manhwa".into(),
			use_load_more_request: LoadMoreStrategy::Never,
			viewer_override: Some(Viewer::Webtoon),
			datetime_format: "yyyy-MM-dd".into(),
			search_manga_selector:
				"article.mkjp-sr__item, .page-item-detail, .c-tabs-item__content".into(),
			search_manga_url_selector: ".mkjp-sr__title a, .post-title a".into(),
			search_manga_title_selector: ".mkjp-sr__title a, .post-title a".into(),
			search_manga_cover_selector: ".mkjp-sr__cover img, .item-thumb img".into(),
			details_title_selector: "h1.mkjp-mh__title".into(),
			details_cover_selector: ".mkjp-mh__cover img".into(),
			details_author_selector: ".mkjp-mh__by a".into(),
			details_description_selector: ".mkjp-summary__text".into(),
			details_tag_selector: ".mkjp-mh__genres a, #mkjp-tags .tags-content a".into(),
			details_status_selector: ".mkjp-mh__badge".into(),
			chapter_selector: "ul.version-chap li.mkjp-chapter".into(),
			chapter_url_selector: ".mkjp-chapter__text a".into(),
			chapter_title_selector: ".mkjp-chapter__text a".into(),
			chapter_date_selector: ".chapter-release-date i".into(),
			chapter_thumbnail_selector: ".mkjp-chapter__thumb img".into(),
			chapter_locked_selector: ".mkjp-ea-badge, .mkjp-ea-lock".into(),
			page_list_selector:
				".reading-content .page-break img, .reading-content img.wp-manga-chapter-img".into(),
			..Default::default()
		}
	}

	fn get_manga_status(&self, str: &str) -> MangaStatus {
		let text = str.trim();
		if text.contains("连载") || text.contains("連載") {
			MangaStatus::Ongoing
		} else if text.contains("完结") || text.contains("完結") {
			MangaStatus::Completed
		} else if text.contains("停刊") {
			MangaStatus::Cancelled
		} else if text.contains("休刊") {
			MangaStatus::Hiatus
		} else {
			MangaStatus::Unknown
		}
	}

	fn get_manga_content_rating(&self, _html: &Document, manga: &Manga) -> ContentRating {
		let is_safe = manga
			.tags
			.as_ref()
			.is_some_and(|tags| tags.iter().any(|tag| tag == "全年龄" || tag == "全年齡"));
		if is_safe {
			ContentRating::Safe
		} else {
			ContentRating::NSFW
		}
	}

	fn modify_request(&self, _params: &Params, request: Request) -> Result<Request> {
		Ok(match login_cookie_header() {
			Some(cookies) => request.header("Cookie", &cookies),
			None => request,
		})
	}

	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		let latest = self.get_manga_list(params, Self::listing("latest", "最近更新"), 1)?;
		let mut components = Vec::new();
		if !latest.entries.is_empty() {
			components.push(HomeComponent {
				title: Some("最近更新".into()),
				subtitle: None,
				value: HomeComponentValue::Scroller {
					entries: latest.entries.into_iter().map(Link::from).collect(),
					listing: Some(Self::listing("latest", "最近更新")),
				},
			});
		}
		if let Ok(ranked) = self.get_manga_list(params, Self::listing("rating", "评分"), 1)
			&& !ranked.entries.is_empty()
		{
			components.push(HomeComponent {
				title: Some("评分".into()),
				subtitle: None,
				value: HomeComponentValue::MangaList {
					ranking: true,
					page_size: Some(5),
					entries: ranked.entries.into_iter().map(Link::from).collect(),
					listing: Some(Self::listing("rating", "评分")),
				},
			});
		}
		Ok(HomeLayout { components })
	}
}

register_source!(
	Madara<Miwumh>,
	ListingProvider,
	Home,
	DeepLinkHandler,
	ImageRequestProvider
);

#[cfg(test)]
mod tests {
	use super::*;
	use aidoku::{DeepLinkHandler as _, DeepLinkResult, imports::html::Html};
	use aidoku_test::aidoku_test;

	#[aidoku_test]
	fn deep_link_handles_manhwa_series_and_chapters() {
		let source = <Madara<Miwumh> as Source>::new();
		let manga = source
			.handle_deep_link(String::from("https://miwumh.com/manhwa/15085/"))
			.unwrap()
			.unwrap();
		assert!(matches!(
			manga,
			DeepLinkResult::Manga { key } if key == "/manhwa/15085/"
		));
		let chapter = source
			.handle_deep_link(String::from("https://miwumh.com/manhwa/15085/c-360/"))
			.unwrap()
			.unwrap();
		assert!(matches!(
			chapter,
			DeepLinkResult::Chapter { manga_key, key }
				if manga_key == "/manhwa/15085/" && key == "/manhwa/15085/c-360/"
		));
		assert!(
			source
				.handle_deep_link(String::from("https://miwumh.com/user-settings/"))
				.unwrap()
				.is_none()
		);
	}

	#[aidoku_test]
	fn status_and_rating_follow_site_badges_and_tags() {
		use aidoku::alloc::vec;

		let miwumh = Miwumh;
		assert_eq!(miwumh.get_manga_status("连载中"), MangaStatus::Ongoing);
		assert_eq!(miwumh.get_manga_status("完结"), MangaStatus::Completed);
		assert_eq!(miwumh.get_manga_status("休刊"), MangaStatus::Hiatus);
		assert_eq!(miwumh.get_manga_status("停刊"), MangaStatus::Cancelled);

		let html = Html::parse("<div></div>").unwrap();
		let safe = Manga {
			tags: Some(vec![String::from("BL"), String::from("全年龄")]),
			..Default::default()
		};
		let nsfw = Manga {
			tags: Some(vec![String::from("BL")]),
			..Default::default()
		};
		assert_eq!(
			miwumh.get_manga_content_rating(&html, &safe),
			ContentRating::Safe
		);
		assert_eq!(
			miwumh.get_manga_content_rating(&html, &nsfw),
			ContentRating::NSFW
		);
	}

	#[aidoku_test]
	fn login_cookies_join_and_skip_empty_values() {
		let mut cookies = HashMap::new();
		assert_eq!(cookie_header(&cookies), None);
		cookies.insert(String::from("empty"), String::new());
		assert_eq!(cookie_header(&cookies), None);
		cookies.insert(
			String::from("wordpress_logged_in_abc"),
			String::from("user|token"),
		);
		cookies.insert(String::from("cf_clearance"), String::from("pass"));
		assert_eq!(
			cookie_header(&cookies).as_deref(),
			Some("cf_clearance=pass; wordpress_logged_in_abc=user|token")
		);
	}

	#[aidoku_test]
	fn search_card_parses_new_layout() {
		let miwumh = Miwumh;
		let params = miwumh.params();
		let html = Html::parse_with_url(
			r#"<article class="mkjp-sr__item">
				<div class="mkjp-sr__cover"><img data-src="https://miwumh.com/cover.jpg"></div>
				<h3 class="mkjp-sr__title"><a href="https://miwumh.com/manhwa/15085/">少年的新星</a></h3>
				<span class="mkjp-sr__status">连载中</span>
			</article>"#,
			BASE_URL,
		)
		.unwrap();
		let card = html.select_first("article.mkjp-sr__item").unwrap();
		let manga = miwumh.parse_manga_element(&params, card).unwrap();
		assert_eq!(manga.key, "/manhwa/15085/");
		assert_eq!(manga.title, "少年的新星");
		assert_eq!(manga.cover.as_deref(), Some("https://miwumh.com/cover.jpg"));
	}
}
