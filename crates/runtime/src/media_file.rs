use crate::{execution::Failure, media_import::io_failure, source_file::unopened};
use mlearn_core::{
    AuthoredMedia, AuthoredMediaId, Failure as Told, FileProblem, MaterialMediaImport,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

pub(super) const ASSET_BYTES: u64 = 128 * 1024 * 1024;
const HEADER_BYTES: usize = 16;

fn too_large() -> Failure {
    let megabytes = (ASSET_BYTES >> 20) as u32;
    Told::TooLarge { megabytes }.into()
}

pub(super) fn same_bytes(first: &Path, second: &Path) -> Result<bool, Failure> {
    let second = match fs::File::open(second) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(io_failure(e)),
    };
    let mut first = fs::File::open(first).map_err(unopened)?;
    let mut second = second;
    let mut a = [0; 65536];
    let mut b = [0; 65536];
    loop {
        let x = first.read(&mut a).map_err(io_failure)?;
        let y = second.read(&mut b).map_err(io_failure)?;
        if x != y || a[..x] != b[..y] {
            return Ok(false);
        }
        if x == 0 {
            return Ok(true);
        }
    }
}

pub(super) fn copy_asset(
    import: &MaterialMediaImport,
    destination: &Path,
) -> Result<(AuthoredMedia, u64), Failure> {
    let mut input = fs::File::open(&import.path).map_err(unopened)?;
    let before = input.metadata().map_err(io_failure)?;
    if !before.is_file() || before.len() == 0 || before.len() > ASSET_BYTES {
        return Err(if before.len() > ASSET_BYTES {
            too_large()
        } else {
            let why = FileProblem::Unreadable;
            Told::Refused { why }.into()
        });
    }
    let mut output = fs::File::create(destination).map_err(io_failure)?;
    let Copied {
        header,
        sha256,
        bytes,
    } = copy(&mut input, &mut output)?;
    let after = input.metadata().map_err(io_failure)?;
    if before.len() != after.len()
        || bytes != before.len()
        || before.modified().map_err(io_failure)? != after.modified().map_err(io_failure)?
    {
        return Err(Told::Changed {
            what: mlearn_core::Thing::File,
        }
        .into());
    }
    output.sync_all().map_err(io_failure)?;
    let mime_type = super::media_format::mime(&header, import.kind)?;
    Ok((
        AuthoredMedia {
            id: AuthoredMediaId(format!("media-{sha256}")),
            kind: import.kind,
            name: import.name.clone(),
            mime_type: mime_type.into(),
            byte_length: u32::try_from(bytes)?,
        },
        bytes,
    ))
}

struct Copied {
    /// The first bytes, which say what kind of file it is.
    header: Vec<u8>,
    sha256: String,
    bytes: u64,
}

fn copy(input: &mut impl Read, output: &mut impl Write) -> Result<Copied, Failure> {
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    let mut header = Vec::new();
    let mut bytes = 0u64;
    loop {
        let count = input.read(&mut buffer).map_err(io_failure)?;
        if count == 0 {
            break;
        }
        let missing = HEADER_BYTES - header.len();
        header.extend_from_slice(&buffer[..count.min(missing)]);
        bytes = bytes
            .checked_add(u64::try_from(count)?)
            .ok_or_else(|| Failure::Operation("Media size overflow".into()))?;
        if bytes > ASSET_BYTES {
            return Err(too_large());
        }
        output.write_all(&buffer[..count]).map_err(io_failure)?;
        hash.update(&buffer[..count]);
    }
    Ok(Copied {
        header,
        sha256: format!("{:x}", hash.finalize()),
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_whose_first_read_is_short_is_still_known_for_what_it_is() {
        let picture = b"\x89PNG\r\n\x1a\n and the pixels of the picture";
        let (first, rest) = picture.split_at(3);
        let mut output = Vec::new();
        let copied = copy(&mut first.chain(rest), &mut output).unwrap();
        assert_eq!(output, picture);
        assert_eq!(copied.header, picture[..16]);
    }
}
