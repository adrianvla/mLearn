//! What a file is that the learner chose or dropped.
use crate::{
    backup, exchange_anki, exchange_archive, exchange_source::Source, execution::Failure,
    source_file::unopened,
};
use mlearn_core::FileKind;
use std::path::Path;

pub(crate) const VIDEOS: [&str; 5] = ["mp4", "mov", "m4v", "webm", "mkv"];
pub(crate) const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
const DOCUMENTS: [&str; 3] = ["txt", "epub", "pdf"];
const SUBTITLES: [&str; 4] = ["srt", "vtt", "ass", "ssa"];
const CARDS: [&str; 2] = ["apkg", "colpkg"];

pub(crate) fn extension(path: &Path) -> String {
    let extension = path.extension().and_then(|value| value.to_str());
    extension.unwrap_or_default().to_ascii_lowercase()
}

/// An archive can have any name, so what lies in it decides. Cards that cannot be read are still
/// cards: whoever reads them says what is wrong with them.
fn packed(path: &Path, extension: &str) -> FileKind {
    let held = Source::open(path).ok().and_then(|mut source| match () {
        () if exchange_anki::is_anki(&mut source) => Some(FileKind::Cards),
        () if exchange_archive::is_archive(&mut source) => Some(FileKind::Archive),
        () if source.contains(backup::MANIFEST) => Some(FileKind::Backup),
        () => None,
    });
    held.unwrap_or(match extension {
        known if CARDS.contains(&known) => FileKind::Cards,
        _ => FileKind::Unknown,
    })
}

pub(crate) fn what_is(paths: &[String]) -> Result<FileKind, Failure> {
    // A file that is gone has no kind, whatever it was called.
    for path in paths {
        std::fs::metadata(path).map_err(unopened)?;
    }
    Ok(kind_of(paths))
}

fn kind_of(paths: &[String]) -> FileKind {
    let is_picture = |path: &String| PICTURES.contains(&extension(Path::new(path)).as_str());
    let path = match paths {
        [] => return FileKind::Unknown,
        all if all.iter().all(is_picture) => return FileKind::Images,
        // A folder is a book of pictures, one for each page.
        [path] if Path::new(path).is_dir() => return FileKind::Images,
        [path] => Path::new(path),
        _ => return FileKind::Several,
    };
    match extension(path).as_str() {
        known if VIDEOS.contains(&known) => FileKind::Video,
        known if SUBTITLES.contains(&known) => FileKind::Subtitles,
        known if DOCUMENTS.contains(&known) => FileKind::Document,
        other => packed(path, other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    #[test]
    fn what_lies_in_an_archive_decides_and_a_broken_deck_is_no_video() {
        let directory = tempfile::tempdir().unwrap();
        let archive = |name: &str, entry: &str| {
            let path = directory.path().join(name);
            let mut archive = ZipWriter::new(File::create(&path).unwrap());
            archive
                .start_file(entry, SimpleFileOptions::default())
                .unwrap();
            archive.write_all(b"{}").unwrap();
            archive.finish().unwrap();
            path.to_str().unwrap().to_owned()
        };
        let plain = |name: &str| {
            let path = directory.path().join(name);
            std::fs::write(&path, b"no archive").unwrap();
            path.to_str().unwrap().to_owned()
        };
        for (paths, kind) in [
            (
                vec![archive("Words.apkg", "collection.anki2")],
                FileKind::Cards,
            ),
            (
                vec![archive("Words.zip", "collection.anki21")],
                FileKind::Cards,
            ),
            (vec![plain("Broken.APKG")], FileKind::Cards),
            (vec![archive("All.zip", backup::MANIFEST)], FileKind::Backup),
            (vec![archive("Other.zip", "notes.md")], FileKind::Unknown),
            (vec![plain("Film.MKV")], FileKind::Video),
            (vec![plain("Book.epub")], FileKind::Document),
            (vec![plain("a.png"), plain("b.JPG")], FileKind::Images),
            (vec![plain("a.png"), plain("Book.pdf")], FileKind::Several),
            (vec![plain("Film.srt")], FileKind::Subtitles),
            (vec![plain("Film")], FileKind::Unknown),
            (
                vec![directory.path().to_str().unwrap().to_owned()],
                FileKind::Images,
            ),
            (Vec::new(), FileKind::Unknown),
        ] {
            assert_eq!(what_is(&paths).unwrap(), kind, "{paths:?}");
        }
    }

    #[test]
    fn a_file_that_is_gone_is_said_to_be_gone_whatever_it_was() {
        let directory = tempfile::tempdir().unwrap();
        for name in [
            "Gone.txt",
            "Gone.apkg",
            "Gone.mkv",
            "Gone.srt",
            "Gone.png",
            "Gone",
        ] {
            let path = directory.path().join(name).to_str().unwrap().to_owned();
            let Err(Failure::Told(told)) = what_is(&[path]) else {
                panic!("{name} is not there")
            };
            assert_eq!(told, mlearn_core::Failure::NO_SOURCE, "{name}");
        }
    }
}
