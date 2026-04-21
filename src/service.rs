use anyhow::{Context, Result, bail};
use std::path::PathBuf;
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

pub fn install(interval_seconds: u64) -> Result<()> {
    let exe = std::env::current_exe().context("cannot determine current executable path")?;
    let exe_str = exe
        .to_str()
        .context("executable path is not valid UTF-8")?;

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
        <string>{exe_str}</string>
        <string>scan</string>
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
        stdout = stdout_log.display(),
        stderr = stderr_log.display(),
    );

    std::fs::write(&plist_path, plist)
        .with_context(|| format!("failed to write plist: {}", plist_path.display()))?;

    // Unload first if already loaded, to refresh.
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
        "installed LaunchAgent {LABEL} (every {} min)",
        interval_seconds / 60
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

    let _ = Command::new("launchctl")
        .arg("unload")
        .arg(&plist_path)
        .status();

    std::fs::remove_file(&plist_path)
        .with_context(|| format!("failed to remove plist: {}", plist_path.display()))?;

    output::success(format!("uninstalled LaunchAgent {LABEL}"));
    Ok(())
}
