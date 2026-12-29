//! Writing a file so that a crash leaves the old one or the new one, never half of one.

use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

/// Makes the folder too. Once this returns, the new contents survive a power cut.
pub fn replace(file: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let half = half(file);
    let mut writing = fs::File::create(&half)?;
    writing.write_all(contents)?;
    writing.sync_all()?;
    // Windows does not rename a file that is still open.
    drop(writing);
    fs::rename(&half, file)
}

/// What it is called until it is whole. Another copy of the program writes its own.
pub fn half(file: &Path) -> PathBuf {
    file.with_extension(format!("{}.new", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_replaced_and_no_half_stays() {
        let folder = std::env::temp_dir().join(format!("voxly-files-{}", std::process::id()));
        let file = folder.join("deeper").join("kept.json");
        replace(&file, b"one").unwrap();
        replace(&file, b"two").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"two");
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }
}
