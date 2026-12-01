pub const CLSID_STRING: &str = "{0C372C5E-0708-45DE-BBFB-A4B5B91B7957}";
pub const DLL_FILE_NAME: &str = "workbee_shell.dll";

#[cfg(windows)]
extern crate windows_core;

#[cfg(windows)]
mod command;
#[cfg(windows)]
pub use command::serve_command;
#[cfg(windows)]
mod windows;

pub mod entries;
