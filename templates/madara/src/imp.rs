use super::Params;
use crate::{
	crypto,
	helpers::{self, ElementImageAttr},
	home, markdown,
	models::*,
	settings,
};
use aidoku::{
	Chapter, ContentRating, DeepLinkResult, Filter, FilterValue, HomeLayout, Listing, Manga,
	MangaPageResult, MangaStatus, MultiSelectFilter, Page, PageContent, PageContext, Result,
	Viewer,
	alloc::{String, Vec, collections::BTreeSet, vec},
	helpers::string::StripPrefixOrSelf,
	imports::{
		html::{Document, Element},
		net::{Request, Response},
		std::send_partial_result,
	},
	prelude::*,
};
use base64::prelude::*;

pub trait Impl {
	fn new() -> Self;

	fn params(&self) -> Params;

	fn get_search_manga_list(
		&self,
		params: &Params,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let request = if helpers::should_use_load_more(params) {
			helpers::get_search_load_more_request(params, query, page, filters)?
		} else {
			helpers::get_search_request(params, query, page, filters)?
		};
		let html = helpers::checked(self.send_request(params, request)?)?.get_html()?;

		helpers::detect_load_more(params, &html);

		Ok(MangaPageResult {
			entries: html
				.select(&params.search_manga_selector)
				.map(|els| {
					els.filter_map(|el| self.parse_manga_element(params, el))
						.collect()
				})
				.unwrap_or_default(),
			has_next_page: helpers::has_next_page(params, &html, page),
		})
	}

	fn parse_manga_element(&self, params: &Params, element: Element) -> Option<Manga> {
		let url_element = element.select_first(&params.search_manga_url_selector)?;
		let key: String = url_element
			.attr("abs:href")?
			.strip_prefix_or_self(&params.base_url)
			.into();
		let title_element =
			if params.search_manga_title_selector == params.search_manga_url_selector {
				url_element
			} else {
				element.select_first(&params.search_manga_title_selector)?
			};
		let title = title_element.own_text()?;
		if key.trim_matches('/').trim().is_empty() || title.trim().is_empty() {
			return None;
		}
		let cover = element
			.select_first(&params.search_manga_cover_selector)
			.and_then(|img| img.img_attr(params.use_style_images));
		let is_novel = helpers::has_novel_badge(&element);
		Some(Manga {
			key,
			title: helpers::novel_label(title, is_novel),
			cover,
			..Default::default()
		})
	}

	fn get_manga_update(
		&self,
		params: &Params,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let url = format!("{}{}", params.base_url, manga.key);
		let html = helpers::checked(self.send_request(params, Request::get(&url)?)?)?.get_html()?;

		if needs_details {
			self.apply_manga_details(params, &mut manga, &html, &url);
		}

		if needs_chapters {
			let show_locked = settings::show_locked();
			let mut chapters = Vec::new();
			if !params.chapter_page_parameter.is_empty() {
				if needs_details {
					send_partial_result(&manga);
				}
				let base = url.strip_suffix('/').unwrap_or(&url);
				let referer = format!("{}/", params.base_url);
				let mut seen = BTreeSet::new();
				let mut page = 1usize;
				loop {
					let request = Request::post(format!(
						"{base}/ajax/chapters?{}={page}",
						params.chapter_page_parameter
					))?
					.header("Referer", &referer)
					.header("X-Requested-With", "XMLHttpRequest");
					let page_html =
						helpers::checked(self.send_request(params, request)?)?.get_html()?;
					let before = seen.len();
					for el in page_html
						.select(&params.chapter_selector)
						.ok_or(error!("Invalid chapter selector"))?
					{
						if let Some(chapter) = self.parse_chapter_element(params, el)
							&& seen.insert(chapter.key.clone())
						{
							chapters.push(chapter);
						}
					}
					let next = format!("{}={}", params.chapter_page_parameter, page + 1);
					let has_next = page_html
						.select("a[href]")
						.into_iter()
						.flatten()
						.filter_map(|a| a.attr("href"))
						.any(|href| href.split(['?', '&', '#']).skip(1).any(|part| part == next));
					if page > 1 && seen.len() == before {
						bail!("No new chapters on page {page}");
					}
					if !has_next {
						break;
					}
					page += 1;
				}
			} else {
				let mut chapter_elements = html
					.select(&params.chapter_selector)
					.ok_or(error!("Invalid chapter selector"))?;
				if chapter_elements.is_empty() {
					let request = if params.use_new_chapter_endpoint {
						let url = url.strip_suffix("/").unwrap_or(&url);
						Request::post(format!("{url}/ajax/chapters"))?
					} else {
						let manga_id = html
							.select_first("div[id^=manga-chapters-holder]")
							.and_then(|el| el.attr("data-id"))
							.ok_or_else(|| error!("Missing manga ID"))?;
						let body = format!("action=manga_get_chapters&manga={manga_id}");
						Request::post(format!("{}/wp-admin/admin-ajax.php", params.base_url))?
							.body(body)
							.header("Content-Type", "application/x-www-form-urlencoded")
					};
					if needs_details {
						send_partial_result(&manga);
					}
					let request = request
						.header("Referer", &format!("{}/", params.base_url))
						.header("X-Requested-With", "XMLHttpRequest");
					let html = helpers::checked(self.send_request(params, request)?)?.get_html()?;
					chapter_elements = html
						.select(&params.chapter_selector)
						.ok_or(error!("Invalid chapter selector"))?;
				}
				chapters.extend(
					chapter_elements.filter_map(|el| self.parse_chapter_element(params, el)),
				);
			}
			let plugin_locked = helpers::plugin_locked_slugs(params, &html);
			chapters.retain_mut(|chapter| {
				chapter.locked |= plugin_locked.contains(&helpers::chapter_slug(&chapter.key));
				show_locked || !chapter.locked
			});
			manga.chapters = Some(chapters);
		}

		Ok(manga)
	}

	fn apply_manga_details(&self, params: &Params, manga: &mut Manga, html: &Document, url: &str) {
		manga.title = html
			.select_first(&params.details_title_selector)
			.and_then(|e| e.own_text())
			.unwrap_or(core::mem::take(&mut manga.title));
		manga.cover = html
			.select_first(&params.details_cover_selector)
			.and_then(|img| img.img_attr(params.use_style_images))
			.or(manga.cover.take());
		manga.artists = helpers::credits(html, &params.details_artist_selector);
		manga.authors = helpers::credits(html, &params.details_author_selector);
		manga.description = html
			.select_first(&params.details_description_selector)
			.and_then(|div| {
				helpers::description(&div, &params.details_description_paragraph_selector)
			});
		manga.tags = html.select(&params.details_tag_selector).and_then(|els| {
			let mut tags: Vec<String> = els
				.filter_map(|el| el.text())
				.filter(|tag| !tag.is_empty())
				.collect();
			tags.sort_unstable();
			tags.dedup();
			(!tags.is_empty()).then_some(tags)
		});
		manga.url = Some(url.into());
		manga.status = html
			.select_first(&params.details_status_selector)
			.and_then(|span| span.text())
			.map(|text| self.get_manga_status(&text))
			.unwrap_or_default();
		manga.content_rating = self.get_manga_content_rating(html, manga);
		let kind = html
			.select_first(&params.details_type_selector)
			.and_then(|el| el.own_text());
		if kind
			.as_deref()
			.is_some_and(|kind| kind.eq_ignore_ascii_case("novel"))
		{
			manga.title = helpers::novel_label(core::mem::take(&mut manga.title), true);
		}
		// A webtoon genre outranks the type, which many sites leave at "Manga".
		let long_strip = manga.tags.iter().flatten().any(|tag| {
			matches!(
				tag.to_ascii_lowercase().as_str(),
				"webtoon" | "webtoons" | "long strip" | "manhwa" | "manhua"
			)
		});
		manga.viewer = params.viewer_override.unwrap_or_else(|| {
			if long_strip {
				Viewer::Webtoon
			} else {
				kind.map(|text| self.get_manga_viewer(&text, params.default_viewer))
					.unwrap_or(params.default_viewer)
			}
		});
	}

	fn get_manga_status(&self, str: &str) -> MangaStatus {
		match str {
			"OnGoing"
			| "Ongoing"
			| "Продолжается"
			| "Updating"
			| "Em Lançamento"
			| "Em lançamento"
			| "Em andamento"
			| "Em Andamento"
			| "En cours"
			| "En Cours"
			| "En cours de publication"
			| "Ativo"
			| "Lançando"
			| "Đang Tiến Hành"
			| "Devam Ediyor"
			| "Devam ediyor"
			| "In Corso"
			| "In Arrivo"
			| "مستمرة"
			| "مستمر"
			| "En Curso"
			| "En curso"
			| "Emision"
			| "Curso"
			| "En marcha"
			| "Publicandose"
			| "Publicándose"
			| "En emision"
			| "连载中"
			| "Devam Ediyo"
			| "Đang làm"
			| "Em postagem"
			| "Devam Eden"
			| "Em progresso"
			| "Em curso"
			| "Atualizações Semanais" => MangaStatus::Ongoing,
			"Completed" | "Completo" | "Completado" | "Concluído" | "Concluido" | "Finalizado"
			| "Achevé" | "Terminé" | "Hoàn Thành" | "مكتملة" | "مكتمل" | "已完结"
			| "Tamamlandı" | "Đã hoàn thành" | "Завершено" | "Tamamlanan" | "Complété" => {
				MangaStatus::Completed
			}
			"On Hold"
			| "Pausado"
			| "En espera"
			| "Durduruldu"
			| "Beklemede"
			| "Đang chờ"
			| "متوقف"
			| "En Pause"
			| "Заморожено"
			| "En attente" => MangaStatus::Hiatus,
			"Canceled" | "Cancelado" | "İptal Edildi" | "Güncel" | "Đã hủy" | "ملغي"
			| "Abandonné" | "Заброшено" | "Annulé" => MangaStatus::Cancelled,
			_ => MangaStatus::Unknown,
		}
	}

	fn get_manga_viewer(&self, str: &str, default: Viewer) -> Viewer {
		match str.to_ascii_lowercase().as_str() {
			"manga" => Viewer::RightToLeft,
			"manhwa" | "manhua" | "webtoon" => Viewer::Webtoon,
			_ => default,
		}
	}

	fn get_manga_content_rating(&self, html: &Document, manga: &Manga) -> ContentRating {
		if html.select_first(".manga-title-badges.adult").is_some() {
			ContentRating::NSFW
		} else if let Some(ref tags) = manga.tags {
			let mut suggestive = false;
			for tag in tags {
				let tag = tag.to_ascii_lowercase();
				if matches!(tag.as_str(), "adult" | "mature") {
					return ContentRating::NSFW;
				} else if matches!(tag.as_str(), "ecchi") {
					suggestive = true;
				}
			}
			if suggestive {
				ContentRating::Suggestive
			} else {
				ContentRating::Safe
			}
		} else {
			ContentRating::Unknown
		}
	}

	fn parse_chapter_element(&self, params: &Params, element: Element) -> Option<Chapter> {
		let url_element = element.select_first(&params.chapter_url_selector)?;
		let url = url_element.attr("abs:href")?;
		let title_element = if params.chapter_title_selector == params.chapter_url_selector {
			url_element
		} else {
			element.select_first(&params.chapter_title_selector)?
		};
		let title_text = title_element.text()?;
		let chapter_number = helpers::find_first_f32(&title_text);

		Some(Chapter {
			key: url.strip_prefix_or_self(&params.base_url).into(),
			title: helpers::chapter_title(title_text, chapter_number),
			chapter_number,
			date_uploaded: element
				.select_first(&params.chapter_date_selector)
				.and_then(|el| helpers::element_date(params, &el)),
			locked: helpers::chapter_locked(params, &element),
			url: Some(url),
			thumbnail: if !params.chapter_thumbnail_selector.is_empty() {
				element
					.select_first(&params.chapter_thumbnail_selector)
					.and_then(|el| el.img_attr(params.use_style_images))
			} else {
				None
			},
			..Default::default()
		})
	}

	fn get_page_list(&self, params: &Params, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let url = format!(
			"{}{}{}",
			params.base_url, chapter.key, params.chapter_url_suffix
		);
		let response = self.send_request(params, Request::get(&url)?)?;
		let status = response.status_code();
		let html = response.get_html()?;
		// A locked chapter answers with its password form, under a 403 on some sites.
		if html
			.select_first("form.post-password-form, input[name=mhcl_password]")
			.is_some()
		{
			bail!("This chapter is locked on the website");
		}
		if !(200..300).contains(&status) {
			bail!("HTTP {status}");
		}

		if let Some(content) = html.select_first(".chapter-type-text .reading-content") {
			let text = markdown::text(&content);
			if text.is_empty() {
				bail!("No text found");
			}
			return Ok(vec![Page {
				content: PageContent::text(text),
				..Default::default()
			}]);
		}

		let Some(chapter_protector) = html.select_first(&params.chapter_protector_selector) else {
			// Pages marked `referrerpolicy=origin` take only the site as referer.
			let referer = if html.select_first("img[referrerpolicy=origin]").is_some() {
				format!("{}/", params.base_url)
			} else {
				html.select_first("body")
					.and_then(|body| body.base_uri())
					.unwrap_or(url)
			};
			let mut context = PageContext::new();
			context.insert("Referer".into(), referer);
			let pages: Vec<Page> = html
				.select(&params.page_list_selector)
				.into_iter()
				.flatten()
				.filter_map(|el| {
					if el.tag_name().as_deref() == Some("img") {
						Some(el)
					} else {
						el.select_first("img")
					}
				})
				.map(|img| {
					let url = img
						.img_attr(params.use_style_images)
						.ok_or(error!("A page has no image"))?;
					Ok(Page {
						content: PageContent::url_context(url, context.clone()),
						..Default::default()
					})
				})
				.collect::<Result<_>>()?;
			if pages.is_empty() {
				bail!("No pages found");
			}
			return Ok(pages);
		};

		let chapter_protector_html = chapter_protector
			.attr("src")
			.and_then(|src| {
				src.strip_prefix("data:text/javascript;base64,")
					.and_then(|data| BASE64_STANDARD.decode(data).ok())
			})
			.and_then(|vec| String::from_utf8(vec).ok())
			.unwrap_or_else(|| chapter_protector.html().unwrap_or_default());
		let password = helpers::extract_between(
			&chapter_protector_html,
			&params.chapter_protector_password_prefix,
			"';",
		)
		.ok_or(error!("Failed to extract password"))?;
		let data = helpers::extract_between(
			&chapter_protector_html,
			&params.chapter_protector_data_prefix,
			"';",
		)
		.map(|s| s.replace("\\/", "/"))
		.and_then(|s| serde_json::from_str::<ChapterData>(&s).ok())
		.ok_or(error!("Failed to extract data"))?;

		let salted = b"Salted__";
		let unsalted_cipher_text = BASE64_STANDARD
			.decode(data.ct)
			.map_err(|err| error!("Failed to decode base64: {err}"))?;
		let salt = helpers::decode_hex(&data.s).ok_or(error!("Invalid chapter salt"))?;
		let cipher_text = {
			let mut result =
				Vec::with_capacity(salted.len() + salt.len() + unsalted_cipher_text.len());
			result.extend_from_slice(salted);
			result.extend(salt);
			result.extend(unsalted_cipher_text);
			result
		};

		let raw_img_array = crypto::decrypt_key_iv(&cipher_text, password.as_bytes(), None)
			.ok_or(error!("Failed to decrypt chapter data"))?;
		// result is an array of strings, stored in a string (e.g. "[\"1\", \"2\", \"3\"]") with a bunch of extra backslashes
		let img_array = serde_json::from_slice::<String>(&raw_img_array)
			.and_then(|str| serde_json::from_str::<Vec<String>>(&str))
			.map_err(|_| error!("Failed to parse chapter data"))?;
		if img_array.is_empty() || img_array.iter().any(|url| url.trim().is_empty()) {
			bail!("A page has no image");
		}

		Ok(img_array
			.into_iter()
			.map(|url| Page {
				content: PageContent::url(url),
				..Default::default()
			})
			.collect())
	}

	fn get_manga_list(
		&self,
		params: &Params,
		listing: Listing,
		page: i32,
	) -> Result<MangaPageResult> {
		let Some(index) = helpers::SORTS
			.iter()
			.position(|sort| !sort.is_empty() && *sort == listing.id)
		else {
			bail!("Unknown listing");
		};
		self.get_search_manga_list(
			params,
			None,
			page,
			vec![FilterValue::Sort {
				id: params.order_parameter.clone().into(),
				index: index as i32,
				ascending: false,
			}],
		)
	}

	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		let response = self.send_request(params, Request::get(&params.base_url)?)?;
		let html = helpers::checked(response)?.get_html()?;
		let layout = home::parse(params, &html);
		if layout.components.is_empty() {
			bail!("The home page had no sections");
		}
		Ok(layout)
	}

	fn get_dynamic_filters(&self, params: &Params) -> Result<Vec<Filter>> {
		let request = Request::get(format!("{}{}", params.base_url, params.genre_endpoint))?;
		let html = helpers::checked(self.send_request(params, request)?)?.get_html()?;

		let (options, ids) = html
			.select_first("div.checkbox-group")
			.ok_or(error!("Failed to find div.checkbox-group"))?
			.select("div.checkbox")
			.ok_or(error!("Failed to select div.checkbox"))?
			.filter_map(|el| {
				let option = el.select_first("label")?.text()?;
				let id = el.select_first("input[type=checkbox]")?.attr("value")?;
				let id = id.trim();
				(!option.is_empty() && !id.is_empty())
					.then(|| (option.into(), String::from(id).into()))
			})
			.unzip();

		Ok(vec![
			MultiSelectFilter {
				id: "genre[]".into(),
				title: Some("Genres".into()),
				is_genre: true,
				can_exclude: false,
				uses_tag_style: true,
				options,
				ids: Some(ids),
				..Default::default()
			}
			.into(),
		])
	}

	fn get_image_request(
		&self,
		params: &Params,
		url: String,
		context: Option<PageContext>,
	) -> Result<Request> {
		if let Some(context) = context
			&& let Some(referer) = context.get("Referer")
		{
			return self.modify_request(params, Request::get(url)?.header("Referer", referer));
		}
		self.modify_request(
			params,
			Request::get(url)?.header("Referer", &format!("{}/", params.base_url)),
		)
	}

	fn handle_deep_link(&self, params: &Params, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url.strip_prefix(params.base_url.as_ref()) else {
			return Ok(None);
		};
		let path = path.split(['?', '#']).next().unwrap_or_default();
		let mut segments = path.split('/').filter(|segment| !segment.is_empty());
		let (Some(kind), Some(slug)) = (segments.next(), segments.next()) else {
			return Ok(None);
		};
		if kind != params.source_path {
			return Ok(None);
		}
		// Keys keep the site's own trailing slash, which WordPress links always have.
		let slash = if path.ends_with('/') { "/" } else { "" };
		Ok(Some(match segments.next() {
			Some(chapter) => DeepLinkResult::Chapter {
				manga_key: format!("/{kind}/{slug}{slash}"),
				key: format!("/{kind}/{slug}/{chapter}{slash}"),
			},
			None => DeepLinkResult::Manga {
				key: format!("/{kind}/{slug}{slash}"),
			},
		}))
	}

	fn handle_id_migration(&self, params: &Params, id: String) -> Result<String> {
		// add source path prefix
		let prefix = format!("/{}/", params.source_path);
		let prefixed_id = if id.starts_with(&prefix) {
			// the id is already in the correct format
			id
		} else {
			format!("{prefix}{id}")
		};
		// add trailing slash
		Ok(if prefixed_id.ends_with('/') {
			prefixed_id
		} else {
			format!("{prefixed_id}/")
		})
	}

	fn modify_request(&self, _params: &Params, request: Request) -> Result<Request> {
		Ok(request)
	}

	// Every page request goes through here, so a source can reject a response the site
	// answers in place of the page it asked for.
	fn send_request(&self, params: &Params, request: Request) -> Result<Response> {
		Ok(self.modify_request(params, request)?.send()?)
	}
}
