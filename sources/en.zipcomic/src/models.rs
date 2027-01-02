use crate::{BASE_URL, request_policy};
use aidoku::{
	HashMap, Manga,
	alloc::{String, Vec, vec},
	prelude::*,
};
use serde::{Deserialize, Serialize};

#[derive(Default, Deserialize, Serialize)]
pub struct BrowserSession {
	pub user_agent: String,
	pub cookies: Vec<BrowserCookie>,
}

#[derive(Deserialize, Serialize)]
pub struct BrowserCookie {
	pub name: String,
	pub value: String,
	pub domain: String,
	pub path: String,
	pub expires: Option<i64>,
	pub secure: bool,
}

impl BrowserCookie {
	pub fn as_ref(&self) -> request_policy::CookieRef<'_> {
		request_policy::CookieRef {
			name: &self.name,
			value: &self.value,
			domain: &self.domain,
			path: &self.path,
			expires: self.expires,
			secure: self.secure,
		}
	}
}

#[derive(Deserialize)]
pub struct Genre {
	pub key: String,
	pub title: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Info {
	pub text: String,
	pub links: Vec<String>,
}

impl Info {
	pub fn creators(self) -> Vec<String> {
		if self.links.is_empty() && !self.text.is_empty() {
			vec![self.text]
		} else {
			self.links
		}
	}
}

#[derive(Deserialize)]
pub struct Card {
	pub key: String,
	pub title: String,
	pub cover: Option<String>,
}

impl From<Card> for Manga {
	fn from(card: Card) -> Self {
		Self {
			url: Some(format!("{BASE_URL}/{}", card.key)),
			key: card.key,
			title: card.title,
			cover: card.cover,
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
pub struct Issue {
	pub key: String,
	pub title: String,
	pub number: Option<f32>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Snapshot {
	pub state: String,
	pub cards: Vec<Card>,
	pub genres: Vec<Genre>,
	pub next: bool,
	pub title: String,
	pub cover: Option<String>,
	pub description: Option<String>,
	pub info: HashMap<String, Info>,
	pub chapters: Vec<Issue>,
	pub images: Vec<String>,
	pub has_details: bool,
	pub has_chapters: bool,
	pub has_reader: bool,
}

pub enum Kind {
	List,
	Series { details: bool, chapters: bool },
	Reader,
}
