//! Several files that are written together or not at all.
use crate::Result;
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

/// New files wait beside the old ones until all of them are complete.
#[derive(Default)]
pub struct Staged(Vec<File>);

struct File {
    path: PathBuf,
    part: PathBuf,
    /// A copy of the old file, until the new ones are all in place.
    old: Option<PathBuf>,
}

fn beside(path: &Path, end: &str) -> PathBuf {
    let mut name: OsString = path.as_os_str().to_owned();
    name.push(end);
    name.into()
}

fn cannot(path: &Path) -> String {
    format!("{} cannot be written.", path.display())
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(cannot(path)),
        _ => Ok(()),
    }
}

impl Staged {
    /// `write` makes the new file under the name that it gets.
    pub fn add<T>(&mut self, path: &Path, write: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
        let file = File {
            path: path.into(),
            part: beside(path, ".part"),
            old: None,
        };
        if path.is_dir() {
            return Err(cannot(path));
        }
        // It may be left from a run that was stopped.
        remove(&file.part)?;
        self.0.push(file);
        write(&self.0[self.0.len() - 1].part)
    }

    pub fn finish(mut self) -> Result<()> {
        for file in &mut self.0 {
            if file.path.exists() {
                let old = beside(&file.path, ".class-list-old");
                fs::copy(&file.path, &old).map_err(|_| cannot(&old))?;
                file.old = Some(old);
            }
        }
        for at in 0..self.0.len() {
            if fs::rename(&self.0[at].part, &self.0[at].path).is_err() {
                return Err(self.restore(at));
            }
        }
        Ok(())
    }

    /// Puts back the files before this one, which could not be replaced.
    fn restore(&mut self, failed: usize) -> String {
        let mut sentence = cannot(&self.0[failed].path);
        for file in &mut self.0[..failed] {
            let path = file.path.display();
            match file.old.take() {
                Some(old) if fs::rename(&old, &file.path).is_err() => {
                    let old = old.display();
                    sentence = format!("{path} cannot be put back. Its old content is in {old}.");
                }
                None if fs::remove_file(&file.path).is_err() => {
                    sentence = format!("{path} is new, but the other file cannot be written.");
                }
                _ => {}
            }
        }
        sentence
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        for file in &self.0 {
            // Only copies are left here. If one stays behind, nothing is lost.
            let _ = fs::remove_file(&file.part);
            if let Some(old) = &file.old {
                let _ = fs::remove_file(old);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn all_files_are_replaced_or_none() {
        let folder = tempfile::tempdir().unwrap();
        let (one, two) = (folder.path().join("one"), folder.path().join("two"));
        fs::write(&one, "old").unwrap();
        let put = |path: &Path| fs::write(path, "new").map_err(|e| e.to_string());

        let mut staged = Staged::default();
        staged.add(&one, put).unwrap();
        let missing = folder.path().join("missing/two");
        assert!(staged.add(&missing, put).is_err());
        drop(staged);
        assert_eq!(text(&one), "old");

        // The second file fails only when it is put in place.
        let mut staged = Staged::default();
        staged.add(&one, put).unwrap();
        staged.add(&two, |_| Ok(())).unwrap();
        assert!(staged.finish().is_err());
        assert_eq!(text(&one), "old");
        assert!(!two.exists());

        let mut staged = Staged::default();
        staged.add(&one, put).unwrap();
        staged.add(&two, put).unwrap();
        staged.finish().unwrap();
        assert_eq!((text(&one), text(&two)), ("new".into(), "new".into()));
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
    }
}
