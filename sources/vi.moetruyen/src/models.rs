use aidoku::alloc::{string::String, vec::Vec};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SealedChannel {
	pub version: String,
	pub public_key: String,
	pub iv: String,
	pub ciphertext: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelKeys {
	pub version: String,
	pub iv: String,
	pub ciphertext: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecryptedChannelKeys {
	pub wrapped_decode_key: Option<String>,
	pub wrapped_content_key: Option<String>,
	pub wrapped_v4_key: Option<String>,
	pub decode_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImgxGrant {
	pub version: Option<i64>,
	pub algorithm: Option<String>,
	pub image_id: Option<String>,
	pub issued_at: Option<i64>,
	pub expires_at: Option<i64>,
	pub nonce: Option<String>,
	pub key_nonce: Option<String>,
	pub signature: Option<String>,
	pub wrapped_decode_key: Option<String>,
	pub wrapped_content_key: Option<String>,
	pub wrapped_v4_key: Option<String>,
	pub decode_key: Option<String>,
	pub channel_keys: Option<ChannelKeys>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImgxPageAccess {
	pub page_index: usize,
	pub storage_key: String,
	pub download_url: String,
	pub width: Option<u32>,
	pub height: Option<u32>,
	pub grant: Option<ImgxGrant>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaderCapability {
	pub reader_instance_id: String,
	pub secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaderMediaEntry {
	pub page_index: usize,
	pub storage_key: String,
	pub download_url: String,
}

#[derive(Debug, Clone)]
pub struct ReaderBootstrapConfig {
	pub request_path: String,
	pub chapter_id: i64,
	pub bootstrap_url: String,
	pub initial_indexes: Vec<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapRequest {
	pub reader_public_key: String,
	pub bootstrap_proof: String,
	pub initial_page_indexes: Vec<usize>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapResponse {
	pub ok: bool,
	pub code: Option<String>,
	pub reader_instance_id: Option<String>,
	pub server_time: Option<i64>,
	pub sealed_capability: Option<SealedChannel>,
	pub sealed_initial_pages: Option<SealedChannel>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageAccessProof {
	pub version: String,
	pub reader_instance_id: String,
	pub issued_at: i64,
	pub sequence: u64,
	pub proof: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageAccessRequest {
	pub page_indexes: Vec<usize>,
	pub page_access_proof: PageAccessProof,
	pub reader_public_key: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageAccessResponse {
	pub ok: bool,
	pub code: Option<String>,
	pub sealed_pages: Option<SealedChannel>,
}
