//! How strongly the desktop is blurred behind the window. The kit only knows "blurred" or not:
//! the radius is set on the layer macOS blurs with.

use gpui_kit::Window;
use objc2::msg_send;
use objc2::runtime::AnyObject;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::{CStr, c_char};

const KEY: &CStr = c"filters.gaussianBlur.inputRadius";

unsafe fn string(text: &CStr) -> *mut AnyObject {
    unsafe { msg_send![objc2::class!(NSString), stringWithUTF8String: text.as_ptr()] }
}

/// True once the layer that blurs has been found.
unsafe fn walk(layer: *mut AnyObject, radius: f64, depth: usize) -> bool {
    if layer.is_null() || depth > 6 {
        return false;
    }
    let mut found = false;
    unsafe {
        let name: *mut AnyObject = msg_send![layer, className];
        let name: *const c_char = msg_send![name, UTF8String];
        if CStr::from_ptr(name).to_bytes() == b"CABackdropLayer" {
            let filters: *mut AnyObject = msg_send![layer, filters];
            let n: usize = if filters.is_null() { 0 } else { msg_send![filters, count] };
            for i in 0..n {
                let filter: *mut AnyObject = msg_send![filters, objectAtIndex: i];
                let name: *mut AnyObject = msg_send![filter, valueForKey: string(c"name")];
                // Another macOS could name it otherwise: then the system's own blur stays.
                if !name.is_null() && msg_send![name, isEqualToString: string(c"gaussianBlur")] {
                    let value: *mut AnyObject = msg_send![objc2::class!(NSNumber), numberWithDouble: radius];
                    let _: () = msg_send![layer, setValue: value, forKeyPath: string(KEY)];
                    found = true;
                }
            }
        }
        let below: *mut AnyObject = msg_send![layer, sublayers];
        let n: usize = if below.is_null() { 0 } else { msg_send![below, count] };
        for i in 0..n {
            let sub: *mut AnyObject = msg_send![below, objectAtIndex: i];
            found |= walk(sub, radius, depth + 1);
        }
    }
    found
}

/// False when macOS has not made its blur yet, right after the window opens.
pub fn blur(window: &Window, radius: f32) -> bool {
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return false };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return false };
    // The handle is the window's live view, and this runs on the main thread.
    unsafe {
        let view = handle.ns_view.as_ptr() as *mut AnyObject;
        let window: *mut AnyObject = msg_send![view, window];
        if window.is_null() {
            return false;
        }
        let content: *mut AnyObject = msg_send![window, contentView];
        let layer: *mut AnyObject = msg_send![content, layer];
        walk(layer, radius as f64, 0)
    }
}
