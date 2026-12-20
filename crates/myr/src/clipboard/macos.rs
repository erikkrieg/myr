use super::Content;
use objc2::{rc::autoreleasepool, runtime::ProtocolObject};
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSData, NSString};
use std::{env, io};

pub(super) fn local() -> bool {
    env::var_os("MYR_NATIVE_CLIPBOARD").is_none_or(|v| v != "0")
        && ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"]
            .iter()
            .all(|key| env::var_os(key).is_none())
}

pub(super) fn write(content: &Content) -> io::Result<()> {
    autoreleasepool(|_| publish(&NSPasteboard::generalPasteboard(), content))
}

fn publish(board: &NSPasteboard, content: &Content) -> io::Result<()> {
    let item = NSPasteboardItem::new();
    let kind = NSString::from_str(match content {
        Content::Text(_) => "public.utf8-plain-text",
        Content::Png(_) => "public.png",
        Content::Jpeg(_) => "public.jpeg",
        Content::Gif(_) => "com.compuserve.gif",
        Content::WebP(_) => "org.webmproject.webp",
    });
    // Prepare the complete representation before relinquishing the previous clipboard.
    if !item.setData_forType(&NSData::with_bytes(content.bytes()), &kind) {
        return Err(io::Error::other("Cannot prepare clipboard data."));
    }
    let writer: &ProtocolObject<dyn NSPasteboardWriting> = ProtocolObject::from_ref(&*item);
    let items = NSArray::from_slice(&[writer]);
    board.clearContents();
    if !board.writeObjects(&items) {
        return Err(io::Error::other("macOS could not write the clipboard."));
    }
    Ok(())
}

#[test]
#[ignore = "requires a macOS pasteboard server"]
fn private_pasteboard_preserves_text_and_encoded_pixels() {
    autoreleasepool(|_| {
        let board = NSPasteboard::pasteboardWithUniqueName();
        let text = "café\t茶\r\n";
        publish(&board, &Content::Text(text.into())).unwrap();
        let string = NSString::from_str("public.utf8-plain-text");
        assert_eq!(board.stringForType(&string).unwrap().to_string(), text);

        // A one-pixel, transparent GIF.
        let gif = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff!\xf9\x04\x01\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";
        publish(&board, &Content::Gif(gif.to_vec())).unwrap();
        let kind = NSString::from_str("com.compuserve.gif");
        assert_eq!(board.dataForType(&kind).unwrap().to_vec(), gif);
        assert!(board.stringForType(&string).is_none());
        // SAFETY: Only release the unique test board created above.
        unsafe {
            let _: () = objc2::msg_send![&*board, releaseGlobally];
        }
    });
}
