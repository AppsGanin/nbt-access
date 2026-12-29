use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_language(language: &str) {
    ENGLISH.store(language.eq_ignore_ascii_case("en"), Ordering::Relaxed);
}

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Выбрать русское или английское сообщение для текущего языка интерфейса.
pub fn tr(ru: &str, en: &str) -> String {
    if is_english() {
        en.to_string()
    } else {
        ru.to_string()
    }
}
