//! 腾讯棋谱 (`TencentKifuDownload`, `GetTencentRequest`): the HTTP worker of the 在线棋谱 window's
//! 腾讯 tab. Each search has one serial worker (Java's single-thread executor, shut down by a new
//! search); the core drops whatever an older search still delivers.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

use lizzie_core::tencent_kifu;
use lizzie_core::workbench::TencentKifuJob;
use tauri::{AppHandle, Manager};

use crate::kifu_web::Transport;
use crate::{publish, State};

#[derive(Default)]
pub struct Adapter {
    worker: Mutex<Option<Worker>>,
}

struct Worker {
    session: u64,
    jobs: Sender<TencentKifuJob>,
    cancelled: Arc<AtomicBool>,
}

/// Hands the requests to the worker of their search, replacing an older search's worker; a late
/// job of an older search is dropped and never replaces a newer search's worker.
pub fn spawn_jobs(app: &AppHandle, jobs: Vec<TencentKifuJob>) {
    if jobs.is_empty() {
        return;
    }
    let adapter = app.state::<Adapter>();
    let mut worker = adapter.worker.lock().unwrap();
    for job in jobs {
        match worker.as_ref().map(|w| w.session) {
            Some(current) if job.session < current => continue,
            Some(current) if job.session == current => {}
            _ => {
                if let Some(old) = worker.take() {
                    old.cancelled.store(true, Ordering::Release);
                }
                *worker = Some(start(app.clone(), job.session));
            }
        }
        let _ = worker.as_ref().unwrap().jobs.send(job);
    }
}

fn start(app: AppHandle, session: u64) -> Worker {
    let (tx, rx) = mpsc::channel::<TencentKifuJob>();
    let cancelled = Arc::new(AtomicBool::new(false));
    let flag = cancelled.clone();
    std::thread::spawn(move || {
        let shared = app.state::<State>().inner().clone();
        while let Ok(job) = rx.recv() {
            if flag.load(Ordering::Acquire) {
                return;
            }
            let network = shared.workbench.lock().unwrap().config().network.clone();
            let reply = match Transport::new(&network, flag.clone()) {
                Ok(mut http) => tencent_kifu::fetch(&job.request, &mut http, job.no_capture),
                Err(message) => tencent_kifu::Reply::Failed { message },
            };
            // The searched text and Tencent's reply text stay out of the log.
            if matches!(reply, tencent_kifu::Reply::Failed { .. }) {
                let kind = match job.request {
                    tencent_kifu::Request::List { .. } => "list",
                    tencent_kifu::Request::Record { .. } => "record",
                };
                shared.log.warn(&format!("tencent kifu {kind} request failed"));
            }
            if flag.load(Ordering::Acquire) {
                return;
            }
            if shared.workbench.lock().unwrap().tencent_kifu_reply(&job, reply) {
                publish(&app, &shared);
            }
        }
    });
    Worker {
        session,
        jobs: tx,
        cancelled,
    }
}
