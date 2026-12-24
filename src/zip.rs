//! Project as a .zip, to send it, submit it to arXiv or open it in Overleaf.
//! The archive is written without compression: LaTeX sources are tiny and
//! images are already compressed, so a full deflate library isn't worth it.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::project::Project;

/// Writes the visible files of the project, plus the .bbl of the last build
/// (arXiv does not run biber). Returns how many files went in.
pub fn export(project: &Project, out: &Path) -> io::Result<usize> {
    let mut files = visible_files(&project.root);
    // The .zip may be saved inside the project itself.
    files.retain(|rel| project.root.join(rel) != out);
    let bbl_name = project.main.with_extension("bbl");
    let bbl = project.build_dir.join(bbl_name.file_name().unwrap_or_default());

    // Written next to it and renamed, so a failure never leaves half a file.
    let partial = out.with_extension("zip.part");
    let result = (|| {
        let mut zip = Zip::new(BufWriter::new(File::create(&partial)?));
        for rel in &files {
            zip.add(&name_of(rel), &fs::read(project.root.join(rel))?)?;
        }
        let mut count = files.len();
        if bbl.is_file() && !files.contains(&bbl_name) {
            zip.add(&name_of(&bbl_name), &fs::read(&bbl)?)?;
            count += 1;
        }
        zip.finish()?.flush()?;
        fs::rename(&partial, out)?;
        Ok(count)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}

fn name_of(rel: &Path) -> String {
    rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// Everything but hidden files (.git, .env…), links that lead out of the project
/// and what LaTeX leaves behind.
fn visible_files(root: &Path) -> Vec<PathBuf> {
    const LEFTOVERS: &[&str] = &["aux", "log", "out", "toc", "lof", "lot", "blg", "fls", "fdb_latexmk", "synctex.gz", "bcf", "run.xml", "nav", "snm", "vrb"];
    let mut found = Vec::new();
    let real_root = crate::platform::canonical(root).unwrap_or_else(|_| root.to_path_buf());
    // Folders to look into, and whether a link led there: a link inside a
    // linked folder is not followed, or two could send it round forever.
    let mut stack = vec![(root.to_path_buf(), false)];
    while let Some((dir, linked)) = stack.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else { continue };
            let link = kind.is_symlink();
            let target = if link { crate::platform::canonical(&entry.path()).ok().filter(|t| t.starts_with(&real_root)) } else { Some(entry.path()) };
            let Some(target) = target else { continue };
            // What it leads to may be hidden too.
            let hidden = name.starts_with('.') || (link && target.strip_prefix(&real_root).is_ok_and(|t| t.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'))));
            if hidden {
                continue;
            }
            if target.is_dir() {
                if !link || !linked {
                    stack.push((entry.path(), linked || link));
                }
            } else if !LEFTOVERS.iter().any(|l| name.ends_with(&format!(".{l}")))
                && let Ok(rel) = entry.path().strip_prefix(root)
            {
                found.push(rel.to_path_buf());
            }
        }
    }
    found.sort();
    found
}

struct Zip<W: Write> {
    out: W,
    at: u32,
    directory: Vec<u8>,
    count: u16,
}

impl<W: Write> Zip<W> {
    fn new(out: W) -> Self {
        Zip { out, at: 0, directory: Vec::new(), count: 0 }
    }

    fn add(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        let too_big = || io::Error::other("the project is too big for a .zip (4 GB)");
        let size = u32::try_from(data.len()).map_err(|_| too_big())?;
        // Version 2.0, UTF-8 names, stored, 1 January 1980 (no dates), CRC, sizes.
        let mut common = Vec::new();
        for v in [20u16, 1 << 11, 0, 0, (1 << 5) | 1] {
            common.extend(v.to_le_bytes());
        }
        for v in [crc32(data), size, size] {
            common.extend(v.to_le_bytes());
        }
        common.extend((name.len() as u16).to_le_bytes());
        common.extend(0u16.to_le_bytes());

        self.directory.extend(b"PK\x01\x02");
        self.directory.extend(20u16.to_le_bytes());
        self.directory.extend(&common);
        // Comment, disk, attributes; then where the file starts.
        self.directory.extend([0u8; 10]);
        self.directory.extend(self.at.to_le_bytes());
        self.directory.extend(name.as_bytes());

        self.out.write_all(b"PK\x03\x04")?;
        self.out.write_all(&common)?;
        self.out.write_all(name.as_bytes())?;
        self.out.write_all(data)?;
        let written = (4 + common.len() + name.len()) as u32;
        self.at = self.at.checked_add(written).and_then(|n| n.checked_add(size)).ok_or_else(too_big)?;
        self.count = self.count.checked_add(1).ok_or_else(|| io::Error::other("too many files"))?;
        Ok(())
    }

    fn finish(mut self) -> io::Result<W> {
        self.out.write_all(&self.directory)?;
        self.out.write_all(b"PK\x05\x06")?;
        self.out.write_all(&[0; 4])?;
        for _ in 0..2 {
            self.out.write_all(&self.count.to_le_bytes())?;
        }
        self.out.write_all(&(self.directory.len() as u32).to_le_bytes())?;
        self.out.write_all(&self.at.to_le_bytes())?;
        self.out.write_all(&[0; 2])?;
        Ok(self.out)
    }
}

fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::LazyLock<[u32; 256]> = std::sync::LazyLock::new(|| std::array::from_fn(|i| (0..8).fold(i as u32, |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 })));
    !data.iter().fold(!0u32, |c, b| TABLE[((c ^ u32::from(*b)) & 0xff) as usize] ^ (c >> 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_zip_others_can_read() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let dir = std::env::temp_dir().join(format!("rutex-zip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (root, build) = (dir.join("tesis"), dir.join("build"));
        for d in [root.join("capítulos"), root.join(".git"), build.clone()] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(root.join("main.tex"), "\\documentclass{article}").unwrap();
        fs::write(root.join("capítulos/uno.tex"), "Año").unwrap();
        fs::write(root.join("main.aux"), "x").unwrap();
        fs::write(root.join(".secret"), "x").unwrap();
        fs::write(root.join(".git/config"), "x").unwrap();
        fs::write(build.join("main.bbl"), "bbl").unwrap();
        let project = Project { root: root.clone(), main: "main.tex".into(), files: vec![], build_dir: build };
        let out = root.join("tesis.zip");
        assert_eq!(export(&project, &out).unwrap(), 3);
        // Links count if they stay inside; loops and secrets don't.
        #[cfg(unix)]
        {
            let link = |to: &str, name: &str| std::os::unix::fs::symlink(to, root.join(name)).unwrap();
            link("capítulos/uno.tex", "linked.tex");
            link(".secret", "shown.tex");
            link("/etc/hostname", "outside.tex");
            link(".", "loop");
            let files = visible_files(&root);
            assert!(files.contains(&"linked.tex".into()) && !files.contains(&"shown.tex".into()) && !files.contains(&"outside.tex".into()), "{files:?}");
            assert!(files.len() < 20, "{files:?}");
            for name in ["linked.tex", "shown.tex", "outside.tex", "loop"] {
                fs::remove_file(root.join(name)).unwrap();
            }
        }
        // Exporting again doesn't put the previous .zip inside.
        assert_eq!(export(&project, &out).unwrap(), 3);
        // Checked with an independent reader, when there is one.
        if let Ok(list) = std::process::Command::new("python3").args(["-I", "-c", "import sys,zipfile; z=zipfile.ZipFile(sys.argv[1]); assert z.testzip() is None; print(sorted(z.namelist())); print(z.read('capítulos/uno.tex').decode())"]).arg(&out).env("PYTHONIOENCODING", "utf-8").output() {
            assert_eq!(String::from_utf8_lossy(&list.stdout), "['capítulos/uno.tex', 'main.bbl', 'main.tex']\nAño\n", "{}", String::from_utf8_lossy(&list.stderr));
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
