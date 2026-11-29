//! Files dropped from Explorer onto a terminal (design.md, "Dropped files").
//!
//! The window leaves drag and drop to the page, which the rail needs, so the
//! page sees a dropped file without its path. It hands the files to WebView2
//! with `postMessageWithAdditionalObjects`, and here, as WebView2's host, the
//! paths can be read. They go back to the page as `files-dropped`.

use std::path::PathBuf;

use serde::Serialize;

/// The key of the page's message; its value is the tab (`src/lib/dropped.ts`).
const DROP_KEY: &str = "agentDeckDrop";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FilesDropped {
    pub tab: String,
    pub paths: Vec<PathBuf>,
}

/// The tab a web message names as dropped on, if it is the page's drop message.
fn dropped_on(message: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(message).ok()?;
    let tab = value.get(DROP_KEY)?.as_str()?;
    (!tab.is_empty()).then(|| tab.to_owned())
}

/// Calls `dropped` for every drop the page reports, with the files' paths.
#[cfg(windows)]
pub fn listen<R: tauri::Runtime>(
    window: &tauri::WebviewWindow<R>,
    dropped: impl Fn(FilesDropped) + Send + 'static,
) -> tauri::Result<()> {
    window.with_webview(move |webview| {
        if let Err(error) = unsafe { webview2::attach(webview.controller(), dropped) } {
            eprintln!("dropped files cannot be read: {error}");
        }
    })
}

#[cfg(not(windows))]
pub fn listen<R: tauri::Runtime>(
    _window: &tauri::WebviewWindow<R>,
    _dropped: impl Fn(FilesDropped) + Send + 'static,
) -> tauri::Result<()> {
    Ok(())
}

#[cfg(windows)]
mod webview2 {
    use std::path::PathBuf;

    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Controller, ICoreWebView2File, ICoreWebView2WebMessageReceivedEventArgs,
        ICoreWebView2WebMessageReceivedEventArgs2,
    };
    use webview2_com::{WebMessageReceivedEventHandler, take_pwstr};
    use windows_core::{Interface, PWSTR};

    use super::{FilesDropped, dropped_on};

    pub unsafe fn attach(
        controller: ICoreWebView2Controller,
        dropped: impl Fn(FilesDropped) + 'static,
    ) -> windows_core::Result<()> {
        let mut token = 0;
        unsafe {
            controller.CoreWebView2()?.add_WebMessageReceived(
                // Never fails: WebView2 may stop calling the other handlers,
                // Tauri's among them, after one that fails.
                &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    match read(&args) {
                        Ok(Some(drop)) => dropped(drop),
                        Ok(None) => {}
                        Err(error) => eprintln!("a dropped file's path cannot be read: {error}"),
                    }
                    Ok(())
                })),
                &mut token,
            )
        }
    }

    /// The drop a message reports; None for every other message, such as Tauri's.
    unsafe fn read(
        args: &ICoreWebView2WebMessageReceivedEventArgs,
    ) -> windows_core::Result<Option<FilesDropped>> {
        unsafe {
            // Every message the page sends is a string, Tauri's and the drop's.
            let mut text = PWSTR::null();
            if args.TryGetWebMessageAsString(&mut text).is_err() {
                return Ok(None);
            }
            let Some(tab) = dropped_on(&take_pwstr(text)) else {
                return Ok(None);
            };
            let objects = args
                .cast::<ICoreWebView2WebMessageReceivedEventArgs2>()?
                .AdditionalObjects()?;
            let mut count = 0;
            objects.Count(&mut count)?;
            let mut paths = Vec::new();
            for index in 0..count {
                // Other kinds of object are not files, and have no path.
                let Ok(file) = objects.GetValueAtIndex(index)?.cast::<ICoreWebView2File>() else {
                    continue;
                };
                let mut path = PWSTR::null();
                file.Path(&mut path)?;
                let path = take_pwstr(path);
                if !path.is_empty() {
                    paths.push(PathBuf::from(path));
                }
            }
            Ok(Some(FilesDropped { tab, paths }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_drop_message_names_its_tab() {
        assert_eq!(
            dropped_on(r#"{"agentDeckDrop":"one"}"#),
            Some("one".to_owned())
        );
    }

    #[test]
    fn other_messages_are_not_drops() {
        // Tauri's own messages.
        assert_eq!(dropped_on(r#"{"cmd":"app_load","callback":1}"#), None);
        assert_eq!(dropped_on(r#""{\"agentDeckDrop\":\"one\"}""#), None);
        assert_eq!(dropped_on(r#"{"agentDeckDrop":""}"#), None);
        assert_eq!(dropped_on(r#"{"agentDeckDrop":3}"#), None);
        assert_eq!(dropped_on("not json"), None);
    }
}
