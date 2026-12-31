//! ウィンドウが前面にない間の OS の通知。
//!
//! アプリの形（`.app`）で動いていれば、sdedit を送り主にする。そうでなければ
//! `osascript` に渡す（通知の API は、バンドルのないプロセスでは使えない）。

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest,
    UNUserNotificationCenter,
};

fn bundled() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

fn script(body: &str) {
    let script = format!("display notification \"{body}\" with title \"sdedit\"");
    std::thread::spawn(move || {
        let _ = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", &script])
            .status();
    });
}

pub fn send(body: &'static str) {
    if !bundled() {
        return script(body);
    }
    let center = UNUserNotificationCenter::currentNotificationCenter();
    // 初回だけ、OS が許可を尋ねる。拒否された場合は、何も出さない。
    let authorized = RcBlock::new(move |granted: Bool, error: *mut NSError| {
        // 許可を扱えないアプリ（署名がないなど）では、`osascript` に渡す。
        if !error.is_null() {
            return script(body);
        }
        if !granted.as_bool() {
            return;
        }
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str("sdedit"));
        content.setBody(&NSString::from_str(body));
        // 同じ文面は、前の通知を置き換える。
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(body),
            &content,
            None,
        );
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, None);
    });
    center.requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert,
        &authorized,
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn uses_the_fallback_outside_an_app_bundle() {
        assert!(!super::bundled());
    }
}
