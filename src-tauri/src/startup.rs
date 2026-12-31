//! Opening OpenRack when the PC starts: one entry in the person's own list of Windows, and nothing else.

use std::ffi::OsString;
use winreg::{enums::*, RegKey, RegValue};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Windows keeps what was turned off in the Task Manager or in its Settings.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// Tells that Windows opened it, and not the person.
pub const FLAG: &str = "--startup";

fn key(path: &str) -> std::io::Result<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(path, KEY_READ | KEY_WRITE)
}

/// Windows writes an odd number first when the entry is off.
fn allowed(v: Option<&RegValue>) -> bool {
    v.and_then(|v| v.bytes.first()).is_none_or(|b| b % 2 == 0)
}

pub fn is_on(name: &str) -> bool {
    let listed = key(RUN).is_ok_and(|k| k.get_raw_value(name).is_ok());
    listed && allowed(key(APPROVED).and_then(|k| k.get_raw_value(name)).ok().as_ref())
}

pub fn set(name: &str, on: bool) -> std::io::Result<()> {
    let (run, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
    if on {
        let mut line = OsString::from("\"");
        line.push(std::env::current_exe()?);
        line.push("\" ");
        line.push(FLAG);
        run.set_value(name, &line)?;
    } else if run.get_raw_value(name).is_ok() {
        run.delete_value(name)?;
    }
    // What was said in the Task Manager no longer counts.
    if let Ok(k) = key(APPROVED) {
        let _ = k.delete_value(name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_the_task_manager() {
        let v = |b: u8| RegValue { bytes: vec![b, 0, 0, 0].into(), vtype: REG_BINARY };
        assert!(allowed(None) && allowed(Some(&v(2))) && allowed(Some(&v(6))));
        assert!(!allowed(Some(&v(3))) && !allowed(Some(&v(1))));
    }
}
