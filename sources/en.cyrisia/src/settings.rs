use aidoku::{alloc::String, imports::defaults::defaults_get};

pub fn show_mature() -> bool {
	defaults_get::<bool>("showMature").unwrap_or(false)
}

pub fn hide_mtl() -> bool {
	defaults_get::<bool>("hideMtl").unwrap_or(false)
}

pub fn label_novels() -> bool {
	defaults_get::<bool>("labelNovels").unwrap_or(true)
}

pub fn show_illustrations() -> bool {
	defaults_get::<bool>("showIllustrations").unwrap_or(true)
}

pub fn whole_volumes() -> bool {
	defaults_get::<bool>("wholeVolumes").unwrap_or(false)
}

pub fn is_logged_in() -> bool {
	defaults_get::<String>("login.username").is_some()
}
