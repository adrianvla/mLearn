//! Opening the profile happens before any window exists, so a failure speaks through a native
//! message: why, that nothing was deleted, and a way to put a backup in its place.
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{ProfileProblem, Runtime, catalog::CatalogTrust};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use std::path::Path;

const RESTORE: &str = "Restore Backup…";
const NEW: &str = "Start New Profile";
const QUIT: &str = "Quit";

/// Asks one question with one way on. `false`: the learner chose to quit.
fn asked(description: String, go: &str) -> bool {
    let answer = MessageDialog::new()
        .set_level(MessageLevel::Error)
        .set_title("mLearn can’t open your profile")
        .set_description(description)
        .set_buttons(MessageButtons::OkCancelCustom(go.into(), QUIT.into()))
        .show();
    answer == MessageDialogResult::Ok || answer == MessageDialogResult::Custom(go.into())
}

/// The opened profile, or None when the learner chose to quit.
pub(crate) fn open_profile(path: &Path, trust: Option<&CatalogTrust>) -> Option<Runtime> {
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
                let description = format!(
                    "This profile was made by an earlier version of mLearn. A new profile is needed.\n\nNothing is deleted. The old profile is kept in a folder in:\n{}",
                    path.display()
                );
                if !asked(description, NEW) {
                    return None;
                }
                if let Err(error) = Runtime::set_profile_aside(path) {
                    eprintln!("The old profile was not set aside: {error}");
                    refused = Some("The old profile couldn’t be moved. Check that the disk has free space, then open mLearn again.");
                }
                continue;
            }
            (None, ProfileProblem::Newer) => {
                "This profile was last used with a newer version of mLearn. Update mLearn to open it."
            }
            (None, ProfileProblem::Unreadable) => {
                "The profile couldn’t be read. Check that the disk has free space, then open mLearn again. If this keeps happening, restore a backup."
            }
        };
        let description = format!(
            "{reason}\n\nNothing was deleted. Your profile is in:\n{}\n\nIf you restore a backup, this profile is kept in a folder beside it.",
            path.display()
        );
        if !asked(description, RESTORE) {
            return None;
        }
        let Some(backup) = rfd::FileDialog::new()
            .add_filter("mLearn backup", &["zip"])
            .pick_file()
        else {
            continue;
        };
        if let Err(error) = Runtime::replace_unreadable(path, &backup) {
            eprintln!("The backup was not restored: {error}");
            refused = Some(
                "That file couldn’t be restored. It is damaged, made by another version of mLearn, or not a backup.",
            );
        }
    }
}
