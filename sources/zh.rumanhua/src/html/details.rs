use crate::json::ChapterItem;
use crate::net::{chapter_url, extract_chapter_number, manga_url, parse_path};
use aidoku::{
	Chapter, Manga, MangaStatus, Result,
	alloc::{String, Vec, string::ToString},
	imports::html::Document,
};

pub trait RumanhuaDetailsHtml {
	fn update_details(&self, manga: &mut Manga) -> Result<()>;
	fn get_listed_chapters(&self, manga_key: &str) -> Vec<(String, String)>;
}

fn split_label(text: &str) -> Option<(String, &str)> {
	let (label, value) = text.split_once('：')?;
	let label = label
		.chars()
		.filter(|c| !c.is_whitespace())
		.collect::<String>();
	Some((label, value.trim()))
}

impl RumanhuaDetailsHtml for Document {
	fn update_details(&self, manga: &mut Manga) -> Result<()> {
		let cover = self.select_first(".comicInfo .mhcover img");
		if let Some(title) = self
			.select_first(".comicInfo h1.name_mh")
			.and_then(|h| h.text())
			.or_else(|| cover.as_ref().and_then(|img| img.attr("title")))
			.filter(|t| !t.is_empty())
		{
			manga.title = title;
		}
		if let Some(src) = cover
			.and_then(|img| img.attr("data-src").or_else(|| img.attr("src")))
			.filter(|s| !s.is_empty() && !s.contains("/static/images/"))
		{
			manga.cover = Some(src);
		}

		manga.description = self
			.select_first(".comicInfo p.content")
			.and_then(|p| p.text())
			.filter(|d| !d.is_empty());

		let mut status = MangaStatus::Unknown;
		if let Some(spans) = self.select(".comicInfo .detinfo p span") {
			for span in spans {
				let Some(text) = span.text() else { continue };
				let Some((label, value)) = split_label(&text) else {
					continue;
				};
				match label.as_str() {
					"作者" if !value.is_empty() => {
						manga.authors = Some(aidoku::alloc::vec![value.to_string()]);
					}
					"标签" => {
						let tags: Vec<String> =
							value.split_whitespace().map(ToString::to_string).collect();
						if !tags.is_empty() {
							manga.tags = Some(tags);
						}
					}
					"状态" => {
						status = if value.contains("完结") {
							MangaStatus::Completed
						} else if value.contains("连载") {
							MangaStatus::Ongoing
						} else {
							MangaStatus::Unknown
						};
					}
					_ => {}
				}
			}
		}
		manga.status = status;
		manga.url = Some(manga_url(&manga.key));
		Ok(())
	}

	fn get_listed_chapters(&self, manga_key: &str) -> Vec<(String, String)> {
		self.select(".chapterlistload ul a")
			.map(|links| {
				links
					.filter_map(|a| {
						let (m, chapter_key) = parse_path(&a.attr("href")?)?;
						if m != manga_key {
							return None;
						}
						Some((chapter_key?, a.text().unwrap_or_default()))
					})
					.collect()
			})
			.unwrap_or_default()
	}
}

pub fn build_chapters(
	manga_key: &str,
	listed: Vec<(String, String)>,
	more: Vec<ChapterItem>,
) -> Vec<Chapter> {
	let mut entries: Vec<(String, String)> = Vec::with_capacity(listed.len() + more.len());
	for (key, title) in listed
		.into_iter()
		.chain(more.into_iter().map(|c| (c.chapterid, c.chaptername)))
	{
		if !key.is_empty() && !entries.iter().any(|(k, _)| *k == key) {
			entries.push((key, title));
		}
	}

	let total = entries.len();
	entries
		.into_iter()
		.enumerate()
		.map(|(index, (key, title))| {
			let title = title.trim().to_string();
			let chapter_number = extract_chapter_number(&title).unwrap_or((total - index) as f32);
			// Many names are numbers (01, 128), don't repeat it as a title
			let is_bare_number = title.chars().all(|c| c.is_ascii_digit() || c == '.');
			Chapter {
				url: Some(chapter_url(manga_key, &key)),
				key,
				title: (!is_bare_number).then_some(title),
				chapter_number: Some(chapter_number),
				..Default::default()
			}
		})
		.collect()
}
