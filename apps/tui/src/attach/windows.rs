//! The clipboard's picture on Windows, taken through PowerShell and kept as a PNG.

use std::path::Path;

use crate::attach::Pasted;

/// The clipboard's picture, saved as a PNG under `dir`, else its text; why not when it has neither.
pub(crate) fn clipboard(dir: &Path) -> Result<Pasted, String> {
    /// Saves the picture where `RIG_PASTED` says, or prints the text as UTF-8.
    const SCRIPT: &str = "$picture = Get-Clipboard -Format Image; \
         if ($picture) { \
         $picture.Save($env:RIG_PASTED, [Drawing.Imaging.ImageFormat]::Png) } else { \
         [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false); \
         [Console]::Out.Write((Get-Clipboard -Raw)) }";
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let path = dir.join(super::pasted_name("png"));
    let mut powershell = std::process::Command::new("powershell");
    powershell
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("RIG_PASTED", &path);
    let printed = crate::within::within(powershell, std::time::Duration::from_secs(10));
    if path.metadata().is_ok_and(|picture| picture.len() > 0) {
        if path
            .metadata()
            .is_ok_and(|picture| picture.len() > super::MAX_BYTES as u64)
        {
            let _ = std::fs::remove_file(&path);
            return Err("the clipboard's picture is over 8 MB".into());
        }
        return Ok((Some(path), String::new()));
    }
    let text = String::from_utf8(printed.unwrap_or_default()).unwrap_or_default();
    match text.is_empty() {
        true => Err("the clipboard holds no picture and no text".into()),
        false => Ok((None, text)),
    }
}
