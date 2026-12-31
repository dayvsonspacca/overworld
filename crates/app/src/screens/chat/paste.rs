//! Pasting images into the message, copied as files or as pixels.

use overworld_core::model::ThreadId;
use rune::ClipboardContent;

use super::composer;
use crate::state::State;

/// Attaches the images of a paste. False leaves the paste to the field, as text.
pub fn take(s: &mut State, thread: ThreadId, content: &ClipboardContent) -> bool {
    if content.files().iter().any(|p| composer::is_image(p)) {
        composer::attach(s, thread, content.files());
        return true;
    }
    let Some(image) = content.image().filter(|_| !has_words(content.text())) else { return false };
    let Some(pastes) = &mut s.desktop.pastes else {
        s.error = Some("Could not paste the image: there is no folder to keep it in.".into());
        return true;
    };
    match pastes.save(image.png()) {
        Ok(path) => composer::attach(s, thread, &[path]),
        Err(error) => s.error = Some(format!("Could not paste the image: {error}")),
    }
    true
}

/// Office programs copy text with a picture of it, and there the text is what matters. Browsers
/// copy an image with its address, and there it is the image.
fn has_words(text: &str) -> bool {
    let text = text.trim();
    let address = !text.contains(char::is_whitespace) && (text.contains("://") || text.starts_with("data:"));
    !text.is_empty() && !address
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use rune::{ClipboardImage, Env, Runtime};

    use super::*;
    use crate::demo;
    use crate::desktop::pastes;
    use crate::screens::shell;
    use crate::theme::theme;

    fn image() -> ClipboardImage {
        ClipboardImage::from_rgba(1, 1, &[255, 0, 0, 255]).unwrap()
    }

    /// Pastes `content` in the message of the open thread, as the keyboard would.
    fn paste(s: State, content: ClipboardContent) -> (State, ThreadId) {
        let view = |s: &State, cx: &mut rune::Cx<State>| {
            let mut layer = Vec::new();
            let body = shell::view(s, theme(true), cx, &mut layer);
            rune_kit::root(body, layer)
        };
        let clipboard = rune::clipboard::memory();
        clipboard.set_content(content);
        let mut rt = Runtime::new(s, view, (1280.0, 800.0), Env::new(true, 1.0));
        rt.use_clipboard(&clipboard);
        for _ in 0..3 {
            rt.frame(0.5);
        }
        rt.update(|_, tx| tx.request_paste());
        for _ in 0..3 {
            rt.frame(0.5);
        }
        let thread = rt.state.current().unwrap().id;
        (rt.state, thread)
    }

    fn opened(folder: &tempfile::TempDir) -> State {
        let mut s = demo::state();
        s.desktop.pastes = Some(pastes::tests::pastes(folder));
        let thread = demo::thread_named(&s, "Login screen").unwrap();
        s.open_thread(thread);
        s.pump();
        s
    }

    #[test]
    fn copied_pixels_become_attached_files() {
        let folder = tempfile::tempdir().unwrap();
        let mut s = opened(&folder);
        for text in ["", "https://example.com/cat.png"] {
            s = paste(s, ClipboardContent::new(text).with_image(image())).0;
        }
        let draft = &s.chat.drafts[&s.current().unwrap().id];
        assert_eq!(draft.edit.text, "");
        assert_eq!(draft.images.len(), 2, "the same image twice is two pastes");
        for path in &draft.images {
            assert_eq!(std::fs::read(path).unwrap(), image().png());
        }
    }

    #[test]
    fn text_copied_with_its_picture_stays_text() {
        let folder = tempfile::tempdir().unwrap();
        let (s, thread) = paste(opened(&folder), ClipboardContent::new("Total 42").with_image(image()));
        let draft = &s.chat.drafts[&thread];
        assert_eq!(draft.edit.text, "Total 42");
        assert!(draft.images.is_empty());
    }

    #[test]
    fn an_image_that_cannot_be_kept_says_so() {
        let folder = tempfile::tempdir().unwrap();
        let s = opened(&folder);
        std::fs::write(folder.path().join("pasted"), "in the way").unwrap();
        let (s, thread) = paste(s, ClipboardContent::new("").with_image(image()));
        assert!(s.error.unwrap().starts_with("Could not paste the image: "));
        assert!(s.chat.drafts[&thread].images.is_empty());
    }
}
