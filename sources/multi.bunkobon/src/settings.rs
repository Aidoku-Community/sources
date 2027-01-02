use aidoku::{
	alloc::{String, Vec, vec},
	imports::defaults::defaults_get,
};

// Official English, unofficial English ("ut") and Japanese
pub fn categories() -> Vec<String> {
	let languages =
		defaults_get::<Vec<String>>("languages").unwrap_or_else(|| vec!["en".into(), "ja".into()]);
	let has = |language: &str| languages.iter().any(|code| code == language);
	let mut categories = if has("en") {
		defaults_get::<Vec<String>>("translations")
			.unwrap_or_else(|| vec!["en".into(), "ut".into()])
	} else {
		Vec::new()
	};
	if has("ja") {
		categories.push("jp".into());
	}
	categories
}

pub fn show_mature() -> bool {
	defaults_get::<bool>("showMature").unwrap_or(false)
}

pub fn label_editions() -> bool {
	defaults_get::<bool>("labelEditions").unwrap_or(true)
}

pub fn show_illustrations() -> bool {
	defaults_get::<bool>("showIllustrations").unwrap_or(true)
}

pub fn whole_volumes() -> bool {
	defaults_get::<bool>("wholeVolumes").unwrap_or(false)
}
