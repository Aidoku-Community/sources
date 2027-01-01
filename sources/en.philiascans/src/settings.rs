use aidoku::imports::defaults::defaults_get;

pub fn hide_locked() -> bool {
	defaults_get::<bool>("hideLocked").unwrap_or(true)
}

pub fn hide_watermark() -> bool {
	defaults_get::<bool>("hideWatermark").unwrap_or(false)
}
