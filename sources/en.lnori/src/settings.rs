use aidoku::imports::defaults::defaults_get;

pub fn whole_volumes() -> bool {
	defaults_get::<bool>("wholeVolumes").unwrap_or(false)
}
