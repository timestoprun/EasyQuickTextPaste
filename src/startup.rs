use std::env;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, WIN32_ERROR,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW,
};
use windows_sys::w;

const RUN_KEY: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: *const u16 = w!("EasyQuickTextPaste");
const MAX_RUN_COMMAND: usize = 260;

/// Registry change to roll back if saving the application's settings fails.
pub struct StartupChange(Option<Rollback>);

struct Rollback {
    key: RegistryKey,
    previous: Option<RegistryValue>,
    applied: Option<RegistryValue>,
}

impl StartupChange {
    pub fn apply(enabled: bool) -> io::Result<Self> {
        let applied = if enabled {
            Some(startup_command(&env::current_exe()?)?)
        } else {
            None
        };
        let Some(key) = RegistryKey::open(enabled)? else {
            return Ok(Self(None));
        };
        Self::apply_to(key, applied)
    }

    fn apply_to(key: RegistryKey, applied: Option<RegistryValue>) -> io::Result<Self> {
        let previous = key.read()?;
        if previous == applied {
            return Ok(Self(None));
        }
        key.write(applied.as_ref())?;
        Ok(Self(Some(Rollback {
            key,
            previous,
            applied,
        })))
    }

    pub fn restore(self) -> io::Result<()> {
        let Some(rollback) = self.0 else {
            return Ok(());
        };
        let current = rollback.key.read()?;
        if current == rollback.previous {
            return Ok(());
        }
        if current != rollback.applied {
            return Err(io::Error::other(
                "The startup entry changed before rollback",
            ));
        }
        rollback.key.write(rollback.previous.as_ref())
    }
}

#[derive(PartialEq, Eq)]
struct RegistryValue {
    kind: REG_VALUE_TYPE,
    bytes: Vec<u8>,
}

fn startup_command(executable: &Path) -> io::Result<RegistryValue> {
    let units = "\""
        .encode_utf16()
        .chain(executable.as_os_str().encode_wide())
        .chain("\" --startup".encode_utf16())
        .collect::<Vec<_>>();
    if units.len() > MAX_RUN_COMMAND {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The Windows startup command exceeds 260 UTF-16 units. Move the executable to a shorter path.",
        ));
    }
    Ok(RegistryValue {
        kind: REG_SZ,
        bytes: units
            .into_iter()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect(),
    })
}

struct RegistryKey(HKEY);

impl RegistryKey {
    fn open(create_if_missing: bool) -> io::Result<Option<Self>> {
        let mut handle = null_mut();
        let access = KEY_QUERY_VALUE | KEY_SET_VALUE;
        let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, access, &mut handle) };
        match status {
            ERROR_SUCCESS => return Ok(Some(Self(handle))),
            ERROR_FILE_NOT_FOUND if !create_if_missing => return Ok(None),
            ERROR_FILE_NOT_FOUND => {}
            _ => return Err(io::Error::from_raw_os_error(status as i32)),
        }
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                access,
                null(),
                &mut handle,
                null_mut(),
            )
        };
        check(status)?;
        Ok(Some(Self(handle)))
    }

    fn read(&self) -> io::Result<Option<RegistryValue>> {
        let mut bytes = vec![0; 2 * (MAX_RUN_COMMAND + 1)];
        for _ in 0..4 {
            let mut length = bytes.len() as u32;
            let mut kind = 0;
            let status = unsafe {
                RegQueryValueExW(
                    self.0,
                    VALUE_NAME,
                    null(),
                    &mut kind,
                    bytes.as_mut_ptr(),
                    &mut length,
                )
            };
            match status {
                ERROR_SUCCESS => {
                    bytes.truncate(length as usize);
                    return Ok(Some(RegistryValue { kind, bytes }));
                }
                ERROR_FILE_NOT_FOUND => return Ok(None),
                ERROR_MORE_DATA => bytes.resize(length as usize, 0),
                _ => return Err(io::Error::from_raw_os_error(status as i32)),
            }
        }
        Err(io::Error::from_raw_os_error(ERROR_MORE_DATA as i32))
    }

    fn write(&self, value: Option<&RegistryValue>) -> io::Result<()> {
        match value {
            Some(value) => check(unsafe {
                RegSetValueExW(
                    self.0,
                    VALUE_NAME,
                    0,
                    value.kind,
                    value.bytes.as_ptr(),
                    value.bytes.len() as u32,
                )
            }),
            None => match unsafe { RegDeleteValueW(self.0, VALUE_NAME) } {
                ERROR_FILE_NOT_FOUND => Ok(()),
                status => check(status),
            },
        }
    }
}

impl Drop for RegistryKey {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn check(status: WIN32_ERROR) -> io::Result<()> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use windows_sys::Win32::System::Registry::{
        REG_OPENED_EXISTING_KEY, REG_OPTION_VOLATILE, RegDeleteKeyW,
    };

    struct TestKey(Vec<u16>);

    impl TestKey {
        fn new() -> io::Result<(Self, RegistryKey)> {
            static SEQUENCE: AtomicU32 = AtomicU32::new(0);
            loop {
                let number = SEQUENCE.fetch_add(1, Ordering::Relaxed);
                let name = crate::wide(&format!(
                    r"Software\EasyQuickTextPasteTest-{}-{number}",
                    std::process::id()
                ));
                let mut handle = null_mut();
                let mut disposition = 0;
                check(unsafe {
                    RegCreateKeyExW(
                        HKEY_CURRENT_USER,
                        name.as_ptr(),
                        0,
                        null(),
                        REG_OPTION_VOLATILE,
                        KEY_QUERY_VALUE | KEY_SET_VALUE,
                        null(),
                        &mut handle,
                        &mut disposition,
                    )
                })?;
                let key = RegistryKey(handle);
                if disposition != REG_OPENED_EXISTING_KEY {
                    return Ok((Self(name), key));
                }
            }
        }

        fn open(&self) -> io::Result<RegistryKey> {
            let mut handle = null_mut();
            check(unsafe {
                RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    self.0.as_ptr(),
                    0,
                    KEY_QUERY_VALUE | KEY_SET_VALUE,
                    &mut handle,
                )
            })?;
            Ok(RegistryKey(handle))
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, self.0.as_ptr()) };
        }
    }

    #[test]
    fn quotes_the_executable_and_appends_the_startup_flag() -> io::Result<()> {
        let command = startup_command(Path::new(r"C:\Jax 工具\EasyQuickTextPaste.exe"))?;
        let expected: Vec<u8> = "\"C:\\Jax 工具\\EasyQuickTextPaste.exe\" --startup\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(command.kind, REG_SZ);
        assert_eq!(command.bytes, expected);
        Ok(())
    }

    #[test]
    fn command_limit_counts_quotes_and_startup_argument() -> io::Result<()> {
        let accepted = "x".repeat(MAX_RUN_COMMAND - "\"\" --startup".len());
        let command = startup_command(Path::new(&accepted))?;
        assert_eq!(command.bytes.len(), 2 * (MAX_RUN_COMMAND + 1));
        let rejected = accepted + "x";
        let result = startup_command(Path::new(&rejected));
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidInput));
        Ok(())
    }

    #[test]
    fn enables_disables_and_rolls_back_in_an_isolated_registry_key() -> io::Result<()> {
        let (test_key, readback) = TestKey::new()?;
        let exe = Path::new(r"C:\程式工具\EasyQuickTextPaste.exe");
        let expected = startup_command(exe)?;

        assert!(readback.read()?.is_none());
        let enabled = StartupChange::apply_to(test_key.open()?, Some(startup_command(exe)?))?;
        assert!(readback.read()?.as_ref() == Some(&expected));
        enabled.restore()?;
        assert!(readback.read()?.is_none());

        drop(StartupChange::apply_to(
            test_key.open()?,
            Some(startup_command(exe)?),
        )?);
        let disabled = StartupChange::apply_to(test_key.open()?, None)?;
        assert!(readback.read()?.is_none());
        disabled.restore()?;
        assert!(readback.read()?.as_ref() == Some(&expected));

        drop(StartupChange::apply_to(test_key.open()?, None)?);
        assert!(readback.read()?.is_none());
        Ok(())
    }
}
