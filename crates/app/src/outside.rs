//! Everything a click may start outside the window: pages, folders, choices of files, the clipboard.
//! While the pages are drawn into pictures, nothing gets out: the computer belongs to somebody.

use crate::window;
use gpui::{App, ClipboardItem, PathPromptOptions, SharedString, Window};
use rustudio_core::protocol::{Failure, STARTUP};
use rustudio_system::{shell, user};
use std::path::{Path, PathBuf};

/// True for pictures of the pages.
pub fn is_out_of_reach() -> bool {
    #[cfg(feature = "capture")]
    return crate::capture::is_running();
    #[cfg(not(feature = "capture"))]
    false
}

/// Opens a page or a folder with the program the person uses for it.
pub fn open(target: &str, cx: &mut App) {
    if !is_out_of_reach()
        && let Err(e) = shell::open(target)
    {
        window::say(Failure::from(e).message(), cx);
    }
}

/// Lets the person choose files, then goes on with those. `prompt` is the word of the button.
pub fn choose_files(
    prompt: impl Into<SharedString>,
    multiple: bool,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(Vec<PathBuf>, &mut Window, &mut App) + 'static,
) {
    if is_out_of_reach() {
        return;
    }
    let options =
        PathPromptOptions { files: true, directories: false, multiple, prompt: Some(prompt.into()) };
    let asked = cx.prompt_for_paths(options);
    window
        .spawn(cx, async move |cx| {
            if let Ok(Ok(Some(paths))) = asked.await {
                let _ = cx.update(|window, cx| then(paths, window, cx));
            }
        })
        .detach();
}

/// Lets the person name a new file, then goes on with it.
pub fn name_file(folder: &Path, name: &str, cx: &mut App, then: impl FnOnce(PathBuf, &mut App) + 'static) {
    if is_out_of_reach() {
        return;
    }
    let asked = cx.prompt_for_new_path(folder, Some(name));
    cx.spawn(async move |cx| {
        if let Ok(Ok(Some(path))) = asked.await {
            cx.update(|cx| then(path, cx));
        }
    })
    .detach();
}

pub fn copy(text: String, cx: &App) {
    if !is_out_of_reach() {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}

/// Starts the agent with the session, or stops doing so.
pub fn set_startup(agent: Option<&Path>) -> std::io::Result<()> {
    if is_out_of_reach() { Ok(()) } else { user::set_startup(STARTUP, agent) }
}
