//! The language to speak before there is a profile to ask.
use super::texts::{LANGUAGES, Language};

/// The first language of the system that the interface has completely, as the app itself chooses.
pub(super) fn language() -> Language {
    wanted(&languages())
}

fn wanted(system: &[String]) -> Language {
    let known = |tag: &String| {
        let own = tag.split(['-', '_', '.']).next()?;
        let mut all = LANGUAGES.iter();
        all.find(|(name, _)| name.eq_ignore_ascii_case(own))
            .map(|(_, language)| *language)
    };
    system.iter().find_map(known).unwrap_or(Language::En)
}

#[cfg(target_os = "macos")]
fn languages() -> Vec<String> {
    use objc2_core_foundation::{CFLocale, CFString};
    let Some(all) = CFLocale::preferred_languages() else {
        return Vec::new();
    };
    // SAFETY: The system documents this array as one of language names, which are strings.
    let all = unsafe { all.cast_unchecked::<CFString>() };
    all.iter().map(|name| name.to_string()).collect()
}

#[cfg(target_os = "windows")]
fn languages() -> Vec<String> {
    use windows::{
        Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME},
        core::PWSTR,
    };
    let (mut count, mut length) = (0, 0);
    // SAFETY: Without a buffer the system only says how long it has to be.
    let asked =
        unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut length) };
    let mut names = vec![0_u16; length as usize];
    // SAFETY: The buffer is as long as the system said, and `length` says so.
    let told = asked.and_then(|()| unsafe {
        let names = Some(PWSTR(names.as_mut_ptr()));
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, names, &mut length)
    });
    if told.is_err() {
        return Vec::new();
    }
    let all = names
        .split(|sign| *sign == 0)
        .filter(|name| !name.is_empty());
    all.map(String::from_utf16_lossy).collect()
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn languages() -> Vec<String> {
    // `LANGUAGE` is a list. Of the others the first that is set counts.
    let set = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let one = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(set);
    let list = set("LANGUAGE").unwrap_or_default();
    list.split(':').map(str::to_owned).chain(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn the_system_names_its_languages() {
        let all = languages();
        assert!(!all.is_empty());
        let is_tag = |name: &String| name.starts_with(|sign: char| sign.is_ascii_alphabetic());
        assert!(all.iter().all(is_tag), "{all:?}");
    }

    #[test]
    fn a_language_without_every_text_is_passed_over() {
        for tags in [vec!["tlh", "en-GB"], vec!["en_US.UTF-8"], Vec::new()] {
            let tags: Vec<_> = tags.into_iter().map(str::to_owned).collect();
            assert_eq!(wanted(&tags), Language::En, "{tags:?}");
        }
    }
}
