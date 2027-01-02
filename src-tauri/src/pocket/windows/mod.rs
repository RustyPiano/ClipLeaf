mod data;
mod files;
mod items;
mod main_thread;
mod place;
mod transfer;
mod watcher;

use super::cache::Stored;
use super::{
    view::{
        PocketAction, PocketNotice, PocketPicture, PocketRect, PocketSend, PocketState,
        PocketTarget,
    },
    Config,
};
use crate::{drag_out::watchdog, paste::clipboard_sequence, window, AppState};
use data::Incoming;
use files::Picture;
use items::{Cache, Content, Item, Output};
use main_thread::{run, run_after};
use place::{Screen, EDGE, HOME, SIDE};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::{atomic::Ordering, Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use transfer::Receiver;
use uuid::Uuid;
use watcher::{Signal, Watcher, OWN_DRAG};
use windows::Win32::{
    Foundation::{HWND, POINT},
    System::{
        Com::IDataObject,
        Ole::{OleFlushClipboard, OleSetClipboard},
    },
    UI::WindowsAndMessaging::{
        MsgWaitForMultipleObjectsEx, PeekMessageW, MSG, MWMO_INPUTAVAILABLE, PM_NOREMOVE,
        PM_QS_SENDMESSAGE, QS_SENDMESSAGE,
    },
};

pub const WINDOW_LABEL: &str = "pocket";
const CREATING_MS: u64 = 50;
const FADE_MS: u64 = 200;
const LAYOUT_MS: u64 = 500;
const DRAG_END_MS: u64 = 250;
const NOTICE_MS: u64 = 1400;
const SENT_MS: u64 = 900;
const FAILED_MS: u64 = 2500;
const ARRIVAL_MS: u64 = 20_000;
const INTRO_MS: u64 = 8000;
const PICTURE_SIDE: f64 = 98.0;

struct Pocket {
    app: AppHandle,
    cache: Cache,
    watcher: Option<Watcher>,
    window: Option<isize>,
    scale: f64,
    card: PocketRect,
    phone_rect: Option<PocketRect>,
    rects: Vec<PocketRect>,
    shapes: u64,
    items: Vec<Item>,
    last: Vec<Item>,
    last_arrived: bool,
    sending: Vec<Item>,
    direct: bool,
    stay: u64,
    introduced: bool,
    disables_on_close: bool,
    arrival_timer: u64,
    waiting: bool,
    hovering: bool,
    send_id: Option<String>,
    sent: Vec<String>,
    phone_took: bool,
    copying: bool,
    notices: u64,
    creating: bool,
    dragging: bool,
    state: PocketState,
}

static POCKET: Mutex<Option<Pocket>> = Mutex::new(None);

impl Pocket {
    fn snapshot(&mut self) -> PocketState {
        self.state.revision += 1;
        self.state.entries = self.items.iter().map(Item::entry).collect();
        self.state.clone()
    }

    fn english(&self) -> bool {
        self.state.locale == "en"
    }

    fn set_phone_shown(&mut self, shown: bool) {
        self.state.phone_shown = shown && self.state.phone.is_some() && self.state.shown;
    }

    fn reset_send(&mut self) -> Option<String> {
        let active = self.state.send == PocketSend::Sending;
        self.state.send = PocketSend::Ready;
        self.state.progress = 0;
        self.sent.clear();
        self.sending.clear();
        self.send_id.take().filter(|_| active)
    }

    fn clear(&mut self) {
        self.items.clear();
        self.card = HOME;
        self.phone_rect = None;
        self.rects = vec![HOME];
        self.state.source = None;
        self.state.arrival = None;
        self.state.notice = None;
        self.state.target = PocketTarget::None;
        self.state.dragged.clear();
    }

    fn add(&mut self, incoming: Vec<Item>, arrival: Option<(f64, f64)>, source: Option<String>) {
        if !self.items.is_empty() && self.state.source != source {
            self.state.source = None;
        } else {
            self.state.source = source;
        }
        for item in incoming {
            self.items.retain(|old| !old.is_same(&item));
            self.items.push(item);
        }
        self.state.arrival = arrival;
    }

    fn take_out(&mut self, ids: &[String]) -> bool {
        let (leaving, staying) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|item| ids.contains(&item.id));
        self.items = staying;
        self.remember(leaving);
        self.state.source = None;
        self.items.is_empty()
    }

    fn remember(&mut self, items: Vec<Item>) {
        self.last = items;
        self.last_arrived = false;
    }

    fn untouched(&self) -> bool {
        !self.state.shown || self.waiting
    }

    fn touch(&mut self) {
        self.arrival_timer += 1;
        self.waiting = false;
    }
}

fn with<T>(action: impl FnOnce(&mut Pocket) -> T) -> Option<T> {
    POCKET.lock().unwrap().as_mut().map(action)
}

fn change<T>(action: impl FnOnce(&mut Pocket) -> T) -> Option<T> {
    let (app, state, recoverable, result) = with(|pocket| {
        let result = action(pocket);
        (
            pocket.app.clone(),
            pocket.snapshot(),
            pocket.last.len(),
            result,
        )
    })?;
    if let Err(error) = app.emit_to(WINDOW_LABEL, "pocket", state) {
        log::error!("Pocket state: {error}");
    }
    super::set_recoverable(&app, recoverable);
    Some(result)
}

pub(super) fn start(app: &AppHandle, config: Config) -> tauri::Result<()> {
    main_thread::prepare().map_err(|e| tauri::Error::Anyhow(e.into()))?;
    let cache = Cache::new(config.cache_dir.clone(), config.copy_from.clone());
    *POCKET.lock().unwrap() = Some(Pocket {
        app: app.clone(),
        cache,
        watcher: None,
        window: None,
        scale: 1.0,
        card: HOME,
        phone_rect: None,
        rects: vec![HOME],
        shapes: 0,
        items: Vec::new(),
        last: Vec::new(),
        last_arrived: false,
        sending: Vec::new(),
        direct: false,
        stay: ARRIVAL_MS,
        introduced: config.introduced,
        disables_on_close: false,
        arrival_timer: 0,
        waiting: false,
        hovering: false,
        send_id: None,
        sent: Vec::new(),
        phone_took: false,
        copying: false,
        notices: 0,
        creating: false,
        dragging: false,
        state: PocketState {
            revision: 0,
            visit: 0,
            shown: false,
            intro: false,
            from_left: true,
            locale: config.locale.clone(),
            area: PocketRect::default(),
            entries: Vec::new(),
            dragged: Vec::new(),
            arrival: None,
            source: None,
            target: PocketTarget::None,
            notice: None,
            phone: config.phone.clone(),
            phone_shown: false,
            send: PocketSend::Ready,
            progress: 0,
        },
    });
    apply(config);
    Ok(())
}

pub(super) fn update(app: &AppHandle) {
    let app = app.clone();
    run(move || match super::config(&app) {
        Ok(config) => apply(config),
        Err(error) => log::error!("Pocket configuration: {error}"),
    });
}

fn apply(config: Config) {
    let Config {
        enabled,
        introduced,
        locale,
        phone,
        cache_dir,
        copy_from,
    } = config;
    let watching = with(|pocket| pocket.watcher.is_some()).unwrap_or(false);
    if enabled && !watching {
        match Watcher::start(|signal| run(move || drag_signal(signal))) {
            Ok(watcher) => {
                with(|pocket| pocket.watcher = Some(watcher));
            }
            Err(error) => log::error!("Pocket: {error}"),
        }
    }
    if !enabled {
        with(|pocket| pocket.watcher.take());
        cancel_send();
        dismiss();
        change(|pocket| pocket.last.clear());
    }
    let lost = change(|pocket| {
        let lost = pocket.state.phone.is_some() && phone.is_none();
        pocket.cache = Cache::new(cache_dir, copy_from);
        pocket.introduced |= introduced;
        pocket.state.locale = locale;
        pocket.state.phone = phone;
        (lost, pocket.send_id.clone(), pocket.items.is_empty())
    });
    match lost {
        Some((true, Some(id), _)) => send_ended(&id, PocketSend::Failed),
        Some((true, None, empty)) => {
            change(|pocket| pocket.state.phone_shown = false);
            if empty {
                dismiss();
            }
        }
        _ => {}
    }
}

pub fn stop() {
    POCKET.lock().unwrap().take();
}

fn pocket_window() -> Result<isize, String> {
    let (app, existing) = with(|pocket| (pocket.app.clone(), pocket.window))
        .ok_or_else(|| "Pocket is not running".to_string())?;
    if let Some(window) = existing {
        return Ok(window);
    }
    with(|pocket| pocket.creating = true);
    let created = window::floating_window(&app, WINDOW_LABEL, place::WIDTH, place::HEIGHT, true);
    with(|pocket| pocket.creating = false);
    let created = created?;
    let handle = created.hwnd().map_err(|e| e.to_string())?.0;
    transfer::receive(HWND(handle), Rc::new(Drops))?;
    let handle = handle as isize;
    place::float(handle);
    with(|pocket| pocket.window = Some(handle));
    Ok(handle)
}

fn creating() -> bool {
    with(|pocket| pocket.creating).unwrap_or(false)
}

fn drag_signal(signal: Signal) {
    match signal {
        Signal::Started => {
            with(|pocket| pocket.dragging = true);
            if creating() {
                return;
            }
            if let Err(error) = pocket_window() {
                log::error!("Create Pocket: {error}");
            }
        }
        Signal::Shaken(point) => summon(point),
        Signal::Ended => {
            with(|pocket| pocket.dragging = false);
            run_after(DRAG_END_MS, || {
                let next = change(|pocket| {
                    let ready = pocket.state.send == PocketSend::Ready;
                    if pocket.state.notice.is_some()
                        || !(ready || pocket.state.send == PocketSend::Sending)
                        || !pocket.state.shown
                    {
                        return None;
                    }
                    if ready && !OWN_DRAG.load(Ordering::SeqCst) {
                        pocket.set_phone_shown(false);
                    }
                    pocket
                        .items
                        .is_empty()
                        .then_some(pocket.state.intro && ready)
                });
                match next.flatten() {
                    Some(true) => wait(INTRO_MS),
                    Some(false) => dismiss(),
                    None => {}
                }
            });
        }
    }
}

fn physical(value: (f64, f64), scale: f64) -> POINT {
    POINT {
        x: (value.0 * scale).round() as i32,
        y: (value.1 * scale).round() as i32,
    }
}

fn area_in_window(screen: &Screen, origin: POINT) -> PocketRect {
    PocketRect {
        x: screen.area.x - f64::from(origin.x) / screen.scale,
        y: screen.area.y - f64::from(origin.y) / screen.scale,
        ..screen.area
    }
}

fn open_at(window: isize, card: (f64, f64), screen: &Screen, from_left: bool, intro: bool) {
    let origin = physical((card.0 - HOME.x, card.1 - HOME.y), screen.scale);
    change(|pocket| {
        pocket.clear();
        pocket.shapes += 1;
        pocket.scale = screen.scale;
        pocket.state.shown = true;
        pocket.state.visit += 1;
        pocket.hovering = false;
        pocket.state.from_left = from_left;
        pocket.state.intro = intro;
        pocket.state.area = area_in_window(screen, origin);
    });
    place::shape(window, screen.scale, &[HOME]);
    place::show(window, origin, screen.scale);
}

fn summon(point: POINT) {
    if with(|pocket| pocket.dragging) != Some(true) {
        return;
    }
    if creating() {
        return run_after(CREATING_MS, move || summon(point));
    }
    let window = match pocket_window() {
        Ok(window) => window,
        Err(error) => return log::error!("Open Pocket: {error}"),
    };
    let screen = Screen::at(point);
    let pointer = (
        f64::from(point.x) / screen.scale,
        f64::from(point.y) / screen.scale,
    );
    let Some((shown, card, scale, phone, introduced)) = with(|pocket| {
        pocket.touch();
        (
            pocket.state.shown,
            pocket.card,
            pocket.scale,
            pocket.state.phone.is_some(),
            pocket.introduced,
        )
    }) else {
        return;
    };
    if !shown {
        let place = place::beside(pointer, (SIDE, SIDE), &screen.area, phone);
        open_at(window, place, &screen, place.0 > pointer.0, !introduced);
    } else {
        let (x, y) = place::local(window, scale, point);
        let near = PocketRect {
            x: card.x - 64.0,
            y: card.y - 64.0,
            width: card.width + 128.0,
            height: card.height + 128.0,
        };
        if place::contains(&near, x, y) {
            return;
        }
        let place = place::beside(pointer, (card.width, card.height), &screen.area, phone);
        let origin = physical((place.0 - card.x, place.1 - card.y), screen.scale);
        let rects = change(|pocket| {
            pocket.scale = screen.scale;
            pocket.state.area = area_in_window(&screen, origin);
            pocket.rects.clone()
        })
        .unwrap_or_default();
        if scale == screen.scale {
            std::thread::spawn(move || place::glide(window, origin));
        } else {
            place::show(window, origin, screen.scale);
            place::shape(window, screen.scale, &rects);
        }
    }
    change(|pocket| pocket.set_phone_shown(true));
}

fn open_in_corner() -> Result<(), String> {
    if with(|pocket| pocket.state.shown) == Some(true) {
        return Ok(());
    }
    let window = pocket_window()?;
    let screen = Screen::at(place::cursor());
    let area = &screen.area;
    let place = (area.x + area.width - EDGE - SIDE, area.y + EDGE);
    open_at(window, place, &screen, false, false);
    Ok(())
}

fn dismiss() {
    let closed = change(|pocket| {
        if !pocket.state.shown {
            return None;
        }
        pocket.touch();
        pocket.copying = false;
        pocket.state.shown = false;
        if pocket.state.send != PocketSend::Sending {
            pocket.state.phone_shown = false;
            pocket.reset_send();
        }
        let introduced = pocket.state.intro && !pocket.introduced;
        pocket.introduced |= introduced;
        Some((pocket.app.clone(), introduced))
    });
    let Some((app, introduced)) = closed.flatten() else {
        return;
    };
    if introduced {
        super::introduced(&app);
    }
    hide_later();
    disable_if_closed();
}

fn hide_later() {
    let Some(visit) = with(|pocket| pocket.state.visit) else {
        return;
    };
    run_after(FADE_MS, move || {
        let hidden = change(|pocket| {
            if pocket.state.shown || pocket.state.visit != visit {
                return None;
            }
            let phone = pocket.phone_rect.filter(|_| pocket.state.phone_shown);
            pocket.clear();
            if let Some(phone) = phone {
                pocket.phone_rect = Some(phone);
                pocket.rects = vec![phone];
                pocket.shapes += 1;
            }
            Some((pocket.window?, pocket.scale, phone))
        });
        match hidden.flatten() {
            Some((window, scale, Some(phone))) => place::shape(window, scale, &[phone]),
            Some((window, _, None)) => place::hide(window),
            None => {}
        }
    });
}

fn cancel_send() {
    let stopped = change(|pocket| {
        let id = pocket.reset_send()?;
        pocket.set_phone_shown(false);
        let empty = pocket.items.is_empty();
        Some((pocket.app.clone(), id, pocket.state.shown, empty))
    });
    let Some((app, id, shown, empty)) = stopped.flatten() else {
        return;
    };
    super::send(&app, id, Vec::new(), Vec::new());
    if !shown {
        hide_later();
    } else if empty {
        dismiss();
    }
    disable_if_closed();
}

fn disable() {
    let empty = with(|pocket| {
        pocket.disables_on_close = true;
        pocket.items.is_empty()
    });
    if empty == Some(true) {
        dismiss();
    } else {
        say(PocketNotice::ClosesForGood, 1);
    }
}

fn disable_if_closed() {
    let app = with(|pocket| {
        let closed = !pocket.state.shown && pocket.state.send != PocketSend::Sending;
        (closed && std::mem::take(&mut pocket.disables_on_close)).then(|| pocket.app.clone())
    });
    if let Some(app) = app.flatten() {
        super::disable(&app);
    }
}

fn say(notice: PocketNotice, count: usize) {
    let shown = change(|pocket| {
        pocket.state.notice = Some((notice, count as u32));
        pocket.notices += 1;
        pocket.notices
    });
    let Some(number) = shown else { return };
    run_after(NOTICE_MS, move || {
        if with(|pocket| pocket.notices == number) != Some(true) {
            return;
        }
        let empty = change(|pocket| {
            pocket.state.notice = None;
            pocket.items.is_empty()
        });
        if empty == Some(true) {
            dismiss();
        }
    });
}

fn receive_drop(data: &IDataObject, movable: bool) -> (Vec<Item>, usize) {
    let Some((cache, english)) = with(|pocket| (pocket.cache.clone(), pocket.english())) else {
        return (Vec::new(), 1);
    };
    let name = if english { "Image.png" } else { "图片.png" };
    let received = data::read(
        data,
        name,
        |path| cache.is_temporary(path),
        || cache.folder("items"),
    );
    let items: Vec<Item> = received
        .items
        .into_iter()
        .map(|incoming| {
            let mut item = Item::new(incoming);
            item.movable = item.received || movable;
            item
        })
        .collect();
    let failed = received.failed.max(usize::from(items.is_empty()));
    (items, failed)
}

struct Drops;

impl Drops {
    fn target(point: POINT) -> PocketTarget {
        with(|pocket| {
            let Some(window) = pocket.window.filter(|_| pocket.state.shown) else {
                return PocketTarget::None;
            };
            let (x, y) = place::local(window, pocket.scale, point);
            let on_phone = pocket.state.phone_shown
                && pocket.state.send == PocketSend::Ready
                && pocket
                    .phone_rect
                    .is_some_and(|rect| place::contains(&rect, x, y));
            if on_phone {
                PocketTarget::Phone
            } else if !OWN_DRAG.load(Ordering::SeqCst) && place::contains(&pocket.card, x, y) {
                PocketTarget::Card
            } else {
                PocketTarget::None
            }
        })
        .unwrap_or_default()
    }

    fn set(target: PocketTarget) {
        if with(|pocket| pocket.state.target != target) == Some(true) {
            change(|pocket| pocket.state.target = target);
            hover(target != PocketTarget::None);
        }
    }
}

impl Receiver for Drops {
    fn over(&self, point: POINT) -> bool {
        let target = Self::target(point);
        Self::set(target);
        target != PocketTarget::None
    }

    fn leave(&self) {
        Self::set(PocketTarget::None);
    }

    fn take(&self, point: POINT, data: &IDataObject, movable: bool) -> bool {
        let target = Self::target(point);
        if target == PocketTarget::Phone && OWN_DRAG.load(Ordering::SeqCst) {
            let chosen = with(|pocket| {
                pocket.phone_took = true;
                let dragged = &pocket.state.dragged;
                pocket
                    .items
                    .iter()
                    .filter(|item| dragged.contains(&item.id))
                    .cloned()
                    .collect()
            });
            return send(chosen.unwrap_or_default(), true);
        }
        if target == PocketTarget::None {
            return false;
        }
        let (items, failed) = receive_drop(data, movable);
        if target == PocketTarget::Phone && failed == 0 {
            return send(items, false);
        }
        let received = !items.is_empty();
        change(|pocket| {
            pocket.touch();
            if !received {
                return;
            }
            let arrival = pocket
                .window
                .map(|window| place::local(window, pocket.scale, point));
            pocket.add(items, arrival, None);
            if target == PocketTarget::Card && pocket.state.send == PocketSend::Ready {
                pocket.set_phone_shown(false);
            }
        });
        if target == PocketTarget::Phone {
            send(Vec::new(), false);
        }
        if failed > 0 {
            say(PocketNotice::ReceiveFailed, failed);
        }
        received
    }
}

fn send(items: Vec<Item>, own: bool) -> bool {
    let id = format!("pocket:{}", Uuid::new_v4());
    let empty = items.is_empty();
    let items: Vec<Item> = items.into_iter().filter(|item| !item.folder).collect();
    let app = change(|pocket| {
        pocket.touch();
        pocket.send_id = Some(id.clone());
        pocket.state.send = PocketSend::Sending;
        pocket.state.progress = 0;
        pocket.direct = !own;
        pocket.sending.clone_from(&items);
        pocket.sent = if own {
            items.iter().map(|item| item.id.clone()).collect()
        } else {
            Vec::new()
        };
        pocket.app.clone()
    });
    let Some(app) = app else { return false };
    if items.is_empty() {
        let result = if empty {
            PocketSend::Failed
        } else {
            PocketSend::Folders
        };
        send_ended(&id, result);
        return false;
    }
    match items::for_phone(&items) {
        Ok((paths, texts)) => {
            super::send(&app, id, paths, texts);
            true
        }
        Err(error) => {
            log::warn!("Pocket phone send: {error}");
            send_ended(&id, PocketSend::Failed);
            false
        }
    }
}

fn send_ended(id: &str, result: PocketSend) {
    let current = change(|pocket| {
        let current =
            pocket.send_id.as_deref() == Some(id) && pocket.state.send == PocketSend::Sending;
        if current {
            pocket.state.send = result;
            if result == PocketSend::Done {
                pocket.state.progress = 100;
            }
        }
        current
    });
    if current != Some(true) {
        return;
    }
    let id = id.to_owned();
    let shown = with(|pocket| pocket.state.shown).unwrap_or_default();
    let delay = if result == PocketSend::Failed && !shown {
        FAILED_MS
    } else {
        SENT_MS
    };
    run_after(delay, move || leave_phone(&id, result));
}

fn leave_phone(id: &str, result: PocketSend) {
    let left = change(|pocket| {
        if pocket.send_id.as_deref() != Some(id) {
            return None;
        }
        let sent = std::mem::take(&mut pocket.sent);
        if pocket.state.shown && result == PocketSend::Done && !sent.is_empty() {
            pocket.take_out(&sent);
        }
        let mut kept = std::mem::take(&mut pocket.sending);
        kept.retain(|_| result == PocketSend::Failed && pocket.direct);
        pocket.reset_send();
        pocket.set_phone_shown(false);
        Some((pocket.state.shown, pocket.items.is_empty(), kept))
    });
    let Some((shown, empty, kept)) = left.flatten() else {
        return;
    };
    if !kept.is_empty() {
        if let Err(error) = open_in_corner() {
            return log::error!("Keep unsent items in Pocket: {error}");
        }
        change(|pocket| pocket.add(kept, None, None));
    } else if !shown {
        hide_later();
    } else if empty {
        dismiss();
    }
    disable_if_closed();
}

pub fn progress(_app: &AppHandle, id: &str, percent: u8) {
    let id = id.to_owned();
    run(move || {
        change(|pocket| {
            if pocket.send_id.as_ref() == Some(&id) && pocket.state.send == PocketSend::Sending {
                pocket.state.progress = percent;
            }
        });
    });
}

pub fn finished(_app: &AppHandle, id: &str, success: bool) {
    let id = id.to_owned();
    let result = if success {
        PocketSend::Done
    } else {
        PocketSend::Failed
    };
    run(move || send_ended(&id, result));
}

pub fn recover(_app: &AppHandle) {
    run(recover_last);
}

fn recover_last() {
    if creating() {
        return run_after(CREATING_MS, recover_last);
    }
    let items: Vec<Item> = change(|pocket| {
        let mut items = std::mem::take(&mut pocket.last);
        items.retain(Item::is_available);
        items
    })
    .unwrap_or_default();
    if items.is_empty() {
        return;
    }
    if let Err(error) = open_in_corner() {
        with(|pocket| pocket.last = items);
        return log::error!("Recover Pocket: {error}");
    }
    change(|pocket| {
        pocket.touch();
        pocket.add(items, None, None);
    });
}

pub fn receive(_app: &AppHandle, phone: &str, path: &str, image: bool) {
    let Some(cache) = with(|pocket| pocket.cache.clone()) else {
        return;
    };
    let path = Path::new(path);
    let incoming = if cache.contains(path) {
        match cache
            .folder("items")
            .and_then(|folder| data::clone_into(path, &folder))
        {
            Ok(copy) => Incoming::Received(copy),
            Err(error) => return log::warn!("Pocket phone item: {error}"),
        }
    } else {
        Incoming::File(path.into())
    };
    let mut item = Item::new(incoming);
    item.photo = image;
    item.from_phone = true;
    item.movable = item.received;
    let phone = phone.to_owned();
    run(move || arrive(item, phone));
}

fn arrive(item: Item, phone: String) {
    if creating() {
        return run_after(CREATING_MS, move || arrive(item, phone));
    }
    let state = with(|pocket| {
        let joins = !pocket.state.shown
            || (!pocket.items.is_empty() && pocket.items.iter().all(|item| item.from_phone));
        joins.then(|| pocket.untouched())
    });
    let Some(untouched) = state.flatten() else {
        return;
    };
    if let Err(error) = open_in_corner() {
        return log::error!("Show phone item in Pocket: {error}");
    }
    change(|pocket| {
        let above = (HOME.x + SIDE / 2.0, HOME.y - 40.0);
        pocket.add(vec![item], Some(above), Some(phone));
    });
    if untouched {
        wait(ARRIVAL_MS);
    }
}

fn wait(stay: u64) {
    let hovering = with(|pocket| {
        pocket.stay = stay;
        pocket.waiting = true;
        pocket.hovering
    });
    if hovering == Some(false) {
        leave_later();
    }
}

fn hover(on: bool) {
    let waiting = with(|pocket| {
        pocket.hovering = on;
        pocket.arrival_timer += 1;
        pocket.waiting && !on
    });
    if waiting == Some(true) {
        leave_later();
    }
}

fn leave_later() {
    let Some((timer, stay)) = with(|pocket| {
        pocket.arrival_timer += 1;
        (pocket.arrival_timer, pocket.stay)
    }) else {
        return;
    };
    run_after(stay, move || {
        let expired = change(|pocket| {
            let expired = pocket.waiting && pocket.arrival_timer == timer;
            let replaces = pocket.last.is_empty() || pocket.last_arrived;
            if expired && !pocket.items.is_empty() && replaces {
                pocket.last = pocket.items.clone();
                pocket.last_arrived = true;
            }
            expired
        });
        if expired == Some(true) {
            dismiss();
        }
    });
}

fn drag_picture(items: &[Item], scale: f64) -> Picture {
    let blank = files::blank_page();
    let picture = items
        .iter()
        .rev()
        .find_map(|item| item.picture.as_deref())
        .unwrap_or(&blank);
    let (width, height) = picture.image.dimensions();
    let ratio = PICTURE_SIDE * scale / f64::from(width.max(height));
    let size = |value: u32| ((f64::from(value) * ratio).round() as u32).max(1);
    Picture {
        image: image::imageops::thumbnail(&picture.image, size(width), size(height)),
        paper: picture.paper,
    }
}

fn drag_items(ids: Vec<String>) {
    let missing = change(|pocket| {
        let before = pocket.items.len();
        pocket
            .items
            .retain(|item| !ids.contains(&item.id) || item.is_available());
        before - pocket.items.len()
    });
    if missing.is_some_and(|count| count > 0) {
        say(PocketNotice::Missing, missing.unwrap_or_default());
    }
    let Some((chosen, cache, english, scale)) = with(|pocket| {
        let chosen: Vec<Item> = pocket
            .items
            .iter()
            .filter(|item| ids.contains(&item.id))
            .cloned()
            .collect();
        (chosen, pocket.cache.clone(), pocket.english(), pocket.scale)
    }) else {
        return;
    };
    if chosen.is_empty() || !watchdog::left_pressed() {
        return;
    }
    let mut files = Vec::new();
    let data = items::output(&chosen, &cache, false, english).and_then(|output| {
        files = match output {
            Output::Text(text) => return data::text_object(&text),
            Output::Files(paths) => paths,
            Output::Image(path) => vec![path],
        };
        data::files_object(&files)
    });
    let (data, _watch) = match (data, watchdog::start()) {
        (Ok(data), Ok(watch)) => (data, watch),
        (Err(error), _) | (_, Err(error)) => return log::error!("Pocket drag: {error}"),
    };
    let ids: Vec<String> = chosen.iter().map(|item| item.id.clone()).collect();
    OWN_DRAG.store(true, Ordering::SeqCst);
    change(|pocket| {
        pocket.touch();
        pocket.phone_took = false;
        pocket.state.dragged = ids.clone();
        pocket.set_phone_shown(true);
    });
    let sending = with(|pocket| pocket.state.send == PocketSend::Sending).unwrap_or_default();
    let movable = !sending && chosen.iter().all(|item| item.movable);
    let dropped = transfer::drag(&data, &drag_picture(&chosen, scale), movable);
    OWN_DRAG.store(false, Ordering::SeqCst);
    if dropped && with(|pocket| pocket.phone_took) == Some(false) {
        cache.mark_taken(&files);
    } else {
        for file in &files {
            let written = cache.contains(file)
                && !chosen.iter().any(|item| {
                    item.path()
                        .is_some_and(|path| path.parent() == file.parent())
                });
            if written {
                drop(Stored::new(file));
            }
        }
    }
    let empty = change(|pocket| {
        pocket.state.dragged.clear();
        if pocket.state.send == PocketSend::Ready {
            pocket.set_phone_shown(false);
        }
        dropped && !pocket.phone_took && pocket.take_out(&ids)
    });
    if empty == Some(true) {
        dismiss();
    }
}

fn move_window() {
    let Some(window) = with(|pocket| pocket.window).flatten() else {
        return;
    };
    std::thread::spawn(move || {
        place::follow_pointer(window);
        run(move || {
            let origin = place::origin(window);
            let changed = change(|pocket| {
                let center = POINT {
                    x: origin.x + ((pocket.card.x + SIDE / 2.0) * pocket.scale) as i32,
                    y: origin.y + ((pocket.card.y + SIDE / 2.0) * pocket.scale) as i32,
                };
                let screen = Screen::at(center);
                let changed = pocket.scale != screen.scale;
                pocket.scale = screen.scale;
                pocket.state.area = area_in_window(&screen, origin);
                changed.then(|| (screen.scale, pocket.rects.clone()))
            });
            if let Some((scale, rects)) = changed.flatten() {
                place::show(window, origin, scale);
                place::shape(window, scale, &rects);
            }
        });
    });
}

fn set_clipboard(output: Output) -> Result<(), String> {
    let data = match output {
        Output::Text(text) => data::text_object(&text)?,
        Output::Files(paths) => data::files_object(&paths)?,
        Output::Image(path) => data::image_object(&path)?,
    };
    retry(|| unsafe { OleSetClipboard(&data) })?;
    if let Err(error) = retry(|| unsafe { OleFlushClipboard() }) {
        log::warn!("Pocket clipboard flush: {error}");
    }
    Ok(())
}

fn retry(action: impl Fn() -> windows::core::Result<()>) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match action() {
            Ok(()) => return Ok(()),
            Err(error) if Instant::now() >= deadline => return Err(error.to_string()),
            Err(_) => answer_other_windows(Duration::from_millis(20)),
        }
    }
}

fn answer_other_windows(wait: Duration) {
    unsafe {
        MsgWaitForMultipleObjectsEx(
            None,
            wait.as_millis() as u32,
            QS_SENDMESSAGE,
            MWMO_INPUTAVAILABLE,
        );
        let _ = PeekMessageW(
            &mut MSG::default(),
            None,
            0,
            0,
            PM_NOREMOVE | PM_QS_SENDMESSAGE,
        );
    }
}

fn copy(app: &AppHandle) -> Result<(), String> {
    let sequence = clipboard_sequence();
    let (items, cache, english) =
        with(|pocket| (pocket.items.clone(), pocket.cache.clone(), pocket.english()))
            .ok_or_else(|| "Pocket is not running".to_string())?;
    let output = items::output(&items, &cache, true, english)?;
    let state = app.state::<AppState>();
    let _guard = state
        .clipboard_use_lock
        .try_lock()
        .map_err(|e| e.to_string())?;
    if state.sequence.active() {
        return Err("Clipboard is in use".into());
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    run(move || {
        let current =
            sequence == clipboard_sequence() && with(|pocket| pocket.copying).unwrap_or_default();
        let _ = sender.send(if current {
            set_clipboard(output)
        } else {
            Err("Clipboard changed while copying".into())
        });
    });
    receiver.recv().map_err(|e| e.to_string())?
}

fn start_copy(app: AppHandle) {
    let started = with(|pocket| !std::mem::replace(&mut pocket.copying, true));
    if started != Some(true) {
        return;
    }
    std::thread::spawn(move || {
        let result = copy(&app);
        if let Err(error) = &result {
            log::warn!("Pocket copy: {error}");
        }
        run(move || {
            if with(|pocket| std::mem::replace(&mut pocket.copying, false)) != Some(true) {
                return;
            }
            let notice = if result.is_ok() {
                PocketNotice::Copied
            } else {
                PocketNotice::CopyFailed
            };
            say(notice, 1);
        });
    });
}

#[tauri::command]
pub async fn pocket_state() -> Result<PocketState, String> {
    with(Pocket::snapshot).ok_or_else(|| "Pocket is not running".into())
}

#[tauri::command]
pub async fn pocket_layout(card: PocketRect, phone: Option<PocketRect>) -> Result<(), String> {
    run(move || {
        let rects: Vec<PocketRect> = [Some(card), phone].into_iter().flatten().collect();
        let ready = with(|pocket| {
            let mut covered = std::mem::replace(&mut pocket.rects, rects.clone());
            covered.extend(&rects);
            pocket.card = card;
            pocket.phone_rect = phone;
            pocket.shapes += 1;
            (pocket.window, pocket.scale, pocket.shapes, covered)
        });
        let Some((Some(window), scale, number, covered)) = ready else {
            return;
        };
        place::shape(window, scale, &covered);
        run_after(LAYOUT_MS, move || {
            let scale = with(|pocket| (pocket.shapes == number).then_some(pocket.scale)).flatten();
            if let Some(scale) = scale {
                place::shape(window, scale, &rects);
            }
        });
    });
    Ok(())
}

#[tauri::command]
pub async fn pocket_picture(id: String) -> Result<Option<PocketPicture>, String> {
    let file = with(|pocket| {
        let item = pocket.items.iter().find(|item| item.id == id)?;
        match &item.content {
            Content::File(file) => Some(file.clone()),
            Content::Text(_) => None,
        }
    })
    .flatten();
    let Some(file) = file else { return Ok(None) };
    tauri::async_runtime::spawn_blocking(move || match file.current() {
        Some(path) => load_picture(&id, path),
        None => Ok(None),
    })
    .await
    .map_err(|e| e.to_string())?
}

fn load_picture(id: &str, path: PathBuf) -> Result<Option<PocketPicture>, String> {
    let Some(picture) = files::picture(&path) else {
        return Ok(None);
    };
    let picture = Arc::new(picture);
    let (width, height) = picture.image.dimensions();
    let view = PocketPicture {
        url: format!(
            "data:image/png;base64,{}",
            data_encoding::BASE64.encode(&picture.png()?)
        ),
        width,
        height,
        paper: picture.paper,
    };
    with(|pocket| {
        if let Some(item) = pocket.items.iter_mut().find(|item| item.id == id) {
            item.picture = Some(picture);
        }
    });
    Ok(Some(view))
}

#[tauri::command]
pub async fn pocket_action(app: AppHandle, action: PocketAction) -> Result<(), String> {
    run(move || match action {
        PocketAction::Close => {
            change(|pocket| {
                let items = pocket.items.clone();
                if !items.is_empty() {
                    pocket.remember(items);
                }
            });
            dismiss();
        }
        PocketAction::Copy => start_copy(app),
        PocketAction::Move => move_window(),
        PocketAction::Cancel => cancel_send(),
        PocketAction::Disable => disable(),
        PocketAction::Enter => hover(true),
        PocketAction::Leave => hover(false),
        PocketAction::Touch => {
            with(Pocket::touch);
        }
        PocketAction::Remove(ids) => {
            if change(|pocket| pocket.take_out(&ids)) == Some(true) {
                dismiss();
            }
        }
        PocketAction::Drag(ids) => drag_items(ids),
    });
    Ok(())
}
