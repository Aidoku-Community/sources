use crate::{
	helpers::fetch,
	markdown,
	models::{ComicPage, Reader},
};
use aidoku::{
	Page, PageContent, PageContext, Result,
	alloc::{Vec, string::ToString, vec},
	canvas::Rect,
	imports::{
		canvas::{Canvas, ImageRef},
		html::Html,
	},
	prelude::*,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};

#[derive(Debug, PartialEq)]
pub struct Tiles {
	pub columns: u32,
	pub rows: u32,
	pub seed: u32,
}

// Mulberry32
fn random(state: &mut u32) -> u32 {
	*state = state.wrapping_add(0x6d2b79f5);
	let mut value = (*state ^ (*state >> 15)).wrapping_mul(1 | *state);
	value ^= value.wrapping_add((value ^ (value >> 7)).wrapping_mul(61 | value));
	value ^ (value >> 14)
}

impl Tiles {
	// Seven bytes, masked with the chapter's key and the page's index
	pub fn from_token(token: &str, page_key: &str, index: usize) -> Option<Self> {
		let mut bytes: [u8; 7] = URL_SAFE_NO_PAD.decode(token).ok()?.try_into().ok()?;
		let mut state = format!("{page_key}:{index}")
			.bytes()
			.fold(0x811c9dc5, |hash: u32, byte| {
				(hash ^ u32::from(byte)).wrapping_mul(0x1000193)
			});
		for byte in &mut bytes {
			*byte ^= random(&mut state) as u8;
		}
		let [version, columns, rows, seed @ ..] = bytes;
		(version == 1 && columns > 0 && rows > 0).then(|| Self {
			columns: columns.into(),
			rows: rows.into(),
			seed: u32::from_be_bytes(seed),
		})
	}

	pub fn from_context(context: &PageContext) -> Option<Self> {
		let number = |key: &str| context.get(key)?.parse().ok();
		Some(Self {
			columns: number("columns")?,
			rows: number("rows")?,
			seed: number("seed")?,
		})
	}

	pub fn into_context(self) -> PageContext {
		[
			("columns", self.columns),
			("rows", self.rows),
			("seed", self.seed),
		]
		.into_iter()
		.map(|(key, value)| (key.into(), value.to_string()))
		.collect()
	}

	// Where each tile is in the picture
	pub fn order(&self) -> Vec<u32> {
		let mut order: Vec<u32> = (0..self.columns * self.rows).collect();
		let mut state = self.seed;
		for index in (1..order.len()).rev() {
			let target = (u64::from(random(&mut state)) * (index as u64 + 1)) >> 32;
			order.swap(index, target as usize);
		}
		order
	}

	pub fn unscramble(&self, image: &ImageRef) -> ImageRef {
		let (width, height) = (image.width(), image.height());
		// Tiles are whole JPEG blocks, and the edges stay in place
		let tile_width = (width as u32 / (self.columns * 16) * 16) as f32;
		let tile_height = (height as u32 / (self.rows * 16) * 16) as f32;
		let page = Rect::new(0.0, 0.0, width, height);
		// On iOS copy_image decodes a downloaded image on every call
		let mut bitmap = Canvas::new(width, height);
		bitmap.draw_image(image, page);
		let image = bitmap.get_image();
		if tile_width == 0.0 || tile_height == 0.0 {
			return image;
		}
		let mut canvas = Canvas::new(width, height);
		canvas.draw_image(&image, page);
		let place = |tile: u32| {
			Rect::new(
				(tile % self.columns) as f32 * tile_width,
				(tile / self.columns) as f32 * tile_height,
				tile_width,
				tile_height,
			)
		};
		for (tile, source) in self.order().into_iter().enumerate() {
			canvas.copy_image(&image, place(source), place(tile as u32));
		}
		canvas.get_image()
	}
}

pub fn pages(series: &str, chapter: &str) -> Result<Vec<Page>> {
	let reader: Reader = fetch(&format!("/chapter/{series}/{chapter}"))?;
	if reader.paywall {
		bail!("This chapter is locked on We Tried TLs");
	}
	if !reader.pages.is_empty() {
		let page_key = reader.page_key.unwrap_or_default();
		return Ok(reader
			.pages
			.into_iter()
			.enumerate()
			.map(|(index, ComicPage { src, token })| Page {
				content: match token.and_then(|token| Tiles::from_token(&token, &page_key, index)) {
					Some(tiles) => PageContent::url_context(src, tiles.into_context()),
					None => PageContent::url(src),
				},
				..Default::default()
			})
			.collect());
	}
	let text = reader
		.chapter
		.chapter_content
		.and_then(|html| Html::parse(html).ok()?.select_first("body"))
		.map(|body| markdown::parse(&body))
		.unwrap_or_default();
	if text.is_empty() {
		bail!("We Tried TLs has nothing to show for this chapter");
	}
	// The text reader needs a single text page
	Ok(vec![Page {
		content: PageContent::text(text),
		..Default::default()
	}])
}
