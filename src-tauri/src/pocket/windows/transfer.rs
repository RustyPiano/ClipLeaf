use super::{data, files::Picture};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr::null_mut,
    rc::Rc,
};
use windows::{
    core::{implement, HRESULT},
    Win32::{
        Foundation::{
            BOOL, COLORREF, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS,
            E_POINTER, HWND, LPARAM, POINT, POINTL, SIZE, S_OK,
        },
        Graphics::Gdi::{
            CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
            HBITMAP,
        },
        System::{
            Com::{CoCreateInstance, IDataObject, CLSCTX_INPROC_SERVER},
            Ole::{
                DoDragDrop, IDropSource, IDropSource_Impl, IDropTarget, IDropTarget_Impl,
                RegisterDragDrop, RevokeDragDrop, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK,
                DROPEFFECT_MOVE, DROPEFFECT_NONE,
            },
            SystemServices::{MK_LBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::{
            Shell::{CLSID_DragDropHelper, IDragSourceHelper, IDropTargetHelper, SHDRAGIMAGE},
            WindowsAndMessaging::EnumChildWindows,
        },
    },
};

#[implement(IDropSource)]
struct Source {
    effect: Rc<Cell<DROPEFFECT>>,
}

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() || keys.0 & MK_RBUTTON.0 != 0 {
            DRAGDROP_S_CANCEL
        } else if keys.0 & MK_LBUTTON.0 == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, effect: DROPEFFECT) -> HRESULT {
        self.effect.set(effect);
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

fn bitmap(image: &image::RgbaImage) -> windows::core::Result<HBITMAP> {
    let (width, height) = image.dimensions();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = null_mut();
    unsafe {
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let target =
            std::slice::from_raw_parts_mut(bits.cast::<u8>(), width as usize * height as usize * 4);
        for (pixel, out) in image.pixels().zip(target.chunks_exact_mut(4)) {
            let [red, green, blue, alpha] = pixel.0;
            let scale = |color: u8| (u32::from(color) * u32::from(alpha) / 255) as u8;
            out.copy_from_slice(&[scale(blue), scale(green), scale(red), alpha]);
        }
        Ok(bitmap)
    }
}

fn show_image(data: &IDataObject, picture: &Picture) -> windows::core::Result<()> {
    let (width, height) = picture.image.dimensions();
    unsafe {
        let helper: IDragSourceHelper =
            CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)?;
        let bitmap = bitmap(&picture.image)?;
        let image = SHDRAGIMAGE {
            sizeDragImage: SIZE {
                cx: width as i32,
                cy: height as i32,
            },
            ptOffset: POINT {
                x: width as i32 / 2,
                y: height as i32 / 2,
            },
            hbmpDragImage: bitmap,
            crColorKey: COLORREF(u32::MAX),
        };
        let result = helper.InitializeFromBitmap(&image, data);
        if result.is_err() {
            let _ = DeleteObject(bitmap);
        }
        result
    }
}

pub fn drag(data: &IDataObject, picture: &Picture, movable: bool) -> bool {
    if let Err(error) = show_image(data, picture) {
        log::warn!("Pocket drag image: {error}");
    }
    let last = Rc::new(Cell::new(DROPEFFECT_NONE));
    let source: IDropSource = Source {
        effect: last.clone(),
    }
    .into();
    let mut effect = DROPEFFECT_NONE;
    let mut allowed = DROPEFFECT_COPY | DROPEFFECT_LINK;
    if movable {
        allowed |= DROPEFFECT_MOVE;
    }
    let result = unsafe { DoDragDrop(data, &source, allowed, &mut effect) };
    result == DRAGDROP_S_DROP && (effect != DROPEFFECT_NONE || last.get() != DROPEFFECT_NONE)
}

pub trait Receiver {
    fn over(&self, point: POINT) -> bool;
    fn leave(&self);
    fn take(&self, point: POINT, data: &IDataObject, movable: bool) -> bool;
}

#[implement(IDropTarget)]
struct Target {
    window: HWND,
    receiver: Rc<dyn Receiver>,
    helper: Option<IDropTargetHelper>,
    accepted: Cell<bool>,
    data: RefCell<Option<IDataObject>>,
}

impl Target {
    fn effect(&self, point: POINT, offered: DROPEFFECT) -> DROPEFFECT {
        if !self.accepted.get() || !self.receiver.over(point) {
            return DROPEFFECT_NONE;
        }
        [DROPEFFECT_COPY, DROPEFFECT_LINK]
            .into_iter()
            .find(|choice| offered.0 & choice.0 != 0)
            .unwrap_or(DROPEFFECT_NONE)
    }
}

fn spot(point: &POINTL) -> POINT {
    POINT {
        x: point.x,
        y: point.y,
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Option<&IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let data = data.ok_or(E_POINTER)?;
        self.accepted.set(data::accepts(data));
        *self.data.borrow_mut() = Some(data.clone());
        let point = spot(point);
        unsafe {
            *effect = self.effect(point, *effect);
            if let Some(helper) = &self.helper {
                helper.DragEnter(self.window, data, &point, *effect)?;
            }
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let point = spot(point);
        unsafe {
            *effect = self.effect(point, *effect);
            if let Some(helper) = &self.helper {
                helper.DragOver(&point, *effect)?;
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        self.data.borrow_mut().take();
        self.receiver.leave();
        if let Some(helper) = &self.helper {
            unsafe { helper.DragLeave() }?;
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Option<&IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let data = data.ok_or(E_POINTER)?;
        self.data.borrow_mut().take();
        let point = spot(point);
        unsafe {
            let movable = (*effect).0 & DROPEFFECT_MOVE.0 != 0;
            *effect = self.effect(point, *effect);
            if let Some(helper) = &self.helper {
                helper.Drop(data, &point, *effect)?;
            }
            if *effect == DROPEFFECT_NONE || !self.receiver.take(point, data, movable) {
                *effect = DROPEFFECT_NONE;
            }
        }
        self.receiver.leave();
        Ok(())
    }
}

unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
    unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(window);
    true.into()
}

pub fn receive(window: HWND, receiver: Rc<dyn Receiver>) -> Result<(), String> {
    let mut windows = vec![window];
    unsafe {
        let _ = EnumChildWindows(window, Some(collect), LPARAM(&raw mut windows as isize));
    }
    let mut registered = 0;
    for child in windows {
        let helper = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) };
        let target: IDropTarget = Target {
            window,
            receiver: receiver.clone(),
            helper: helper.ok(),
            accepted: Cell::new(false),
            data: RefCell::new(None),
        }
        .into();
        let _ = unsafe { RevokeDragDrop(child) };
        if unsafe { RegisterDragDrop(child, &target) }.is_ok() {
            registered += 1;
        }
    }
    if registered == 0 {
        return Err("Pocket cannot receive drops".into());
    }
    Ok(())
}
