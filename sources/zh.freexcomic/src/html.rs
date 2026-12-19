use crate::base_url;
use aidoku::{
	Chapter, ContentRating, Manga, MangaPageResult, MangaStatus, Page, PageContent, Result, Viewer,
	alloc::{String, Vec},
	imports::html::{Document, Element},
	prelude::*,
};

pub trait Parser {
	fn manga_list(&self) -> MangaPageResult;
	fn rank(&self, title: &str) -> Result<MangaPageResult>;
	fn update_details(&self, manga: &mut Manga) -> Result<()>;
	fn chapters(&self) -> Result<Vec<Chapter>>;
	fn pages(&self) -> Result<Vec<Page>>;
	fn book_id(&self) -> Option<String>;
}

impl Parser for Document {
	fn manga_list(&self) -> MangaPageResult {
		MangaPageResult {
			entries: manga_items(self.select(".mh-list .mh-item")),
			has_next_page: self.select_first("#nextPage").is_some(),
		}
	}

	// Titled columns per ranking: top card, then rows with hover tips
	fn rank(&self, title: &str) -> Result<MangaPageResult> {
		let Some(column) = self.select(".top-cat > li").and_then(|columns| {
			columns.into_iter().find(|column| {
				column
					.select_first(".title")
					.and_then(|heading| heading.text())
					.is_some_and(|heading| heading == title)
			})
		}) else {
			bail!("Ranking {title} not found");
		};
		Ok(MangaPageResult {
			entries: manga_items(column.select(".mh-item, .mh-item-tip")),
			has_next_page: false,
		})
	}

	fn update_details(&self, manga: &mut Manga) -> Result<()> {
		let Some(info) = self.select_first(".banner_detail_form .info") else {
			bail!("No details found");
		};
		if let Some(title) = info.select_first("h1").and_then(|h1| h1.text()) {
			manga.title = title;
		}
		if let Some(cover) = self
			.select_first(".banner_detail_form .cover img")
			.and_then(|img| img.attr("src"))
		{
			manga.cover = Some(cover);
		}
		manga.authors = info
			.select("p.subtitle")
			.into_iter()
			.flatten()
			.filter_map(|line| line.text())
			.find_map(|line| {
				line.strip_prefix("作者：").map(|authors| {
					authors
						.split('&')
						.map(str::trim)
						.filter(|author| !author.is_empty())
						.map(String::from)
						.collect()
				})
			});
		manga.description = info.select_first("p.content").and_then(|p| p.text());
		manga.status = info
			.select(".tip .block")
			.into_iter()
			.flatten()
			.filter_map(|block| block.text())
			.find_map(|block| {
				Some(match block.strip_prefix("状态：")? {
					"连载中" => MangaStatus::Ongoing,
					"已完结" => MangaStatus::Completed,
					_ => MangaStatus::Unknown,
				})
			})
			.unwrap_or_default();
		manga.tags = info
			.select("a[href*='tag=']")
			.map(|links| links.filter_map(|link| link.text()).collect());
		// Mostly webtoons; 日本/台湾 include strips (unreadable in paged view)
		manga.viewer = Viewer::Webtoon;
		manga.content_rating = ContentRating::NSFW;
		manga.url = Some(format!("{}/book/{}", base_url(), manga.key));
		Ok(())
	}

	fn chapters(&self) -> Result<Vec<Chapter>> {
		let Some(list) = self.select_first("#detail-list-select") else {
			bail!("No chapter list found");
		};
		let base_url = base_url();
		// The site lists the oldest chapter first
		Ok(list
			.select("li a")
			.into_iter()
			.flatten()
			.rev()
			.filter_map(|link| {
				let key = last_path_part(&link.attr("href")?)?;
				let (chapter_number, title) = parse_chapter_title(&link.text()?);
				Some(Chapter {
					url: Some(format!("{base_url}/chapter/{key}")),
					key,
					title,
					chapter_number,
					..Default::default()
				})
			})
			.collect())
	}

	fn pages(&self) -> Result<Vec<Page>> {
		let pages: Vec<Page> = self
			.select(".comicpage img")
			.into_iter()
			.flatten()
			.filter_map(|img| img.attr("data-original").or_else(|| img.attr("src")))
			.filter(|url| !url.is_empty())
			.map(|url| Page {
				content: PageContent::Url(url, None),
				..Default::default()
			})
			.collect();
		if pages.is_empty() {
			bail!("No pages found");
		}
		Ok(pages)
	}

	fn book_id(&self) -> Option<String> {
		self.select_first(".crumbs a.comic-name")
			.and_then(|link| link.attr("href"))
			.and_then(|href| last_path_part(&href))
	}
}

fn manga_items(items: Option<impl IntoIterator<Item = Element>>) -> Vec<Manga> {
	items
		.into_iter()
		.flatten()
		.filter_map(|item| {
			let link = item.select_first(".title a")?;
			let key = last_path_part(&link.attr("href")?)?;
			let title = link.attr("title").or_else(|| link.text())?;
			Some(Manga {
				key,
				title,
				cover: item
					.select_first(".mh-cover")
					.and_then(|cover| cover.attr("style"))
					.and_then(|style| background_url(&style)),
				..Default::default()
			})
		})
		.collect()
}

fn last_path_part(href: &str) -> Option<String> {
	href.trim()
		.rsplit('/')
		.next()
		.filter(|part| !part.is_empty())
		.map(String::from)
}

fn background_url(style: &str) -> Option<String> {
	let start = style.find("url(")? + 4;
	let end = start + style[start..].find(')')?;
	Some(String::from(
		style[start..end].trim_matches(['\'', '"', ' ']),
	))
}

// "第12話-標題" -> (12, "標題")
fn parse_chapter_title(text: &str) -> (Option<f32>, Option<String>) {
	let text = text.trim();
	let parsed = text.strip_prefix('第').and_then(|rest| {
		let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
		let number = rest[..end].parse::<f32>().ok()?;
		let title = rest[end..].strip_prefix(['話', '话', '回', '章'])?;
		Some((
			number,
			title.trim_start_matches(['-', ':', '：', ' ']).trim(),
		))
	});
	match parsed {
		Some((number, title)) => (Some(number), (!title.is_empty()).then(|| title.into())),
		None => (None, (!text.is_empty()).then(|| text.into())),
	}
}

#[cfg(test)]
mod test {
	use super::*;
	use aidoku_test::aidoku_test;

	#[aidoku_test]
	fn parses_chapter_titles() {
		assert_eq!(
			parse_chapter_title("第1話-別再叫我小鬼頭!"),
			(Some(1.0), Some("別再叫我小鬼頭!".into()))
		);
		assert_eq!(parse_chapter_title("第332話"), (Some(332.0), None));
		assert_eq!(parse_chapter_title("後記"), (None, Some("後記".into())));
	}

	#[aidoku_test]
	fn reads_background_url() {
		assert_eq!(
			background_url("background-image: url(https://a.b/cover.jpg)").as_deref(),
			Some("https://a.b/cover.jpg")
		);
	}
}
