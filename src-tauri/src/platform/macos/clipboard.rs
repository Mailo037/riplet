//! The clipboard. Riplet borrows it for a moment to paste, then puts everything back.
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSData, NSString};

/// Clipboard managers skip texts with these marks, see nspasteboard.org.
const HIDDEN: [&str; 2] = [
    "org.nspasteboard.TransientType",
    "org.nspasteboard.ConcealedType",
];

/// Everything that was on the clipboard, for every item and every format.
pub struct Saved(Vec<Vec<(Retained<NSString>, Retained<NSData>)>>);

fn board() -> Retained<NSPasteboard> {
    NSPasteboard::generalPasteboard()
}

/// Counts up with every change, by any app.
pub fn revision() -> isize {
    board().changeCount()
}

pub fn save() -> Saved {
    let items = board().pasteboardItems();
    Saved(
        items
            .iter()
            .flat_map(|items| items.iter())
            .map(|item| {
                item.types()
                    .iter()
                    .filter_map(|kind| Some((kind.clone(), item.dataForType(&kind)?)))
                    .collect()
            })
            .collect(),
    )
}

pub fn write(text: &str, hidden: bool) -> Result<(), String> {
    let board = board();
    board.clearContents();
    // SAFETY: the name is a constant of the system.
    let written =
        board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
    if !written {
        return Err("The clipboard is busy. Try again.".into());
    }
    if hidden {
        for mark in HIDDEN {
            board.setString_forType(&NSString::new(), &NSString::from_str(mark));
        }
    }
    Ok(())
}

pub fn restore(saved: Saved) -> Result<(), String> {
    let board = board();
    board.clearContents();
    let items = saved
        .0
        .into_iter()
        .map(|formats| {
            let item = NSPasteboardItem::new();
            for (kind, data) in formats {
                item.setData_forType(&data, &kind);
            }
            ProtocolObject::<dyn NSPasteboardWriting>::from_retained(item)
        })
        .collect::<Vec<_>>();
    if items.is_empty() || board.writeObjects(&NSArray::from_retained_slice(&items)) {
        Ok(())
    } else {
        Err("Check the pasted text. The clipboard could not be restored.".into())
    }
}
