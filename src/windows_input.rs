//! Browser drags often provide Unicode URL/text but no CF_HDROP filesystem path.
//! Use the same bounded OLE data reader for explicit Paste and native Drop.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::Cell, ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, sync::mpsc};
use windows::{
    core::{implement, w, Result},
    Win32::{
        Foundation::{HWND, POINTL},
        System::{
            Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
            DataExchange::RegisterClipboardFormatW,
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{
                IDropTarget, IDropTarget_Impl, OleGetClipboard, RegisterDragDrop, ReleaseStgMedium,
                RevokeDragDrop, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE,
            },
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::Shell::{DragQueryFileW, HDROP},
    },
};

#[derive(Debug)]
pub enum Input {
    Text(String),
    Path(PathBuf),
}

fn formats() -> [(u16, bool); 5] {
    unsafe {
        [
            (
                RegisterClipboardFormatW(w!("UniformResourceLocatorW")) as u16,
                true,
            ),
            (15, false), // CF_HDROP takes priority over a file display name.
            (
                RegisterClipboardFormatW(w!("UniformResourceLocator")) as u16,
                false,
            ),
            (13, true), // CF_UNICODETEXT
            (1, false), // CF_TEXT (URLs are ASCII)
        ]
    }
}
fn format(code: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: code,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    }
}
fn read(object: &IDataObject) -> Option<Input> {
    for (code, wide) in formats() {
        // GetData transfers ownership of the medium. Release it even on a bad value.
        unsafe {
            let Ok(mut medium) = object.GetData(&format(code)) else {
                continue;
            };
            let value = if medium.tymed != TYMED_HGLOBAL.0 as u32 {
                None
            } else {
                let handle = medium.u.hGlobal;
                if code == 15 {
                    let drop = HDROP(handle.0);
                    let len = DragQueryFileW(drop, 0, None) as usize;
                    if len == 0 || len > 32768 {
                        None
                    } else {
                        let mut buf = vec![0; len + 1];
                        let used = DragQueryFileW(drop, 0, Some(&mut buf)) as usize;
                        (used > 0)
                            .then(|| Input::Path(PathBuf::from(OsString::from_wide(&buf[..used]))))
                    }
                } else {
                    let size = GlobalSize(handle);
                    if size == 0 || size > 1024 * 1024 {
                        None
                    } else {
                        let ptr = GlobalLock(handle);
                        if ptr.is_null() {
                            None
                        } else {
                            let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), size);
                            let text = if wide {
                                let units: Vec<_> = bytes
                                    .as_chunks::<2>()
                                    .0
                                    .iter()
                                    .map(|x| u16::from_le_bytes(*x))
                                    .take_while(|x| *x != 0)
                                    .collect();
                                String::from_utf16(&units).ok()
                            } else {
                                std::str::from_utf8(
                                    bytes.split(|b| *b == 0).next().unwrap_or_default(),
                                )
                                .ok()
                                .map(str::to_owned)
                            };
                            let _ = GlobalUnlock(handle);
                            text.filter(|s| !s.trim().is_empty()).map(Input::Text)
                        }
                    }
                }
            };
            ReleaseStgMedium(&mut medium);
            if value.is_some() {
                return value;
            }
        }
    }
    None
}
pub fn clipboard() -> anyhow::Result<Input> {
    let object = unsafe { OleGetClipboard() }?;
    read(&object).ok_or_else(|| {
        anyhow::anyhow!("Copy the video link in your browser, then click Paste link.")
    })
}
#[implement(IDropTarget)]
struct Target {
    tx: mpsc::Sender<Input>,
    supported: Cell<bool>,
}

fn allowed(effect: *mut DROPEFFECT, supported: bool) {
    if !effect.is_null() {
        unsafe {
            *effect = if !supported {
                DROPEFFECT_NONE
            } else if (*effect).0 & DROPEFFECT_COPY.0 != 0 {
                DROPEFFECT_COPY
            } else if (*effect).0 & DROPEFFECT_LINK.0 != 0 {
                DROPEFFECT_LINK
            } else {
                DROPEFFECT_NONE
            };
        }
    }
}
#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        obj: Option<&IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        e: *mut DROPEFFECT,
    ) -> Result<()> {
        self.supported.set(obj.is_some_and(|o| {
            formats()
                .iter()
                .any(|(c, _)| unsafe { o.QueryGetData(&format(*c)).is_ok() })
        }));
        allowed(e, self.supported.get());
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        allowed(e, self.supported.get());
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.supported.set(false);
        Ok(())
    }
    fn Drop(
        &self,
        obj: Option<&IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        e: *mut DROPEFFECT,
    ) -> Result<()> {
        let sent = obj.and_then(read).is_some_and(|v| self.tx.send(v).is_ok());
        allowed(e, sent);
        Ok(())
    }
}
pub struct Listener {
    pub rx: mpsc::Receiver<Input>,
    hwnd: HWND,
}
impl Listener {
    pub fn register(window: &impl HasWindowHandle) -> anyhow::Result<Self> {
        let RawWindowHandle::Win32(w) = window.window_handle()?.as_raw() else {
            anyhow::bail!("Expected Windows window")
        };
        let hwnd = HWND(w.hwnd.get() as _);
        let (tx, rx) = mpsc::channel();
        let target: IDropTarget = Target {
            tx,
            supported: Cell::new(false),
        }
        .into();
        // winit has already initialized OLE on this GUI thread. Replace its
        // file-only target and let OLE retain the new target until revocation.
        unsafe {
            let _ = RevokeDragDrop(hwnd);
            RegisterDragDrop(hwnd, &target)?;
        }
        Ok(Self { rx, hwnd })
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        unsafe {
            let _ = RevokeDragDrop(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::{
        Foundation::HANDLE,
        System::{
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
            Memory::{GlobalAlloc, GMEM_MOVEABLE},
            Ole::{OleInitialize, OleUninitialize},
        },
        UI::WindowsAndMessaging::GetDesktopWindow,
    };

    // Explicitly opt in on an isolated desktop. Exercise delayed format conversion
    // and the real clipboard IDataObject as used by the UI and incoming drops.
    unsafe fn put_clipboard(formats: &[(u16, &[u8])]) {
        OpenClipboard(GetDesktopWindow()).unwrap();
        EmptyClipboard().unwrap();
        for (code, bytes) in formats {
            let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
            let data = GlobalLock(handle).cast::<u8>();
            assert!(!data.is_null());
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
            let _ = GlobalUnlock(handle);
            SetClipboardData(u32::from(*code), HANDLE(handle.0)).unwrap();
        }
        CloseClipboard().unwrap();
    }
    fn wide(s: &str) -> Vec<u8> {
        s.encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect()
    }
    #[test]
    #[ignore = "requires a disposable desktop clipboard"]
    fn browser_url_and_explorer_drops() {
        unsafe {
            OleInitialize(None).unwrap();
            {
                let (tx, rx) = mpsc::channel();
                let target: IDropTarget = Target {
                    tx,
                    supported: Cell::new(false),
                }
                .into();
                let link = "https://youtu.be/abcdefghijk";
                for (code, bytes) in [
                    (13, wide(link)),
                    (
                        RegisterClipboardFormatW(w!("UniformResourceLocatorW")) as u16,
                        wide(link),
                    ),
                    (
                        RegisterClipboardFormatW(w!("UniformResourceLocator")) as u16,
                        [link.as_bytes(), &[0]].concat(),
                    ),
                ] {
                    put_clipboard(&[(code, &bytes)]);
                    assert!(matches!(clipboard().unwrap(), Input::Text(s) if s == link));
                    let obj = OleGetClipboard().unwrap();
                    let mut effect = DROPEFFECT_COPY;
                    target
                        .DragEnter(&obj, Default::default(), Default::default(), &mut effect)
                        .unwrap();
                    assert_eq!(effect, DROPEFFECT_COPY);
                    target
                        .Drop(&obj, Default::default(), Default::default(), &mut effect)
                        .unwrap();
                    assert!(matches!(rx.try_recv(), Ok(Input::Text(s)) if s == link));
                }
                let file = r"C:\Room clips\雪.mp4";
                // DROPFILES followed by a double-null-terminated wide path list.
                let mut payload = vec![0u8; 20];
                payload[..4].copy_from_slice(&20u32.to_le_bytes());
                payload[16..20].copy_from_slice(&1u32.to_le_bytes());
                payload.extend(wide(file));
                payload.extend([0, 0]);
                put_clipboard(&[(15, &payload), (13, &wide("display name"))]);
                let obj = OleGetClipboard().unwrap();
                let mut effect = DROPEFFECT_COPY;
                target
                    .Drop(&obj, Default::default(), Default::default(), &mut effect)
                    .unwrap();
                assert!(
                    matches!(rx.try_recv(), Ok(Input::Path(p)) if p == std::path::Path::new(file))
                );
            }
            OleUninitialize();
        }
    }
}
