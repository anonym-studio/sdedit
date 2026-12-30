//! 表示言語（英語、日本語）。画面の文言は、使う場所で両方を書く。

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_english(english: bool) {
    ENGLISH.store(english, Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// 今の表示言語の方を返す。
pub fn tr(en: &'static str, ja: &'static str) -> &'static str {
    if english() {
        en
    } else {
        ja
    }
}

/// 埋め込みのある文言。引数は `format!` と同じ。
#[macro_export]
macro_rules! trf {
    ($en:literal, $ja:literal $(, $argument:expr)* $(,)?) => {
        if $crate::i18n::english() {
            format!($en $(, $argument)*)
        } else {
            format!($ja $(, $argument)*)
        }
    };
}
