//! Asking the player for files with Windows' own dialog, and copying what
//! they pick.

use std::path::{Path, PathBuf};

/// What a dialog asks for.
pub struct Ask {
    pub title: String,
    /// extensions, without the dot
    pub types: Vec<String>,
}

/// The window the dialog belongs to. Ask on the window's own thread.
pub fn owner() -> isize {
    #[cfg(windows)]
    return unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 };
    #[cfg(not(windows))]
    0
}

/// Open the dialog and wait for the answer: use a thread of its own. Empty
/// when the player cancels.
#[cfg(windows)]
pub fn ask(owner: isize, a: &Ask) -> anyhow::Result<Vec<PathBuf>> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH};
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _com = Com;
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
        d.SetTitle(&HSTRING::from(a.title.as_str()))?;
        let spec = a.types.iter().map(|t| format!("*.{t}")).collect::<Vec<_>>().join(";");
        let (name, spec) = (HSTRING::from(spec.replace(';', ", ")), HSTRING::from(spec));
        let filter = [COMDLG_FILTERSPEC { pszName: windows::core::PCWSTR(name.as_ptr()), pszSpec: windows::core::PCWSTR(spec.as_ptr()) }];
        if !a.types.is_empty() {
            d.SetFileTypes(&filter)?;
        }
        // cancelling is an error too
        if d.Show(HWND(owner)).is_err() {
            return Ok(Vec::new());
        }
        let items = d.GetResults()?;
        let mut v = Vec::new();
        for i in 0..items.GetCount()? {
            let p = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            v.push(PathBuf::from(String::from_utf16_lossy(p.as_wide())));
            CoTaskMemFree(Some(p.as_ptr() as _));
        }
        Ok(v)
    }
}

#[cfg(not(windows))]
pub fn ask(_: isize, _: &Ask) -> anyhow::Result<Vec<PathBuf>> {
    Err(anyhow::anyhow!("picking files only works on Windows"))
}

/// Copy `from` into `dir`, under another name when its own is taken by
/// something else. Returns the name.
pub fn copy_into(from: &Path, dir: &Path) -> std::io::Result<String> {
    std::fs::create_dir_all(dir)?;
    let stem = from.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = from.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut name = format!("{stem}{ext}");
    let mut n = 1;
    while dir.join(&name).exists() {
        // picked from the folder itself
        if dir.join(&name).canonicalize().ok() == from.canonicalize().ok() {
            return Ok(name);
        }
        n += 1;
        name = format!("{stem} ({n}){ext}");
    }
    std::fs::copy(from, dir.join(&name))?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_never_replace() {
        let d = std::env::temp_dir().join(format!("comp-files-{}", std::process::id()));
        let to = d.join("to");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.b.gif"), "1").unwrap();
        assert_eq!(copy_into(&d.join("a.b.gif"), &to).unwrap(), "a.b.gif");
        assert_eq!(copy_into(&d.join("a.b.gif"), &to).unwrap(), "a.b (2).gif");
        assert_eq!(copy_into(&to.join("a.b.gif"), &to).unwrap(), "a.b.gif");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
