//! Which font of the system draws a writing. The web view of macOS and Windows picks it by the language
//! of the text, Linux has to be told its name. Every system draws a text with another font if it has
//! none for the language, so a font counts only if it says that it is for the language and has the
//! letters the package names.
use crate::told::Told;
use crate::NativeState;
use mlearn_core::history::WritingTag;
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SystemFont {
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    ByLanguage,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Font { family: String, serif: Option<String> },
    Missing,
}

/// A writing with the parts its tag leaves out, as they are likeliest. Each system knows its fonts by
/// another part.
#[derive(Deserialize)]
#[allow(dead_code)]
pub struct Writing {
    tag: WritingTag,
    language: String,
    script: Option<String>,
    region: Option<String>,
}

/// What fontconfig prints of its best match in `FORMAT`: the first family, the languages, and the
/// letters as ranges of hexadecimal numbers.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn matching(printed: &str, language: &str, region: Option<&str>, letters: &str) -> Option<String> {
    let mut lines = printed.lines();
    let mut line = || lines.next().unwrap_or_default();
    let (family, languages, has) = (line(), line(), line());
    let regional = region.map(|region| format!("{language}-{region}"));
    let is_for = |one: &str| {
        one.eq_ignore_ascii_case(language)
            || regional.as_ref().is_some_and(|name| one.eq_ignore_ascii_case(name))
    };
    let number = |text: &str| u32::from_str_radix(text, 16).ok();
    let ranges: Vec<_> = has
        .split_whitespace()
        .filter_map(|range| {
            let (from, to) = range.split_once('-').unwrap_or((range, range));
            Some(number(from)?..=number(to)?)
        })
        .collect();
    let has = |letter: char| ranges.iter().any(|range| range.contains(&u32::from(letter)));
    if !family.is_empty() && languages.split('|').any(is_for) && letters.chars().all(has) {
        Some(family.to_owned())
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn find(writing: &Writing, letters: &str) -> Result<SystemFont, String> {
    const FORMAT: &str = "%{family[0]}\n%{lang}\n%{charset}";
    let (language, region) = (&writing.language, writing.region.as_deref());
    // A language in several writings is known by its region, any other by its own name.
    let regional = region.map(|region| format!("{language}-{region}"));
    let best = |generic: &str| -> Result<Option<String>, String> {
        for name in regional.iter().chain([language]) {
            let output = std::process::Command::new("fc-match")
                .args(["-f", FORMAT, &format!("{generic}:lang={}", name.to_lowercase())])
                .output()
                .map_err(|error| format!("The fonts of this system cannot be read: {error}"))?;
            let printed = String::from_utf8_lossy(&output.stdout);
            if let Some(family) = matching(&printed, language, region, letters) {
                return Ok(Some(family));
            }
        }
        Ok(None)
    };
    Ok(match best("sans-serif")? {
        Some(family) => SystemFont::Font { family, serif: best("serif")? },
        None => SystemFont::Missing,
    })
}

/// Looks through the fonts the system lists for the language, which are those its web view takes.
#[cfg(target_os = "macos")]
#[allow(clippy::unnecessary_wraps)] // The other systems can fail.
fn find(writing: &Writing, letters: &str) -> Result<SystemFont, String> {
    use objc2_core_foundation::{CFArray, CFRetained, CFString};
    use objc2_core_text::{CTFont, CTFontDescriptor, CTFontUIFontType};
    use std::ptr::{NonNull, null};

    let is_for = |font: &CTFont| {
        // SAFETY: the list holds strings, as its documentation says.
        let languages = unsafe { CFRetained::cast_unchecked::<CFArray<CFString>>(font.supported_languages()) };
        languages.iter().any(|one| {
            let one = one.to_string();
            let mut parts = one.split(['-', '_']);
            parts.next().is_some_and(|language| language.eq_ignore_ascii_case(&writing.language))
                && parts.find(|part| part.len() == 4).is_none_or(|script| {
                    writing.script.as_ref().is_some_and(|own| own.eq_ignore_ascii_case(script))
                })
        })
    };
    let letters: Vec<u16> = letters.encode_utf16().collect();
    let has_letters = |font: &CTFont| {
        let (mut letters, mut glyphs) = (letters.clone(), vec![0; letters.len()]);
        // SAFETY: both lists are as long as the count says.
        letters.is_empty()
            || unsafe {
                font.glyphs_for_characters(
                    NonNull::from(&mut letters[0]),
                    NonNull::from(&mut glyphs[0]),
                    letters.len().cast_signed(),
                )
            }
    };
    let tag = CFString::from_str(writing.tag.as_str());
    let wanted = CFArray::from_objects(&[&*tag]);
    // SAFETY: the size is plain, and `wanted` holds strings.
    let (own, list) = unsafe {
        let own = CTFont::new_ui_font_for_language(CTFontUIFontType::System, 12.0, Some(&tag));
        let list = own.as_ref().and_then(|own| own.default_cascade_list_for_languages(Some(wanted.as_opaque())));
        (own, list)
    };
    // SAFETY: the list holds descriptors, as its documentation says.
    let list = list.map(|list| unsafe { CFRetained::cast_unchecked::<CFArray<CTFontDescriptor>>(list) });
    let fonts = list.iter().flat_map(|list| list.iter()).map(|one| {
        // SAFETY: no matrix is a valid matrix.
        unsafe { CTFont::with_font_descriptor(&one, 12.0, null()) }
    });
    let drawn = own.into_iter().chain(fonts).any(|font| is_for(&font) && has_letters(&font));
    Ok(if drawn { SystemFont::ByLanguage } else { SystemFont::Missing })
}

/// Windows knows its fonts by the script they are made for.
#[cfg(target_os = "windows")]
fn find(writing: &Writing, letters: &str) -> Result<SystemFont, String> {
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_PROPERTY,
        DWRITE_FONT_PROPERTY_ID_DESIGN_SCRIPT_LANGUAGE_TAG,
        DWRITE_FONT_PROPERTY_ID_SUPPORTED_SCRIPT_LANGUAGE_TAG, DWriteCreateFactory, IDWriteFactory3,
    };
    use windows::core::{HSTRING, PCWSTR, Result, w};

    let Some(script) = writing.script.as_deref().map(HSTRING::from) else {
        return Ok(SystemFont::Missing);
    };
    let is_drawn = || -> Result<bool> {
        // SAFETY: the script outlives every call that reads it.
        unsafe {
            let factory: IDWriteFactory3 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let all = factory.GetSystemFontSet()?;
            for property in [
                DWRITE_FONT_PROPERTY_ID_DESIGN_SCRIPT_LANGUAGE_TAG,
                DWRITE_FONT_PROPERTY_ID_SUPPORTED_SCRIPT_LANGUAGE_TAG,
            ] {
                let fonts = all.GetMatchingFonts2(&[DWRITE_FONT_PROPERTY {
                    propertyId: property,
                    propertyValue: PCWSTR(script.as_ptr()),
                    localeName: w!(""),
                }])?;
                for at in 0..fonts.GetFontCount() {
                    // A font whose file is gone or damaged draws nothing.
                    let Ok(face) = fonts.GetFontFaceReference(at).and_then(|font| font.CreateFontFace()) else {
                        continue;
                    };
                    if letters.chars().all(|letter| face.HasCharacter(letter.into()).as_bool()) {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    };
    match is_drawn() {
        Ok(true) => Ok(SystemFont::ByLanguage),
        Ok(false) => Ok(SystemFont::Missing),
        Err(error) => Err(format!("The fonts of this system cannot be read: {error}")),
    }
}

#[tauri::command]
pub async fn writing_font(
    state: tauri::State<'_, NativeState>,
    writing: Writing,
) -> Result<SystemFont, Told> {
    let plain = |part: &str| (1..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric());
    let parts = [Some(&writing.language), writing.script.as_ref(), writing.region.as_ref()];
    if !parts.into_iter().flatten().all(|part| plain(part)) {
        return Err("Not a language".into());
    }
    let runtime = state.runtime.clone();
    let found = tauri::async_runtime::spawn_blocking(move || find(&writing, &runtime.letters_of(&writing.tag)?));
    Ok(found.await.map_err(|error| error.to_string())??)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_match_counts_only_if_the_font_is_for_the_language_and_has_its_letters() {
        let font = |family: &str| Some(family.to_owned());
        let one = "Example Sans\nen|de|ja\n20-7e 3042 76f4-76f6";
        assert_eq!(matching(one, "ja", Some("JP"), "aあ直"), font("Example Sans"));
        assert_eq!(matching(one, "ja", Some("JP"), "あ骨"), None);
        assert_eq!(matching(one, "zh", Some("CN"), "直"), None);
        let several = "Example Song\nzh-cn|zh-sg\n76f4";
        assert_eq!(matching(several, "zh", Some("CN"), "直"), font("Example Song"));
        assert_eq!(matching(several, "zh", Some("TW"), "直"), None);
        assert_eq!(matching("", "ja", None, ""), None);
    }

    fn writing(tag: &str, script: Option<&str>, region: Option<&str>) -> Writing {
        Writing {
            tag: WritingTag::parse(tag).unwrap(),
            language: tag.split('-').next().unwrap().into(),
            script: script.map(Into::into),
            region: region.map(Into::into),
        }
    }

    /// Asks the system this test runs on.
    #[test]
    fn this_system_has_no_font_for_an_invented_language_or_for_letters_nobody_draws() {
        let english = writing("en", Some("Latn"), Some("US"));
        assert_ne!(find(&english, "Aa").unwrap(), SystemFont::Missing);
        assert_eq!(find(&english, "Aa\u{e9999}").unwrap(), SystemFont::Missing);
        for invented in [writing("x-tide", None, None), writing("qqq-Qaaa", Some("Qaaa"), None)] {
            assert_eq!(find(&invented, "Aa").unwrap(), SystemFont::Missing);
        }
    }

    /// Linux has only what somebody installed.
    #[cfg(not(target_os = "linux"))]
    #[test]
    fn this_system_draws_the_letters_of_every_package() {
        let packages = [
            (include_str!("../../../../language-plugins/english/plugin.json"), "Latn"),
            (include_str!("../../../../language-plugins/japanese/plugin.json"), "Jpan"),
        ];
        for (manifest, script) in packages {
            let manifest: serde_json::Value = serde_json::from_str(manifest).unwrap();
            let [tag, letters] = ["writing", "letters"].map(|name| manifest[name].as_str().unwrap());
            let font = find(&writing(tag, Some(script), None), letters);
            assert_eq!(font, Ok(SystemFont::ByLanguage), "{tag}");
        }
    }
}
