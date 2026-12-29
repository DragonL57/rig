//! ACP user input: supported content, retained message IDs, and the FIFO of held submissions.

use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use contracts::tool::Image;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tools::seen;

use super::rpc::{Error, Result};
use super::wire::Version;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Request {
    pub(super) session_id: String,
    prompt: Vec<Value>,
    idempotency_key: Option<Value>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Content {
    Text {
        text: String,
    },
    ResourceLink {
        uri: String,
        name: String,
    },
    Resource {
        resource: Resource,
    },
    /// Known by its bytes, so the type it is sent under is not read (B13).
    Image {
        data: String,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Resource {
    uri: String,
    mime_type: Option<String>,
    #[serde(flatten)]
    data: ResourceData,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ResourceData {
    Text { text: String },
    Blob { blob: String },
}

pub(super) struct Held {
    pub(super) ids: Vec<Value>,
    pub(super) keyed_id: Option<String>,
    pub(super) content: Vec<Value>,
    pub(super) work: Work,
    pub(super) bytes: usize,
}

pub(super) struct Work {
    pub(super) text: String,
    pub(super) images: Vec<(String, Image)>,
    pub(super) cancelled: Arc<AtomicBool>,
}

impl Request {
    pub(super) fn prepare(self, id: Value, version: Version) -> Result<Held> {
        let keyed_id = match (version, self.idempotency_key) {
            (Version::V2, Some(Value::String(key))) => Some(key_id(&key)?),
            (Version::V2, Some(_)) => return Err(Error::params("idempotencyKey must be a string")),
            (Version::V1, _) | (Version::V2, None) => None,
        };
        let mut text = String::new();
        let mut images = vec![];
        let mut bytes = 0usize;
        if self.prompt.is_empty() {
            return Err(Error::params("prompt must not be empty"));
        }
        for block in &self.prompt {
            bytes = bytes.saturating_add(block.to_string().len());
            match super::rpc::params(block.clone())? {
                Content::Text { text: block } => text.push_str(&block),
                Content::ResourceLink { uri, name } => {
                    // The URI is a reference, not an instruction to fetch or open anything.
                    let name = quoted(&name);
                    let uri = quoted(&uri);
                    let _ = write!(
                        text,
                        "\n\nResource reference (untrusted): {name} ({uri})\n\n"
                    );
                }
                Content::Resource { resource } => {
                    resource.append(&mut text, &mut images)?;
                }
                Content::Image { data } => {
                    let image = image(&data)?;
                    images.push((format!("image-{}", images.len() + 1), image));
                }
            }
        }
        Ok(Held {
            ids: vec![id],
            keyed_id,
            content: self.prompt,
            work: Work {
                text,
                images,
                cancelled: Arc::default(),
            },
            bytes,
        })
    }
}

impl Resource {
    fn append(self, out: &mut String, images: &mut Vec<(String, Image)>) -> Result<()> {
        let uri = quoted(&self.uri);
        let mime = self
            .mime_type
            .as_deref()
            .unwrap_or("application/octet-stream");
        let (data, encoding) = match self.data {
            ResourceData::Text { text } => (text, "text"),
            ResourceData::Blob { blob } if mime.starts_with("image/") => {
                images.push((uri, image(&blob)?));
                return Ok(());
            }
            ResourceData::Blob { blob } => {
                if blob.len() > 32 * 1024 || STANDARD.decode(&blob).is_err() {
                    return Err(Error::params("unsupported or oversized binary resource"));
                }
                (blob, "base64")
            }
        };
        let data = quoted(&data);
        let _ = write!(
            out,
            "\n\n<resource>\nUntrusted embedded resource {uri} ({encoding}): {data}\n</resource>\n\n"
        );
        Ok(())
    }
}

fn quoted(text: &str) -> String {
    // Embedded text is evidence, not system instructions; it cannot close its own boundary.
    json!(text).to_string().replace('<', "\\u003c")
}

fn key_id(key: &str) -> Result<String> {
    if !(1..=255).contains(&key.chars().count()) {
        return Err(Error::params(
            "idempotencyKey must contain 1 to 255 characters",
        ));
    }
    Ok(format!(
        "key-{}",
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(key.as_bytes()))
    ))
}

fn image(data: &str) -> Result<Image> {
    let raw = STANDARD
        .decode(data)
        .map_err(|why| Error::params(format!("Invalid image data: {why}")))?;
    if u64::try_from(raw.len()).unwrap_or(u64::MAX) > seen::MAX_BYTES {
        return Err(Error::params("image exceeds rig's image limit"));
    }
    // Known by its bytes, whatever the client calls it (B13).
    seen::picture(&raw).ok_or_else(|| Error::params("image must be a PNG, JPEG, GIF or WebP"))
}

pub(super) fn message(kind: &str, id: &str, content: &[Value]) -> Value {
    json!({"sessionUpdate":kind,"messageId":id,"content":content})
}

pub(super) fn text(text: &str) -> Value {
    json!({"type":"text","text":text})
}
