//! Dedicated MODNet matte thread: keeps the slow portrait-matting model running on the latest
//! submitted frame without blocking the 30 fps compositor loop. The engine reads the newest
//! available matte every frame and can wait briefly for a fresh one when an effect triggers.

use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::frame::{Mask, RgbFrame};
use crate::models::Segmenter;

#[derive(Clone)]
pub struct MatteResult {
    /// Sequence number of the frame this matte was computed from.
    pub seq: u64,
    pub mask: Arc<Mask>,
    /// Inference + pre/post-processing time in milliseconds.
    pub ms: f32,
}

struct Shared {
    state: Mutex<State>,
    cv: Condvar,
}

struct State {
    pending: Option<(u64, RgbFrame)>,
    latest: Option<MatteResult>,
    stop: bool,
    last_ms: f32,
}

pub struct MatteService {
    shared: Arc<Shared>,
    join: Option<JoinHandle<()>>,
}

impl MatteService {
    pub fn new(segmenter: Segmenter) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State { pending: None, latest: None, stop: false, last_ms: 0.0 }),
            cv: Condvar::new(),
        });
        let shared2 = shared.clone();
        let join = thread::Builder::new()
            .name("kawarimi-matte".into())
            .spawn(move || matte_loop(segmenter, shared2))
            .ok();
        Self { shared, join }
    }

    /// Offer a frame for matting. If the worker has not picked up the previous offer yet, it is
    /// replaced (latest-wins), so the matte always tracks the most recent frame.
    pub fn submit(&self, seq: u64, frame: RgbFrame) {
        let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        st.pending = Some((seq, frame));
        self.shared.cv.notify_one();
    }

    /// Newest matte available right now (may be from an earlier frame).
    pub fn latest(&self) -> Option<MatteResult> {
        let st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        st.latest.clone()
    }

    /// Wait until a matte computed from a frame with `seq >= min_seq` exists, up to `timeout`.
    pub fn wait_for(&self, min_seq: u64, timeout: Duration) -> Option<MatteResult> {
        let deadline = Instant::now() + timeout;
        let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(r) = &st.latest {
                if r.seq >= min_seq {
                    return Some(r.clone());
                }
            }
            let now = Instant::now();
            if now >= deadline || st.stop {
                return st.latest.clone();
            }
            let (guard, _timeout) = self.shared.cv.wait_timeout(st, deadline - now).unwrap_or_else(|e| e.into_inner());
            st = guard;
        }
    }

    /// Milliseconds the worker took for the most recent completed matte.
    #[allow(dead_code)]
    pub fn last_ms(&self) -> f32 {
        let st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        st.last_ms
    }
}

impl Drop for MatteService {
    fn drop(&mut self) {
        {
            let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            st.stop = true;
        }
        self.shared.cv.notify_all();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn matte_loop(mut seg: Segmenter, shared: Arc<Shared>) {
    loop {
        let (seq, frame) = {
            let mut st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if st.stop {
                    return;
                }
                if let Some(job) = st.pending.take() {
                    break job;
                }
                st = shared.cv.wait(st).unwrap_or_else(|e| e.into_inner());
            }
        };
        let t0 = Instant::now();
        if let Ok(mask) = seg.segment(&frame) {
            let ms = t0.elapsed().as_secs_f32() * 1000.0;
            let mut st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
            let is_newer = st.latest.as_ref().map_or(true, |r| r.seq <= seq);
            if is_newer {
                st.latest = Some(MatteResult { seq, mask: Arc::new(mask), ms });
                st.last_ms = ms;
            }
            shared.cv.notify_all();
        }
    }
}
