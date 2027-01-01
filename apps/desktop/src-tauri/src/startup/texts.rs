//! Made from packages/texts/catalogue by `npm run texts`.

/// The languages of the interface that have every text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Language {
    En,
}

pub(super) const LANGUAGES: &[(&str, Language)] = &[("en", Language::En)];

pub(super) const fn backup_file(language: Language) -> &'static str {
    match language {
        Language::En => "mLearn backup",
    }
}

pub(super) fn kept(language: Language, reason: &str, place: &str) -> String {
    match language {
        Language::En => format!("{reason}\n\nNothing was deleted. Your profile is in:\n{place}\n\nIf you restore a backup, this profile is kept in a folder beside it."),
    }
}

pub(super) const fn new(language: Language) -> &'static str {
    match language {
        Language::En => "Start New Profile",
    }
}

pub(super) const fn newer(language: Language) -> &'static str {
    match language {
        Language::En => "This profile was last used with a newer version of mLearn. Update mLearn to open it.",
    }
}

pub(super) const fn not_moved(language: Language) -> &'static str {
    match language {
        Language::En => "The old profile couldn’t be moved. Check that the disk has free space, then open mLearn again.",
    }
}

pub(super) const fn not_restored(language: Language) -> &'static str {
    match language {
        Language::En => "That file couldn’t be restored. It is damaged, made by another version of mLearn, or not a backup.",
    }
}

pub(super) fn older(language: Language, place: &str) -> String {
    match language {
        Language::En => format!("This profile was made by an earlier version of mLearn. A new profile is needed.\n\nNothing is deleted. The old profile is kept in a folder in:\n{place}"),
    }
}

pub(super) const fn quit(language: Language) -> &'static str {
    match language {
        Language::En => "Quit",
    }
}

pub(super) const fn restore(language: Language) -> &'static str {
    match language {
        Language::En => "Restore Backup…",
    }
}

pub(super) const fn title(language: Language) -> &'static str {
    match language {
        Language::En => "mLearn can’t open your profile",
    }
}

pub(super) const fn unreadable(language: Language) -> &'static str {
    match language {
        Language::En => "The profile couldn’t be read. Check that the disk has free space, then open mLearn again. If this keeps happening, restore a backup.",
    }
}
