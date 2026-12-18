use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, Listing, Result, alloc::Vec, prelude::*,
};

use crate::helpers::{
	api_post, fetch_json, get_adult_mode, get_blocked_tags, get_img_base, is_tag_blocked,
};
use crate::models::HomeResp;
use crate::{NoyAcg, auth};

impl Home for NoyAcg {
	fn get_home(&self) -> Result<HomeLayout> {
		auth::try_daily_signin();
		let home: HomeResp =
			fetch_json(|| api_post("/api/home", "v=3&stream_all=1", get_adult_mode()))?;

		let has_raw_data = !home.tags.is_empty()
			|| !home.read_day.is_empty()
			|| !home.fav_day.is_empty()
			|| !home.proportion.is_empty()
			|| !home.fs.is_empty();

		let img_base = get_img_base();
		let blocked = get_blocked_tags();
		let mut components = Vec::new();
		let tags: Vec<_> = home
			.tags
			.into_iter()
			.filter(|tag| !is_tag_blocked(tag, &blocked))
			.map(Into::into)
			.collect();
		if !tags.is_empty() {
			components.push(HomeComponent {
				title: Some("標籤推薦".into()),
				value: HomeComponentValue::Filters(tags),
				..Default::default()
			});
		}
		for (title, entries, listing_id) in [
			("今日閱讀榜", home.read_day, Some("read:day")),
			("今日收藏榜", home.fav_day, Some("fav:day")),
			("高質榜", home.proportion, Some("proportion")),
			("收藏推薦", home.fs, None),
		] {
			let entries: Vec<_> = entries
				.into_iter()
				.filter(|m| !m.is_blocked(&blocked))
				.map(|m| m.into_home_link(&img_base))
				.collect();
			if entries.is_empty() {
				continue;
			}
			components.push(HomeComponent {
				title: Some(title.into()),
				value: HomeComponentValue::Scroller {
					entries,
					listing: listing_id.map(|id| Listing {
						id: id.into(),
						name: title.into(),
						..Default::default()
					}),
				},
				..Default::default()
			});
		}

		if components.is_empty() {
			if has_raw_data {
				bail!("所有首頁內容皆已被封鎖標籤過濾");
			}
			bail!("無法取得資料，請嘗試切換分流伺服器");
		}
		Ok(HomeLayout { components })
	}
}
