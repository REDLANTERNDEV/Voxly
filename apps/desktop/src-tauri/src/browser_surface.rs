//! What WebView2 offers as a browser rather than as Voxly: its own shortcuts
//! (Ctrl+J opens a downloads pane, F5 drops a call) and page menu items.
use tauri::WebviewWindow;

/// Unlocalized WebView2 names of items that act on the page as a document.
/// Microsoft publishes no full list, so an unknown item stays.
#[cfg(any(windows, test))]
const BROWSER_ITEMS: [&str; 16] = [
    "back",
    "forward",
    "reload",
    "print",
    "saveAs",
    "saveImageAs",
    "saveLinkAs",
    "saveMediaAs",
    "saveVideoAs",
    "saveAudioAs",
    "share",
    "webCapture",
    "webSelect",
    "createQrCode",
    "viewPageSource",
    "inspectElement",
];

#[cfg(any(windows, test))]
struct MenuEntry {
    name: String,
    separator: bool,
}

/// Which entries to take out, last first so that earlier indexes stay valid.
/// `None` means nothing worth showing would remain.
#[cfg(any(windows, test))]
fn removals(entries: &[MenuEntry]) -> Option<Vec<u32>> {
    let mut removed = Vec::new();
    let mut waiting_separator = None;
    let mut any_kept = false;
    for (index, entry) in entries.iter().enumerate() {
        let index = index as u32;
        if entry.separator {
            // Only the last separator between two kept items survives.
            removed.extend(waiting_separator.replace(index));
        } else if BROWSER_ITEMS.contains(&entry.name.as_str()) {
            removed.push(index);
        } else {
            if !any_kept {
                removed.extend(waiting_separator);
            }
            waiting_separator = None;
            any_kept = true;
        }
    }
    removed.extend(waiting_separator);
    removed.sort_unstable_by(|a, b| b.cmp(a));
    any_kept.then_some(removed)
}

/// What was right-clicked. Every menu item on an empty page is about the
/// document itself, so there is nothing to offer there.
#[cfg(any(windows, test))]
struct Target {
    page: bool,
    editable: bool,
    selection: bool,
    link: bool,
}

#[cfg(any(windows, test))]
fn offers_menu(target: &Target) -> bool {
    !target.page || target.editable || target.selection || target.link
}

/// Best effort: a WebView2 runtime without one of these APIs keeps its default.
pub fn apply(window: &WebviewWindow) {
    #[cfg(windows)]
    if window
        .with_webview(|webview| {
            let controller = webview.controller();
            // Each part stands alone, so one missing API leaves the other working.
            for (part, result) in [
                ("shortcuts", unsafe { disable_shortcuts(&controller) }),
                ("menu", unsafe { trim_menu(&controller) }),
            ] {
                if let Err(error) = result {
                    eprintln!("Could not turn off browser {part}: {error}");
                }
            }
        })
        .is_err()
    {
        eprintln!("Could not reach the webview to turn off browser features");
    }
    #[cfg(not(windows))]
    let _ = window;
}

#[cfg(windows)]
unsafe fn disable_shortcuts(
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
) -> windows::core::Result<()> {
    use webview2_com::{
        AcceleratorKeyPressedEventHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2AcceleratorKeyPressedEventArgs2, ICoreWebView2Settings3,
        },
    };
    use windows::core::Interface;

    // The setting may only take effect from the next navigation, and the first
    // one has already started. The event covers the document that is loading.
    // The key is not marked handled: the page still receives it, which
    // recording a shortcut and in-app back and forward depend on.
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(|_, args| {
        if let Some(args) = args.and_then(|args| {
            args.cast::<ICoreWebView2AcceleratorKeyPressedEventArgs2>()
                .ok()
        }) {
            args.SetIsBrowserAcceleratorKeyEnabled(false)?;
        }
        Ok(())
    }));
    let mut token = 0;
    controller.add_AcceleratorKeyPressed(&handler, &mut token)?;
    controller
        .CoreWebView2()?
        .Settings()?
        .cast::<ICoreWebView2Settings3>()?
        .SetAreBrowserAcceleratorKeysEnabled(false)
}

#[cfg(windows)]
unsafe fn trim_menu(
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
) -> windows::core::Result<()> {
    use webview2_com::{
        take_pwstr, ContextMenuRequestedEventHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_11, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE,
        },
    };
    use windows::core::{Interface, BOOL, PWSTR};

    let handler = ContextMenuRequestedEventHandler::create(Box::new(|_, args| {
        let Some(args) = args else { return Ok(()) };
        let target = args.ContextMenuTarget()?;
        let mut kind = Default::default();
        target.Kind(&mut kind)?;
        let (mut editable, mut selection, mut link) = (BOOL(0), BOOL(0), BOOL(0));
        target.IsEditable(&mut editable)?;
        target.HasSelection(&mut selection)?;
        target.HasLinkUri(&mut link)?;
        if !offers_menu(&Target {
            page: kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE,
            editable: editable.as_bool(),
            selection: selection.as_bool(),
            link: link.as_bool(),
        }) {
            return args.SetHandled(true);
        }
        let items = args.MenuItems()?;
        let mut count = 0;
        items.Count(&mut count)?;
        let mut entries = Vec::with_capacity(count as usize);
        for index in 0..count {
            let item = items.GetValueAtIndex(index)?;
            let mut kind = Default::default();
            item.Kind(&mut kind)?;
            let mut name = PWSTR::null();
            item.Name(&mut name)?;
            entries.push(MenuEntry {
                name: take_pwstr(name),
                separator: kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
            });
        }
        let Some(removed) = removals(&entries) else {
            return args.SetHandled(true);
        };
        for index in removed {
            items.RemoveValueAtIndex(index)?;
        }
        Ok(())
    }));
    let mut token = 0;
    controller
        .CoreWebView2()?
        .cast::<ICoreWebView2_11>()?
        .add_ContextMenuRequested(&handler, &mut token)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `-` is a separator. Returns the menu as it would be shown.
    fn shown(names: &[&str]) -> Option<Vec<String>> {
        let entries: Vec<_> = names
            .iter()
            .map(|name| MenuEntry {
                name: name.to_string(),
                separator: *name == "-",
            })
            .collect();
        let mut left: Vec<String> = names.iter().map(|name| name.to_string()).collect();
        for index in removals(&entries)? {
            left.remove(index as usize);
        }
        Some(left)
    }

    #[test]
    fn only_an_empty_page_offers_no_menu() {
        let target = |page, editable, selection, link| Target {
            page,
            editable,
            selection,
            link,
        };
        assert!(!offers_menu(&target(true, false, false, false)));
        assert!(offers_menu(&target(true, true, false, false)));
        assert!(offers_menu(&target(true, false, true, false)));
        assert!(offers_menu(&target(true, false, false, true)));
        // An image, audio or video is not the page.
        assert!(offers_menu(&target(false, false, false, false)));
    }

    #[test]
    fn text_items_and_unknown_items_stay() {
        let menu = [
            "spellCheck",
            "-",
            "cut",
            "copy",
            "paste",
            "-",
            "somethingNew",
        ];
        assert_eq!(shown(&menu).unwrap(), menu);
    }

    #[test]
    fn browser_items_leave_without_stray_separators() {
        assert_eq!(
            shown(&["reload", "-", "copy", "-", "print", "-", "paste", "-", "saveAs"]).unwrap(),
            ["copy", "-", "paste"]
        );
        assert_eq!(
            shown(&["saveImageAs", "copyImage", "-", "inspectElement"]).unwrap(),
            ["copyImage"]
        );
    }

    #[test]
    fn a_menu_of_only_browser_items_is_not_shown() {
        assert!(shown(&["back", "forward", "reload", "-", "saveAs", "print"]).is_none());
        assert!(shown(&[]).is_none());
    }
}
