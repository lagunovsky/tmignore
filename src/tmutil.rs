use anyhow::{Context, Result};
use std::path::Path;
use std::process::Command;

/// Xattr key Time Machine reads to decide whether to back up a path.
/// Set by `tmutil addexclusion` (without `-p`); also honoured by Duplicacy,
/// Borg, restic, pnpm, etc.
const XATTR_KEY: &str = "com.apple.metadata:com_apple_backup_excludeItem";

/// Binary plist containing a single ASCII string `"com.apple.backupd"` —
/// the exact value `tmutil addexclusion` writes. Captured from
/// `xattr -xp` on a known-excluded directory.
const XATTR_VALUE: &[u8] = &[
    0x62, 0x70, 0x6c, 0x69, 0x73, 0x74, 0x30, 0x30, // "bplist00"
    0x5f, 0x10, 0x11, // string marker, length 0x11 (17)
    0x63, 0x6f, 0x6d, 0x2e, 0x61, 0x70, 0x70, 0x6c, 0x65, 0x2e, 0x62, 0x61, 0x63, 0x6b, 0x75, 0x70,
    0x64, // "com.apple.backupd"
    0x08, // offset table: object 0 at offset 0x08
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
    0x01, // trailer: unused/sort, int size 1, ref size 1
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, // num objects = 1
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // top object = 0
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1c, // offset table at 0x1c
];

/// Check whether a path is excluded from Time Machine (xattr-based).
/// Equivalent to what `tmutil isexcluded` reports for the default (non-`-p`)
/// exclusions. Does not detect sticky/path-based exclusions from
/// `/Library/Preferences/com.apple.TimeMachine.plist` — those require sudo
/// and aren't what this tool manages.
pub fn is_excluded(path: &Path) -> Result<bool> {
    match xattr::get(path, XATTR_KEY) {
        Ok(Some(_)) => Ok(true),
        Ok(None) => Ok(false),
        Err(e) => Err(e).with_context(|| format!("getxattr {}", path.display())),
    }
}

/// Exclude a path from Time Machine by writing the xattr directly.
/// ~1000× faster than `tmutil addexclusion`, which internally goes through
/// an XPC call to `backupd` with a ~10-second fixed latency per call. The
/// xattr is read by backupd at scan time on the next backup pass, so the
/// exclusion takes effect at the next backup — same as `tmutil`.
pub fn add_exclusion(path: &Path) -> Result<()> {
    match xattr::set(path, XATTR_KEY, XATTR_VALUE) {
        Ok(()) => Ok(()),
        // App Management (macOS 13+) blocks changes to app bundles, xattrs
        // included, for anything not allowed to manage apps.
        Err(e)
            if e.kind() == std::io::ErrorKind::PermissionDenied
                && path.extension().is_some_and(|ext| ext == "app") =>
        {
            Err(e).with_context(|| {
                format!(
                    "setxattr {}: macOS protects app bundles; exclude the folder that holds \
                     them, or allow TMIgnore in Privacy & Security → App Management",
                    path.display()
                )
            })
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Err(e).with_context(|| {
            format!(
                "no permission to exclude {}: it belongs to the system or another user, \
                     or is read-only",
                path.display()
            )
        }),
        Err(e) => Err(e).with_context(|| format!("setxattr {}", path.display())),
    }
}

/// Remove a Time Machine exclusion (clears the xattr).
pub fn remove_exclusion(path: &Path) -> Result<()> {
    match xattr::remove(path, XATTR_KEY) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("removexattr {}", path.display())),
    }
}

/// Fallback: call `tmutil addexclusion` via shell. Unused in normal flow —
/// kept for diagnostics should the direct xattr approach ever get rejected
/// by a future macOS version. Slow (~10s/call).
#[allow(dead_code)]
pub fn add_exclusion_via_tmutil(path: &Path) -> Result<()> {
    let output = Command::new("tmutil")
        .arg("addexclusion")
        .arg(path)
        .output()
        .context("failed to run tmutil addexclusion")?;
    if !output.status.success() {
        anyhow::bail!(
            "tmutil addexclusion {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

/// Directory size in bytes (via `du -sk` — 1KB blocks).
/// Returns None on error — size is non-critical for the main flow.
pub fn dir_size_bytes(path: &Path) -> Option<u64> {
    let output = Command::new("du").arg("-sk").arg(path).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let kb_str = stdout.split_whitespace().next()?;
    let kb: u64 = kb_str.parse().ok()?;
    Some(kb * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference value written by `tmutil addexclusion` is 61 bytes:
    /// 8 (header) + 3 (string marker) + 17 (string) + 1 (offset table)
    /// + 32 (trailer).
    #[test]
    fn xattr_value_matches_tmutil_layout() {
        assert_eq!(XATTR_VALUE.len(), 61);
        assert!(XATTR_VALUE.starts_with(b"bplist00"));
        assert_eq!(&XATTR_VALUE[11..28], b"com.apple.backupd");
        // Offset table (one entry: object 0 at offset 8) lives at 0x1c,
        // and the trailer's offset_table_offset points back at it.
        assert_eq!(XATTR_VALUE[0x1c], 0x08);
        assert_eq!(XATTR_VALUE[60], 0x1c);
    }
}
