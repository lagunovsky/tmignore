use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::output;
use crate::paths;

const LABEL: &str = "com.tmignore.agent";

pub fn plist_path() -> Result<PathBuf> {
    let home = paths::home()?;
    Ok(home
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{LABEL}.plist")))
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn human_interval(seconds: u64) -> String {
    if seconds.is_multiple_of(3600) {
        format!("{} h", seconds / 3600)
    } else if seconds.is_multiple_of(60) {
        format!("{} min", seconds / 60)
    } else {
        format!("{seconds} s")
    }
}

/// True for binaries under `<crate>/target/...` — build artefacts that
/// `cargo clean` (or tools like Mole that purge `target/`) remove at will.
fn is_cargo_build_output(exe: &Path) -> bool {
    exe.ancestors().any(|dir| {
        dir.file_name().is_some_and(|n| n == "target")
            && dir
                .parent()
                .is_some_and(|crate_dir| crate_dir.join("Cargo.toml").exists())
    })
}

pub fn install(interval_seconds: u64, config_path: Option<&Path>) -> Result<()> {
    let exe = std::env::current_exe().context("cannot determine current executable path")?;
    if is_cargo_build_output(&exe) {
        bail!(
            "refusing to install from a cargo build directory ({}): `cargo clean` or a \
             disk cleaner will delete the binary and the agent stops running. \
             Run `cargo install --path .` and then `tmignore install`.",
            exe.display()
        );
    }
    let exe_str = exe.to_str().context("executable path is not valid UTF-8")?;

    // The agent runs with its own cwd, so a relative --config must be made
    // absolute before it goes into the plist.
    let config_args = match config_path {
        Some(p) => {
            let abs = std::fs::canonicalize(p)
                .with_context(|| format!("cannot resolve config path: {}", p.display()))?;
            format!(
                "\n        <string>--config</string>\n        <string>{}</string>",
                xml_escape(&abs.display().to_string())
            )
        }
        None => String::new(),
    };

    let plist_path = plist_path()?;
    if let Some(parent) = plist_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let log_dir = paths::config_dir()?.join("logs");
    std::fs::create_dir_all(&log_dir)?;
    let stdout_log = log_dir.join("tmignore.out.log");
    let stderr_log = log_dir.join("tmignore.err.log");

    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe_esc}</string>
        <string>scan</string>{config_args}
    </array>
    <key>StartInterval</key>
    <integer>{interval_seconds}</integer>
    <key>RunAtLoad</key>
    <true/>
    <key>StandardOutPath</key>
    <string>{stdout}</string>
    <key>StandardErrorPath</key>
    <string>{stderr}</string>
    <key>ProcessType</key>
    <string>Background</string>
    <key>LowPriorityIO</key>
    <true/>
    <key>Nice</key>
    <integer>10</integer>
</dict>
</plist>
"#,
        exe_esc = xml_escape(exe_str),
        stdout = xml_escape(&stdout_log.display().to_string()),
        stderr = xml_escape(&stderr_log.display().to_string()),
    );

    std::fs::write(&plist_path, plist)
        .with_context(|| format!("failed to write plist: {}", plist_path.display()))?;

    // Unload first if already loaded, to refresh.
    #[expect(
        clippy::let_underscore_must_use,
        reason = "fails when it isn't loaded, as on a first install"
    )]
    let _ = Command::new("launchctl")
        .arg("unload")
        .arg(&plist_path)
        .output();

    let status = Command::new("launchctl")
        .arg("load")
        .arg(&plist_path)
        .status()
        .context("failed to run launchctl load")?;
    if !status.success() {
        bail!("launchctl load failed for {}", plist_path.display());
    }

    output::success(format!(
        "installed LaunchAgent {LABEL} (every {})",
        human_interval(interval_seconds)
    ));
    output::dim(format!("plist: {}", plist_path.display()));
    output::dim(format!("logs:  {}", log_dir.display()));
    Ok(())
}

pub fn uninstall() -> Result<()> {
    let plist_path = plist_path()?;
    if !plist_path.exists() {
        output::warn(format!("plist not found: {}", plist_path.display()));
        return Ok(());
    }

    #[expect(
        clippy::let_underscore_must_use,
        reason = "fails when it isn't loaded, and it goes away with the plist"
    )]
    let _ = Command::new("launchctl")
        .arg("unload")
        .arg(&plist_path)
        .status();

    std::fs::remove_file(&plist_path)
        .with_context(|| format!("failed to remove plist: {}", plist_path.display()))?;

    output::success(format!("uninstalled LaunchAgent {LABEL}"));
    Ok(())
}
