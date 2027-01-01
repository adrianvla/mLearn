//! Opening the profile happens before any window exists, so a failure speaks through a native
//! message: why, that nothing was deleted, and a way to put a backup in its place.
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{ProfileProblem, Runtime, catalog::CatalogTrust};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use std::path::Path;

mod system;
mod texts;

/// Asks one question with one way on. `false`: the learner chose to quit.
fn asked(language: texts::Language, description: String, go: &str) -> bool {
    let answer = MessageDialog::new()
        .set_level(MessageLevel::Error)
        .set_title(texts::title(language))
        .set_description(description)
        .set_buttons(MessageButtons::OkCancelCustom(
            go.into(),
            texts::quit(language).into(),
        ))
        .show();
    answer == MessageDialogResult::Ok || answer == MessageDialogResult::Custom(go.into())
}

/// The opened profile, or None when the learner chose to quit.
pub(crate) fn open_profile(path: &Path, trust: Option<&CatalogTrust>) -> Option<Runtime> {
    let language = system::language();
    let place = path.display().to_string();
    let mut refused = None;
    loop {
        let error = match Runtime::open(path, CodePolicy::DesktopDownloaded, trust.cloned(), vec![])
        {
            Ok(runtime) => return Some(runtime),
            Err(error) => error,
        };
        eprintln!("The profile could not be opened: {error}");
        let reason = match (refused.take(), Runtime::profile_problem(path)) {
            (Some(reason), _) => reason,
            (None, ProfileProblem::Older) => {
                let description = texts::older(language, &place);
                if !asked(language, description, texts::new(language)) {
                    return None;
                }
                if let Err(error) = Runtime::set_profile_aside(path) {
                    eprintln!("The old profile was not set aside: {error}");
                    refused = Some(texts::not_moved(language));
                }
                continue;
            }
            (None, ProfileProblem::Newer) => texts::newer(language),
            (None, ProfileProblem::Unreadable) => texts::unreadable(language),
        };
        let description = texts::kept(language, reason, &place);
        if !asked(language, description, texts::restore(language)) {
            return None;
        }
        let Some(backup) = rfd::FileDialog::new()
            .add_filter(texts::backup_file(language), &["zip"])
            .pick_file()
        else {
            continue;
        };
        if let Err(error) = Runtime::replace_unreadable(path, &backup) {
            eprintln!("The backup was not restored: {error}");
            refused = Some(texts::not_restored(language));
        }
    }
}
