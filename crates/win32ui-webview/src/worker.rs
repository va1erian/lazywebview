//! The render thread: layout never runs on the UI thread.
//!
//! The widget sends a [`Job`] for every page load, width change and image
//! that changes layout; the worker coalesces jobs that arrive close
//! together, renders the newest and sends the finished list back. A result
//! for a job that has since been superseded is dropped on the UI side by its
//! generation number.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use lazywebview::{ColorScheme, DisplayList, RENDER_STACK_BYTES, RenderOptions};

use crate::fonts::Fonts;
use crate::images::{ImageStore, Wake};
use crate::text::DirectWriteHost;

/// How long a burst of width changes (a window being dragged) waits for its
/// last size before the worker renders.
const DEBOUNCE: Duration = Duration::from_millis(60);

/// One page to lay out.
pub(crate) struct Job {
    /// Numbers the jobs; newer is larger.
    pub generation: u64,
    pub html: Arc<str>,
    pub width: f32,
    pub height: f32,
    pub color_scheme: ColorScheme,
    pub fonts: Arc<Fonts>,
    /// Render now instead of waiting for further jobs to coalesce with.
    pub immediate: bool,
}

/// A laid-out page and what it was laid out with.
pub(crate) struct Rendered {
    pub generation: u64,
    pub list: Arc<DisplayList>,
    pub fonts: Arc<Fonts>,
    /// Images that had arrived when layout started; an image that arrives
    /// later and affects layout needs another render.
    pub image_epoch: u64,
}

/// The UI side of the render thread.
pub(crate) struct Worker {
    jobs: Sender<Job>,
    results: Receiver<Rendered>,
    /// The generation of the newest job sent, so the worker can skip stale
    /// ones without rendering them.
    newest: Arc<AtomicU64>,
    /// Why the thread is not running, if it could not be started.
    failure: Option<String>,
}

impl Worker {
    /// Starts the thread. `wake` runs on it whenever a result is ready.
    pub fn start(images: Arc<ImageStore>, wake: Wake) -> Worker {
        Worker::start_with_stack(images, wake, RENDER_STACK_BYTES)
    }

    fn start_with_stack(images: Arc<ImageStore>, wake: Wake, stack_bytes: usize) -> Worker {
        let (jobs, job_rx) = channel();
        let (result_tx, results) = channel();
        let newest = Arc::new(AtomicU64::new(0));
        let spawned = std::thread::Builder::new()
            .name("lazywebview-render".into())
            .stack_size(stack_bytes)
            .spawn({
                let newest = Arc::clone(&newest);
                move || run(&job_rx, &result_tx, &images, &newest, &wake)
            });
        let failure = spawned
            .err()
            .map(|error| format!("cannot start the render thread: {error}"));
        if let Some(failure) = &failure {
            eprintln!("win32ui-webview: {failure}");
        }
        Worker {
            jobs,
            results,
            newest,
            failure,
        }
    }

    /// Why no job will ever be rendered, if the thread could not be started.
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    pub fn send(&self, job: Job) {
        self.newest.store(job.generation, Ordering::Release);
        let _ = self.jobs.send(job);
    }

    /// The newest finished render, dropping any older ones.
    pub fn latest(&self) -> Option<Rendered> {
        self.results.try_iter().last()
    }
}

fn run(
    jobs: &Receiver<Job>,
    results: &Sender<Rendered>,
    images: &Arc<ImageStore>,
    newest: &AtomicU64,
    wake: &Wake,
) {
    while let Ok(mut job) = jobs.recv() {
        while !job.immediate {
            match jobs.recv_timeout(DEBOUNCE) {
                Ok(next) => job = next,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        // A job is stale once a newer one is queued; the debounce above has
        // already taken the newest it could.
        if newest.load(Ordering::Acquire) != job.generation {
            continue;
        }
        let image_epoch = images.arrivals();
        let mut host = DirectWriteHost::with(Arc::clone(&job.fonts), Arc::clone(images));
        let mut options = RenderOptions::new(job.width, job.height);
        options.color_scheme = job.color_scheme;
        // No `catch_unwind`: the shipped profile aborts on panic, so a guard
        // would never run. The protection against a hostile mail is the
        // engine's rule that it never panics (PLAN.md, "Hostile input").
        let list = lazywebview::render(&job.html, &mut host, &options).list;
        let rendered = Rendered {
            generation: job.generation,
            list: Arc::new(list),
            fonts: job.fonts,
            image_epoch,
        };
        if results.send(rendered).is_err() {
            return;
        }
        wake();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Instant;

    use super::*;

    fn job(generation: u64, html: &str, immediate: bool, fonts: &Arc<Fonts>) -> Job {
        Job {
            generation,
            html: html.into(),
            width: 300.0,
            height: 200.0,
            color_scheme: ColorScheme::Light,
            fonts: Arc::clone(fonts),
            immediate,
        }
    }

    fn wait_for(worker: &Worker, generation: u64) -> Option<Rendered> {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(10) {
            if let Some(done) = worker.latest()
                && done.generation >= generation
            {
                return Some(done);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    #[test]
    fn only_the_newest_of_a_burst_is_rendered() {
        let Ok(fonts) = Fonts::new() else { return };
        let fonts = Arc::new(fonts);
        let woken = Arc::new(Mutex::new(0));
        let counter = Arc::clone(&woken);
        let worker = Worker::start(
            Arc::new(ImageStore::new()),
            Arc::new(move || {
                if let Ok(mut n) = counter.lock() {
                    *n += 1;
                }
            }),
        );
        for generation in 1..=5 {
            worker.send(job(generation, "<p>x", false, &fonts));
        }
        let Some(done) = wait_for(&worker, 5) else {
            panic!("no render arrived");
        };
        assert_eq!(done.generation, 5);
        std::thread::sleep(DEBOUNCE * 2);
        assert!(worker.latest().is_none(), "stale jobs must not render");
        assert_eq!(woken.lock().map(|n| *n).unwrap_or(0), 1);
    }

    #[test]
    fn an_immediate_job_does_not_wait() {
        let Ok(fonts) = Fonts::new() else { return };
        let fonts = Arc::new(fonts);
        let worker = Worker::start(Arc::new(ImageStore::new()), Arc::new(|| {}));
        let started = Instant::now();
        worker.send(job(1, "<p>x", true, &fonts));
        assert!(wait_for(&worker, 1).is_some());
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(worker.failure(), None);
    }

    #[test]
    fn a_thread_that_cannot_start_is_reported() {
        // No address space holds a stack this large, so the spawn fails; not
        // `usize::MAX`, which rounding up to a page could wrap to "default".
        let worker = Worker::start_with_stack(
            Arc::new(ImageStore::new()),
            Arc::new(|| {}),
            isize::MAX as usize,
        );
        let failure = worker.failure().unwrap_or_default();
        assert!(
            failure.starts_with("cannot start the render thread: "),
            "{failure:?}"
        );
        let Ok(fonts) = Fonts::new() else { return };
        worker.send(job(1, "<p>x", true, &Arc::new(fonts)));
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            worker.latest().is_none(),
            "nothing renders without a thread"
        );
    }
}
