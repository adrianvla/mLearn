//! Opening the profile happens before any window exists, so a failure speaks through a native
//! message: why, that nothing was deleted, and a way to put a backup in its place.
use mlearn_language_host::CodePolicy;
use mlearn_runtime::{Runtime, catalog::CatalogTrust};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use std::path::Path;

const RESTORE: &str = "Restore Backup…";
const QUIT: &str = "Quit";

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
        let reason = refused.take().unwrap_or(if Runtime::profile_is_newer(path) {
            "This profile was last used with a newer version of mLearn. Update mLearn to open it."
        } else {
            "The profile couldn’t be read. Check that the disk has free space, then open mLearn again. If this keeps happening, restore a backup."
        });
        let answer = MessageDialog::new()
            .set_level(MessageLevel::Error)
            .set_title("mLearn can’t open your profile")
            .set_description(format!(
                "{reason}\n\nNothing was deleted. Your profile is in:\n{}\n\nIf you restore a backup, this profile is kept in a folder beside it.",
                path.display()
            ))
            .set_buttons(MessageButtons::OkCancelCustom(RESTORE.into(), QUIT.into()))
            .show();
        if answer != MessageDialogResult::Ok
            && answer != MessageDialogResult::Custom(RESTORE.into())
        {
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
                "That file couldn’t be restored. It is damaged, made by a newer version of mLearn, or not a backup.",
            );
        }
    }
}
