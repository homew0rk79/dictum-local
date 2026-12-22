//! Launch-at-login through the Windows `Run` key.
//!
//! The startup command quotes the executable path so it works from a directory with spaces.

use anyhow::{Context, Result};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Dictum Local";
/// Started minimised to the tray at login rather than popping the window in the user's face.
const HIDDEN_FLAG: &str = "--hidden";

/// The command Windows should run at login, with the path quoted so spaces survive.
fn select_command(
    override_command: Option<String>,
    executable: impl FnOnce() -> std::io::Result<std::path::PathBuf>,
) -> Result<String> {
    if let Some(command) = override_command.filter(|command| !command.is_empty()) {
        return Ok(command);
    }
    let exe = executable().context("could not resolve the Dictum executable path")?;
    Ok(format!("\"{}\" {HIDDEN_FLAG}", exe.display()))
}

fn launch_command() -> Result<String> {
    // DICTUM_AUTOSTART_COMMAND lets portable launchers supply the full Run command verbatim.
    select_command(
        std::env::var("DICTUM_AUTOSTART_COMMAND").ok(),
        std::env::current_exe,
    )
}

pub fn enable() -> Result<()> {
    let command = launch_command()?;
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(RUN_KEY)
        .context("could not open the Windows startup registry key")?;
    key.set_value(VALUE_NAME, &command)
        .context("could not register Dictum to launch at login")
}

pub fn disable() -> Result<()> {
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_WRITE)
    else {
        return Ok(());
    };
    match key.delete_value(VALUE_NAME) {
        Ok(()) => Ok(()),
        // Already absent is the state we wanted anyway.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).context("could not remove Dictum from launch at login"),
    }
}

/// True when the Run entry matches the expected launcher or executable command.
pub fn is_enabled() -> bool {
    let Ok(expected) = launch_command() else {
        return false;
    };
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_READ)
        .and_then(|key| key.get_value::<String, _>(VALUE_NAME))
        .map(|current| current.eq_ignore_ascii_case(&expected))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launch_command_quotes_paths_so_spaces_survive() {
        for command in [None, Some(String::new())] {
            let selected =
                select_command(command, || Ok(r"C:\Portable Apps\dictum.exe".into())).unwrap();
            assert_eq!(selected, r#""C:\Portable Apps\dictum.exe" --hidden"#);
        }
    }

    #[test]
    fn preserves_the_portable_launcher_command_verbatim() {
        let override_command = r#"  powershell.exe -File "C:\Portable Apps\Launch.ps1"  "#;
        let selected = select_command(Some(override_command.into()), || {
            panic!("launcher needs no exe path")
        })
        .unwrap();
        assert_eq!(selected, override_command);
    }
}
