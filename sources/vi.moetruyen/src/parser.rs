use aidoku::{
	Chapter, MangaStatus, Result,
	alloc::{String, Vec, borrow::ToOwned, collections::BTreeSet, format, vec},
	helpers::element::ElementHelpers,
	imports::{html::Document, net::Request, std::parse_date_with_options},
};

pub fn non_empty_trimmed(value: Option<String>) -> Option<String> {
	value.and_then(|raw| {
		let trimmed = raw.trim();
		if trimmed.is_empty() {
			None
		} else {
			Some(trimmed.to_owned())
		}
	})
}

pub fn parse_manga_status(raw: Option<String>) -> MangaStatus {
	let normalized = raw.unwrap_or_default().trim().to_lowercase();

	if normalized.contains("còn tiếp") {
		MangaStatus::Ongoing
	} else if normalized.contains("hoàn thành") {
		MangaStatus::Completed
	} else if normalized.contains("tạm dừng") {
		MangaStatus::Hiatus
	} else if normalized.contains("đã hủy") {
		MangaStatus::Cancelled
	} else {
		MangaStatus::Unknown
	}
}

pub fn parse_authors(html: &Document) -> Option<Vec<String>> {
	let lines = html.select("p.manga-detail-meta-line--author")?;
	for line in lines {
		let is_author = line
			.select_first(".manga-detail-meta-label")
			.and_then(|label| label.text())
			.map(|txt| {
				let lower = txt.to_lowercase();
				lower.contains("tác giả") || lower.contains("author")
			})
			.unwrap_or(false);

		if is_author {
			let list: Vec<String> = line
				.select("a.inline-link")?
				.filter_map(|a| a.text())
				.collect();
			if !list.is_empty() {
				return Some(list);
			}
		}
	}
	None
}

pub fn parse_altnative_names(html: &Document) -> String {
	non_empty_trimmed(
		html.select_first("p.manga-detail-meta-line--names .manga-detail-meta-value")
			.and_then(|el| el.text()),
	)
	.unwrap_or_default()
}

pub fn parse_genres(html: &Document) -> Option<Vec<String>> {
	let chips = html.select(".manga-detail-genre-chips a.chip")?;
	let tags: Vec<String> = chips
		.filter_map(|el| non_empty_trimmed(el.text()))
		.collect();
	if tags.is_empty() { None } else { Some(tags) }
}

pub fn parse_description(html: &Document) -> Option<String> {
	non_empty_trimmed(
		html.select_first("[data-description-content]")
			.and_then(|el| el.text_with_newlines()),
	)
	.or_else(|| {
		non_empty_trimmed(
			html.select_first(".manga-description__text")
				.and_then(|el| el.text_with_newlines()),
		)
	})
}

pub fn fetch_chapter_list(first_url: &str, first_document: &Document) -> Result<Vec<Chapter>> {
	let mut chapters = parse_chapter_list(first_document);
	let mut visited_pages = BTreeSet::new();
	visited_pages.insert(first_url.to_owned());

	let mut next_page_url = find_next_chapter_page_url(first_document);
	while let Some(page_url) = next_page_url {
		if !visited_pages.insert(page_url.clone()) {
			break;
		}

		let document = Request::get(&page_url)?
			.header("Accept-Encoding", "identity")
			.header("Referer", first_url)
			.html()?;
		chapters.extend(parse_chapter_list(&document));
		next_page_url = find_next_chapter_page_url(&document);
	}

	Ok(chapters)
}

fn find_next_chapter_page_url(document: &Document) -> Option<String> {
	document
		.select_first(
			"nav[aria-label*='Phân trang chương'] a[aria-label='Trang chương sau']:not(.is-disabled)",
		)
		.and_then(|element| {
			let href = element.attr("href")?;
			if href == "#" {
				None
			} else {
				element.attr("abs:href").filter(|url| !url.is_empty())
			}
		})
}

fn parse_chapter_list(document: &Document) -> Vec<Chapter> {
	document
		.select("ul.chapter-list li.chapter a.chapter-link")
		.map(|elements| {
			elements
				.filter_map(|element| {
					let url = element.attr("abs:href").or_else(|| element.attr("href"))?;

					let number = element
						.select_first(".chapter-num")
						.and_then(|el| el.text())
						.and_then(|text| text.split_whitespace().last().map(ToOwned::to_owned))
						.filter(|number| !number.trim().is_empty())?;

					let chapter_number = number.parse::<f32>().ok();
					let title_name = element
						.select_first(".chapter-title")
						.and_then(|title| title.text());

					// fix not showing title for oneshot
					let title = match (chapter_number, title_name) {
						(None, Some(name)) if !name.is_empty() => {
							Some(format!("Ch.{number} - {name}"))
						}
						(None, _) => Some(format!("Ch.{number}")),
						(Some(_), title) => title,
					};
					let locked = element.select_first(".chapter-lock-icon").is_some();
					let scanlators = element
						.select_first(".chapter-sub-text")
						.and_then(|el| el.text())
						.map(|text| vec![text]);

					let chapter_time = element.select_first(".chapter-time");
					let absolute_date =
						chapter_time
							.and_then(|time| time.attr("title"))
							.and_then(|title| {
								title
									.split_once("Cập nhật")
									.map(|(_, date)| date.trim().to_owned())
							});

					let date_uploaded = absolute_date.as_deref().and_then(|date| {
						parse_date_with_options(date, "dd/MM/yyyy", "vi_VN", "Asia/Ho_Chi_Minh")
					});

					Some(Chapter {
						key: number,
						title,
						chapter_number,
						date_uploaded,
						scanlators,
						url: Some(url),
						locked,
						..Default::default()
					})
				})
				.collect()
		})
		.unwrap_or_default()
}
