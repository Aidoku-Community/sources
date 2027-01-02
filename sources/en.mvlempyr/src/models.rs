use crate::{
	BASE_URL,
	helpers::{chapter_title, content_rating, cover, name_to_key, paragraphs, status},
};
use aidoku::{
	Chapter, Manga, MangaWithChapter,
	alloc::{String, Vec, vec},
	imports::std::parse_date_with_options,
	prelude::*,
};
use core::mem::take;
use serde::{Deserialize, Deserializer, de::IgnoredAny};

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Novel {
	pub name: String,
	pub slug: String,
	pub novel_code: u32,
	pub author_name: String,
	pub associated_names: String,
	pub genre: Vec<String>,
	pub tags: Vec<String>,
	pub status: String,
	pub language: String,
	#[serde(deserialize_with = "year")]
	pub year: Option<f32>,
	pub total_chapters: u32,
	pub average_review: f32,
	pub total_reviews: u32,
	pub rank: u32,
	pub monthly_rank: u32,
	pub weekly_rank: u32,
}

#[derive(Deserialize)]
pub struct NovelDetails {
	#[serde(flatten)]
	pub novel: Novel,
	synopsis: String,
}

#[derive(Deserialize)]
pub struct Post {
	date_gmt: String,
	pub acf: PostFields,
}

#[derive(Deserialize)]
pub struct PostFields {
	pub novel_code: u32,
	novel_name: String,
	chapter_number: u32,
	ch_name: String,
}

// An unknown year is an empty string.
fn year<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f32>, D::Error> {
	#[derive(Deserialize)]
	#[serde(untagged)]
	enum Year {
		Known(f32),
		Unknown(IgnoredAny),
	}
	Ok(match Year::deserialize(deserializer)? {
		Year::Known(year) => Some(year),
		Year::Unknown(_) => None,
	})
}

impl From<&Novel> for Manga {
	fn from(novel: &Novel) -> Self {
		Manga {
			key: novel.slug.clone(),
			title: novel.name.clone(),
			cover: Some(cover(novel.novel_code)),
			..Default::default()
		}
	}
}

impl From<NovelDetails> for Manga {
	fn from(NovelDetails { novel, synopsis }: NovelDetails) -> Self {
		let mut tags = novel.genre;
		tags.extend(novel.tags);
		tags.sort_unstable();
		tags.dedup();
		Manga {
			cover: Some(cover(novel.novel_code)),
			authors: Some(vec![novel.author_name]),
			description: Some(paragraphs(&synopsis).join("\n\n")),
			url: Some(format!("{BASE_URL}/novel/{}", novel.slug)),
			status: status(&novel.status),
			content_rating: content_rating(&tags),
			tags: Some(tags),
			key: novel.slug,
			title: novel.name,
			..Default::default()
		}
	}
}

impl From<Post> for Chapter {
	fn from(post: Post) -> Self {
		let number = post.acf.chapter_number;
		let key = format!("{}-{number}", post.acf.novel_code);
		Chapter {
			title: chapter_title(&post.acf.ch_name, number),
			chapter_number: Some(number as f32),
			date_uploaded: parse_date_with_options(
				post.date_gmt,
				"yyyy-MM-dd'T'HH:mm:ss",
				"en_US_POSIX",
				"UTC",
			),
			url: Some(format!("{BASE_URL}/chapter/{key}")),
			key,
			..Default::default()
		}
	}
}

impl From<Post> for MangaWithChapter {
	fn from(mut post: Post) -> Self {
		let title = take(&mut post.acf.novel_name);
		MangaWithChapter {
			manga: Manga {
				key: name_to_key(&title),
				title,
				cover: Some(cover(post.acf.novel_code)),
				..Default::default()
			},
			chapter: post.into(),
		}
	}
}
