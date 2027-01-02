use crate::helpers::{BASE_URL, flight, parse};
use aidoku::{
	Page, PageContent, Result,
	alloc::{String, Vec, string::ToString},
	imports::net::{HttpMethod, Request},
	prelude::*,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::Sha256;

#[derive(Deserialize)]
struct Envelope<T> {
	data: T,
}

// The site hands each reader its own signing key.
#[derive(Deserialize)]
struct Guard {
	kid: String,
	key: String,
	now: i64,
}

#[derive(Deserialize)]
struct Token {
	token: String,
}

#[derive(Deserialize)]
pub struct ChapterImages {
	images: Vec<Image>,
	pack: Option<Pack>,
}

#[derive(Deserialize)]
struct Image {
	image_url: Option<String>,
}

// Newer chapters are files of back-to-back images.
#[derive(Deserialize)]
struct Pack {
	urls: Vec<String>,
	index: PackIndex,
}

#[derive(Deserialize)]
struct PackIndex {
	// Bytes, width and height of each page
	p: Vec<(u64, u32, u32)>,
	// Pages in each file
	s: Vec<usize>,
}

impl Guard {
	fn sign(&self, method: &str, path: &str) -> Result<String> {
		let key = URL_SAFE_NO_PAD
			.decode(self.key.trim_end_matches('='))
			.map_err(|_| error!("ReiManga sent an unknown reader key"))?;
		let mut mac =
			<Hmac<Sha256> as Mac>::new_from_slice(&key).expect("hmac accepts any key length");
		mac.update(format!("v1\n{method}\n{path}\n{}\n-", self.now).as_bytes());
		let signature = URL_SAFE_NO_PAD.encode(&mac.finalize().into_bytes()[..16]);
		Ok(format!("v1.{}.{}.-.{signature}", self.kid, self.now))
	}
}

impl ChapterImages {
	pub fn into_urls(self) -> Result<Vec<String>> {
		let urls: Vec<String> = match self.pack {
			Some(pack) => {
				let mut pages = pack.index.p.into_iter();
				let mut urls = Vec::new();
				for (url, count) in pack.urls.iter().zip(pack.index.s) {
					let mut start = 0;
					for (size, ..) in pages.by_ref().take(count) {
						urls.push(format!("{url}#bytes={start}-{}", start + size - 1));
						start += size;
					}
				}
				urls
			}
			None => self
				.images
				.into_iter()
				.map(|image| image.image_url)
				.collect::<Option<_>>()
				.ok_or_else(|| error!("This chapter has missing pages"))?,
		};
		if urls.is_empty() {
			bail!("This chapter has no pages");
		}
		Ok(urls)
	}
}

fn post<T: DeserializeOwned>(
	path: &str,
	body: &Value,
	referer: &str,
	signature: Option<&str>,
) -> Result<T> {
	let mut request = Request::new(format!("{BASE_URL}{path}"), HttpMethod::Post)?
		.header("Content-Type", "application/json")
		.header("Origin", BASE_URL)
		.header("Referer", referer)
		.body(body.to_string());
	if let Some(signature) = signature {
		request.set_header("X-Reader-Sig", signature);
	}
	Ok(parse::<Envelope<T>>(request.send()?)?.data)
}

pub fn page_list(manga_key: &str, chapter_key: &str) -> Result<Vec<Page>> {
	let path = format!("/manga/{manga_key}/{chapter_key}");
	let referer = format!("{BASE_URL}{path}");
	let page = flight(&path)?;
	let nonce = page
		.split_once(r#""readerNonce":""#)
		.and_then(|(_, rest)| rest.split_once('"'))
		.map(|(nonce, _)| nonce)
		.ok_or_else(|| error!("This chapter is no longer on ReiManga"))?;
	let manga_id = manga_key.rsplit('-').next();

	let guard: Guard = post(
		"/api/reader/guard",
		&json!({ "nonce": nonce, "mangaId": manga_id }),
		&referer,
		None,
	)?;
	let token_path = "/api/reader/chapter-token";
	let Token { token } = post(
		token_path,
		&json!({ "chapterId": chapter_key, "nonce": nonce, "mangaId": manga_id }),
		&referer,
		Some(&guard.sign("POST", token_path)?),
	)?;
	let images_path = format!("/api/chapters/{chapter_key}/images");
	let images: ChapterImages = parse(
		Request::get(format!("{BASE_URL}{images_path}"))?
			.header("Referer", &referer)
			.header("X-Chapter-Token", &token)
			.header("X-Reader-Sig", &guard.sign("GET", &images_path)?)
			.send()?,
	)?;
	Ok(images
		.into_urls()?
		.into_iter()
		.map(|url| Page {
			content: PageContent::url(url),
			..Default::default()
		})
		.collect())
}
