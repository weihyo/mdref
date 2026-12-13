//! Windows-specific regression coverage for issue #40.

#![expect(
    clippy::unwrap_used,
    reason = "fixture and assertion failures must fail the test"
)]

use std::{
    collections::HashMap,
    fs,
    os::windows::fs::{MetadataExt, symlink_dir, symlink_file},
    path::{Path, PathBuf},
    process::Command,
};

use tempfile::TempDir;

use super::build_directory_path_mappings;
use crate::{NoopProgress, core::util::url_decode_link, mv};

const INDEX_BEFORE: &str = concat!(
    "[Guide](docs/a_real/guide.md#topic)\n",
    "[Directory](docs/a_real)\n",
    "[Root](docs)"
);
const INDEX_AFTER: &str = concat!(
    "[Guide](archive/docs/a_real/guide.md#topic)\n",
    "[Directory](archive/docs/a_real)\n",
    "[Root](archive/docs)"
);
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

struct Fixture {
    temp: TempDir,
    root: PathBuf,
    source: PathBuf,
    destination: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = TempDir::new().unwrap();
        let root = temp.path().join("project");
        let source = root.join("docs");
        let destination = root.join("archive").join("docs");
        fs::create_dir_all(source.join("a_real")).unwrap();
        fs::write(source.join("a_real").join("guide.md"), "# Topic").unwrap();
        fs::write(root.join("index.md"), INDEX_BEFORE).unwrap();
        Self {
            temp,
            root,
            source,
            destination,
        }
    }

    fn assert_mapping(&self) {
        let source = self.source.canonicalize().unwrap();
        let destination = self
            .root
            .canonicalize()
            .unwrap()
            .join("archive")
            .join("docs");
        // Check the whole map, not just the real file's entry. Neither link
        // aliases nor descendants reached through them may be mapped.
        let expected = HashMap::from([
            (source.clone(), destination.clone()),
            (source.join("a_real"), destination.join("a_real")),
            (
                source.join("a_real").join("guide.md"),
                destination.join("a_real").join("guide.md"),
            ),
        ]);
        assert_eq!(
            build_directory_path_mappings(&source, &destination).unwrap(),
            expected
        );
    }

    fn move_and_check(&self) {
        self.assert_mapping();
        let index = self.root.join("index.md");
        mv(
            &self.source,
            &self.destination,
            &self.root,
            true,
            &NoopProgress,
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&index).unwrap(), INDEX_BEFORE);
        assert!(self.source.is_dir());
        assert!(!self.destination.exists());

        mv(
            &self.source,
            &self.destination,
            &self.root,
            false,
            &NoopProgress,
        )
        .unwrap();
        assert!(!self.source.exists());
        assert_eq!(fs::read_to_string(&index).unwrap(), INDEX_AFTER);
        assert_eq!(
            fs::read_to_string(self.destination.join("a_real").join("guide.md")).unwrap(),
            "# Topic"
        );
    }
}

fn assert_reparse_point(path: &Path) {
    assert_ne!(
        fs::symlink_metadata(path).unwrap().file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT,
        0,
        "expected a reparse point at {}",
        path.display()
    );
}

fn assert_preserved_link(fixture: &Fixture, name: &str) {
    let before = fixture.source.join(name);
    assert_reparse_point(&before);
    let target = fs::read_link(&before).unwrap();
    fixture.move_and_check();
    let after = fixture.destination.join(name);
    assert_reparse_point(&after);
    assert_eq!(fs::read_link(after).unwrap(), target);
}

fn create_junction(link: &Path, target: &Path) {
    // Pass paths as environment variables rather than interpolating shell code.
    // New-Item Junction creates a mount-point reparse tag, not a directory symlink.
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            concat!(
                "New-Item -ItemType Junction -Path $env:MDREF_TEST_LINK ",
                "-Target $env:MDREF_TEST_TARGET -ErrorAction Stop | Out-Null"
            ),
        ])
        .env("MDREF_TEST_LINK", link)
        .env("MDREF_TEST_TARGET", target)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "junction creation failed: {output:?}"
    );
    assert_reparse_point(link);
    assert_eq!(link.canonicalize().unwrap(), target.canonicalize().unwrap());
}

#[test]
fn canonical_nested_path_mapping_preserves_absolute_and_relative_links() {
    let fixture = Fixture::new();
    let absolute = fixture.root.join("absolute.md");
    let source = fixture.source.join("a_real").join("guide.md");
    let source_url = source.to_string_lossy().replace('\\', "/");
    let initial = format!("[Absolute](<{source_url}#topic>)");
    fs::write(&absolute, &initial).unwrap();
    mv(
        &fixture.source,
        &fixture.destination,
        &fixture.root,
        true,
        &NoopProgress,
    )
    .unwrap();
    assert_eq!(fs::read_to_string(&absolute).unwrap(), initial);
    fixture.move_and_check();
    let content = fs::read_to_string(&absolute).unwrap();
    let link = content
        .strip_prefix("[Absolute](<")
        .unwrap()
        .strip_suffix("#topic>)")
        .unwrap();
    assert!(!link.starts_with("//%3F/"), "{link}");
    assert!(!link.starts_with("//?/"), "{link}");
    let decoded = url_decode_link(link);
    let path = Path::new(&decoded);
    assert!(path.is_absolute(), "{link}");
    assert_eq!(
        path.canonicalize().unwrap(),
        fixture
            .destination
            .join("a_real")
            .join("guide.md")
            .canonicalize()
            .unwrap()
    );
}

// Libtest cannot dynamically report an ignored test. Keep privilege-dependent
// cases explicitly ignored for normal local runs, and require them in Windows CI.
// Any creation error (including Win32 1314) then fails setup, never passes a test.
#[test]
#[ignore = "requires Windows symbolic-link creation permission; CI runs explicitly"]
fn symlink_dangling_file() {
    let fixture = Fixture::new();
    symlink_file("missing.md", fixture.source.join("broken.md")).unwrap();
    assert_preserved_link(&fixture, "broken.md");
    let moved = fixture.destination.join("broken.md");
    let metadata = fs::symlink_metadata(&moved).unwrap();
    assert!(metadata.file_type().is_symlink());
    assert!(!moved.exists());
}

#[test]
#[ignore = "requires Windows symbolic-link creation permission; CI runs explicitly"]
fn symlink_internal_file_alias() {
    let fixture = Fixture::new();
    symlink_file(
        Path::new("a_real").join("guide.md"),
        fixture.source.join("z_alias.md"),
    )
    .unwrap();
    assert_preserved_link(&fixture, "z_alias.md");
    assert_eq!(
        fs::read_to_string(fixture.destination.join("z_alias.md")).unwrap(),
        "# Topic"
    );
}

#[test]
#[ignore = "requires Windows symbolic-link creation permission; CI runs explicitly"]
fn symlink_dangling_directory() {
    let fixture = Fixture::new();
    symlink_dir("missing-dir", fixture.source.join("broken-dir")).unwrap();
    assert_preserved_link(&fixture, "broken-dir");
    assert!(!fixture.destination.join("broken-dir").exists());
}

#[test]
#[ignore = "requires Windows symbolic-link creation permission; CI runs explicitly"]
fn symlink_internal_directory_alias() {
    let fixture = Fixture::new();
    symlink_dir("a_real", fixture.source.join("z_alias")).unwrap();
    assert_preserved_link(&fixture, "z_alias");
    assert_eq!(
        fs::read_to_string(fixture.destination.join("z_alias").join("guide.md")).unwrap(),
        "# Topic"
    );
}

#[test]
fn junction_internal_alias() {
    let fixture = Fixture::new();
    create_junction(
        &fixture.source.join("z_alias"),
        &fixture.source.join("a_real"),
    );
    // Junction targets are absolute. This fix preserves the reparse point;
    // it does not retarget it when the original target itself is moved.
    assert_preserved_link(&fixture, "z_alias");
}

#[test]
fn junction_dangling() {
    let fixture = Fixture::new();
    let target = fixture.temp.path().join("missing");
    fs::create_dir(&target).unwrap();
    create_junction(&fixture.source.join("broken"), &target);
    fs::remove_dir(&target).unwrap();
    assert_preserved_link(&fixture, "broken");
    assert!(!fixture.destination.join("broken").exists());
}

#[test]
fn junction_external_target_is_not_scanned_or_mapped() {
    let fixture = Fixture::new();
    // The target is outside the scan root, but still inside this test's TempDir.
    let outside = fixture.temp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let outside_file = outside.join("sentinel.md");
    let source = fixture.source.join("a_real").join("guide.md");
    let source_url = source.to_string_lossy().replace('\\', "/");
    let sentinel = format!("[Do not rewrite](<{source_url}>)");
    fs::write(&outside_file, &sentinel).unwrap();
    create_junction(&fixture.source.join("z_external"), &outside);
    assert_preserved_link(&fixture, "z_external");
    assert_eq!(fs::read_to_string(&outside_file).unwrap(), sentinel);
    assert_eq!(
        fixture
            .destination
            .join("z_external")
            .canonicalize()
            .unwrap(),
        outside.canonicalize().unwrap()
    );
}
