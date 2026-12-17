use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

#[derive(Serialize)]
struct Event {
    test: &'static str,
    us: u64,
    session: u32,
    stage: &'static str,
    vk: u32,
    tag: usize,
    data: usize,
}

static EVENTS: OnceLock<Sender<Event>> = OnceLock::new();

pub fn start() {
    let (tx, rx) = channel();
    EVENTS.set(tx).expect("按键诊断已启动");
    std::thread::spawn(move || {
        for event in rx {
            crate::write_line(&event);
        }
    });
}

pub fn enabled() -> bool {
    EVENTS.get().is_some()
}

pub fn mark(session: u32, stage: &'static str, vk: u32, tag: usize, data: usize) {
    if let Some(tx) = EVENTS.get() {
        let us = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间异常")
            .as_micros() as u64;
        tx.send(Event {
            test: "按键时序",
            us,
            session,
            stage,
            vk,
            tag,
            data,
        })
        .expect("按键诊断线程已退出");
    }
}
