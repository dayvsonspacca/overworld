//! What the user sends to the agent.

use std::path::{Path, PathBuf};

use agent_client_protocol::v1::schema::{ContentBlock, ImageContent, TextContent};
use anyhow::{Context, Result, bail};
use base64::Engine;

use crate::Adapter;

#[derive(Clone, Debug, Default)]
pub struct Prompt {
    pub text: String,
    pub images: Vec<PathBuf>,
    /// One of the briefing, to use on `text`.
    pub skill: Option<String>,
}

pub(crate) fn content(prompt: Prompt, adapter: &dyn Adapter) -> Result<Vec<ContentBlock>> {
    let text = match &prompt.skill {
        Some(skill) => format!("{} {}", adapter.skill_call(skill), prompt.text).trim_end().to_owned(),
        None => prompt.text,
    };
    let mut content = Vec::new();
    for path in &prompt.images {
        content.push(ContentBlock::Image(image(path)?));
    }
    if !text.is_empty() || content.is_empty() {
        content.push(ContentBlock::Text(TextContent::new(text)));
    }
    Ok(content)
}

fn image(path: &Path) -> Result<ImageContent> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Could not read the image {}", path.display()))?;
    // The content tells better than the name.
    let kind = match bytes.as_slice() {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xFF, 0xD8, 0xFF, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => "image/webp",
        _ => bail!("{} is not a PNG, JPEG, GIF or WebP image.", path.display()),
    };
    Ok(ImageContent::new(
        base64::engine::general_purpose::STANDARD.encode(bytes),
        kind,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_images_by_content() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("foto.txt");
        std::fs::write(&path, b"\x89PNG\r\n").unwrap();
        assert_eq!(image(&path).unwrap().mime_type, "image/png");
        std::fs::write(&path, b"texto").unwrap();
        assert!(
            image(&path)
                .unwrap_err()
                .to_string()
                .contains("is not a PNG")
        );
    }
}
