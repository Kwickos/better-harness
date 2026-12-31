//! Keeps the Mac from falling asleep on its own, like `caffeinate -i`. The screen still turns off,
//! and closing the lid still puts the Mac to sleep.

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

/// `NSActivityIdleSystemSleepDisabled`.
const NO_IDLE_SLEEP: u64 = 1 << 20;
/// What `pmset -g assertions` shows.
const REASON: &std::ffi::CStr = c"Claude is working in Better Harness";

/// The Mac stays awake as long as this lives. macOS takes it back by itself when the app quits or crashes.
pub struct Awake(Retained<AnyObject>);

// NSProcessInfo is thread-safe, and nothing else touches the activity it hands out.
unsafe impl Send for Awake {}

impl Awake {
    pub fn hold() -> Self {
        autoreleasepool(|_| unsafe {
            let info: Retained<AnyObject> = msg_send![class!(NSProcessInfo), processInfo];
            let reason: Retained<AnyObject> = msg_send![class!(NSString), stringWithUTF8String: REASON.as_ptr()];
            Self(msg_send![&*info, beginActivityWithOptions: NO_IDLE_SLEEP, reason: &*reason])
        })
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        autoreleasepool(|_| unsafe {
            let info: Retained<AnyObject> = msg_send![class!(NSProcessInfo), processInfo];
            let _: () = msg_send![&*info, endActivity: &*self.0];
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held() -> bool {
        let out = std::process::Command::new("/usr/bin/pmset").args(["-g", "assertions"]).output().unwrap();
        let mine = format!("pid {}(", std::process::id());
        String::from_utf8_lossy(&out.stdout).lines().any(|l| l.contains(&mine) && l.contains("PreventUserIdleSystemSleep") && l.contains(REASON.to_str().unwrap()))
    }

    #[test]
    fn macos_is_told_and_untold() {
        assert!(!held());
        let awake = Awake::hold();
        assert!(held());
        drop(awake);
        assert!(!held());
    }
}
