use aidoku::imports::defaults::defaults_get;

pub fn show_locked() -> bool {
	defaults_get::<bool>("showLocked").unwrap_or(false)
}

pub fn show_adult() -> bool {
	defaults_get::<bool>("showAdult").unwrap_or(false)
}
