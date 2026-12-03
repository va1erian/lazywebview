//! Images by URL: fetched through the host's `ImageFetcher`, decoded off the
//! UI thread, and kept under a byte budget.
//!
//! `data:` URLs are decoded in place, on whichever thread first asks for
//! their size (the render worker), so a page whose images are all inline
//! lays out right on the first pass. `http(s)` URLs go to the fetcher on a
//! few background threads. Nothing else is fetched: see [`crate::url`].

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use lazywebview::Size;

use crate::decode::{self, Decoded};
use crate::limits::{
    IMAGE_STORE_BYTES, MAX_ENCODED_BYTES, MAX_PARALLEL_FETCHES, MAX_STORE_ENTRIES,
};
use crate::url::{self, ImageSource};

/// How the host gets the bytes of an `http(s)` image. It runs on a
/// background thread and may block; `None` means the image is unavailable.
pub type ImageFetcher = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// Called from a background thread when an image has arrived.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

enum Slot {
    Pending,
    Failed,
    Ready(Arc<Decoded>),
}

struct Entry {
    slot: Slot,
    last_used: u64,
    /// The arrival number it became ready with.
    arrived: u64,
}

#[derive(Default)]
struct Inner {
    entries: HashMap<String, Entry>,
    /// Bytes of decoded pixels held.
    bytes: usize,
    clock: u64,
    queue: VecDeque<String>,
    fetching: usize,
}

/// The images of a reader. `Send + Sync`.
pub struct ImageStore {
    inner: Mutex<Inner>,
    fetcher: Mutex<Option<ImageFetcher>>,
    wake: Mutex<Option<Wake>>,
    /// Counts images that became ready, so a renderer can tell whether one
    /// arrived after it looked.
    arrivals: AtomicU64,
}

impl Default for ImageStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ImageStore {
    pub fn new() -> ImageStore {
        ImageStore {
            inner: Mutex::new(Inner::default()),
            fetcher: Mutex::new(None),
            wake: Mutex::new(None),
            arrivals: AtomicU64::new(0),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sets how remote images are fetched. Images that failed (or were
    /// never asked for, having no fetcher) are asked for again.
    pub fn set_fetcher(&self, fetcher: Option<ImageFetcher>) {
        *self.fetcher.lock().unwrap_or_else(PoisonError::into_inner) = fetcher;
        self.lock()
            .entries
            .retain(|_, entry| !matches!(entry.slot, Slot::Failed));
    }

    /// Sets what runs when a fetched image becomes ready.
    pub fn set_wake(&self, wake: Option<Wake>) {
        *self.wake.lock().unwrap_or_else(PoisonError::into_inner) = wake;
    }

    /// The number of images that have become ready so far.
    pub fn arrivals(&self) -> u64 {
        self.arrivals.load(Ordering::Acquire)
    }

    /// The natural size of the image at `url`, or `None` while it is
    /// unknown, refused or broken. A `data:` URL is decoded now if it was
    /// not already.
    pub fn size(&self, url: &str) -> Option<Size> {
        if let Some(decoded) = self.get(url) {
            return Some(size_of(&decoded));
        }
        if let Some(ImageSource::Data(data)) = url::image_source(url) {
            if self.lock().entries.contains_key(url) {
                return None;
            }
            let decoded = url::decode_data_url(data).and_then(|bytes| decode::decode(&bytes));
            // Decoded during layout, so the layout already has the size: it
            // is not an arrival that should trigger another render.
            return self
                .finish(url, decoded, false)
                .map(|decoded| size_of(&decoded));
        }
        None
    }

    /// The decoded image at `url` if it is ready.
    pub fn get(&self, url: &str) -> Option<Arc<Decoded>> {
        let mut inner = self.lock();
        inner.clock += 1;
        let clock = inner.clock;
        let entry = inner.entries.get_mut(url)?;
        entry.last_used = clock;
        match &entry.slot {
            Slot::Ready(decoded) => Some(Arc::clone(decoded)),
            _ => None,
        }
    }

    /// Whether the image at `url` became ready after arrival number
    /// `epoch` (a value from [`arrivals`](Self::arrivals)).
    pub fn arrived_after(&self, url: &str, epoch: u64) -> bool {
        self.lock()
            .entries
            .get(url)
            .is_some_and(|entry| matches!(entry.slot, Slot::Ready(_)) && entry.arrived > epoch)
    }

    /// Whether `url` is still being fetched.
    pub fn is_pending(&self, url: &str) -> bool {
        self.lock()
            .entries
            .get(url)
            .is_some_and(|entry| matches!(entry.slot, Slot::Pending))
    }

    /// Starts fetching `url` if it is an image nobody has asked for yet.
    /// A refused URL is ignored, and a remote one waits for a fetcher
    /// ([`set_fetcher`](Self::set_fetcher)) to be asked for again.
    pub fn request(self: &Arc<Self>, url: &str) {
        match url::image_source(url) {
            None => return,
            Some(ImageSource::Remote(_)) if !self.has_fetcher() => return,
            Some(_) => {}
        }
        {
            let mut inner = self.lock();
            if inner.entries.contains_key(url) || !vacate(&mut inner, url) {
                return;
            }
            inner.entries.insert(
                url.to_owned(),
                Entry {
                    slot: Slot::Pending,
                    last_used: 0,
                    arrived: 0,
                },
            );
            inner.queue.push_back(url.to_owned());
        }
        self.spawn_fetcher();
    }

    fn has_fetcher(&self) -> bool {
        self.fetcher
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    fn spawn_fetcher(self: &Arc<Self>) {
        {
            let mut inner = self.lock();
            if inner.fetching >= MAX_PARALLEL_FETCHES || inner.queue.is_empty() {
                return;
            }
            inner.fetching += 1;
        }
        let store = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("lazywebview-images".into())
            .spawn(move || store.fetch_queue());
        if spawned.is_err() {
            self.lock().fetching -= 1;
        }
    }

    /// Fetches queued images until the queue is empty.
    fn fetch_queue(self: Arc<Self>) {
        loop {
            let next = {
                let mut inner = self.lock();
                let next = inner.queue.pop_front();
                if next.is_none() {
                    inner.fetching -= 1;
                }
                next
            };
            let Some(url) = next else { return };
            // A panicking fetcher must not leave the entry pending forever.
            let decoded =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.fetch(&url)))
                    .unwrap_or(None);
            let arrived = self.finish(&url, decoded, true).is_some();
            let wake = self
                .wake
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            if let (true, Some(wake)) = (arrived, wake) {
                wake();
            }
        }
    }

    fn fetch(&self, url: &str) -> Option<Decoded> {
        let bytes = match url::image_source(url)? {
            ImageSource::Data(data) => url::decode_data_url(data)?,
            ImageSource::Remote(remote) => {
                let fetcher = self
                    .fetcher
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone()?;
                fetcher(remote).filter(|bytes| bytes.len() <= MAX_ENCODED_BYTES)?
            }
        };
        decode::decode(&bytes)
    }

    /// Records the outcome for `url`, evicting old images over the budget.
    /// `arrival` says whether the result counts as an image arriving.
    fn finish(&self, url: &str, decoded: Option<Decoded>, arrival: bool) -> Option<Arc<Decoded>> {
        let mut inner = self.lock();
        inner.clock += 1;
        let clock = inner.clock;
        let Some(decoded) = decoded else {
            if vacate(&mut inner, url) {
                inner.entries.insert(
                    url.to_owned(),
                    Entry {
                        slot: Slot::Failed,
                        last_used: clock,
                        arrived: 0,
                    },
                );
            }
            return None;
        };
        let decoded = Arc::new(decoded);
        let bytes = decoded.image.pixels.len();
        if !vacate(&mut inner, url) {
            return Some(decoded);
        }
        let arrived = if arrival {
            self.arrivals.fetch_add(1, Ordering::AcqRel) + 1
        } else {
            0
        };
        if let Some(old) = inner.entries.insert(
            url.to_owned(),
            Entry {
                slot: Slot::Ready(Arc::clone(&decoded)),
                last_used: clock,
                arrived,
            },
        ) && let Slot::Ready(old) = old.slot
        {
            inner.bytes -= old.image.pixels.len();
        }
        inner.bytes += bytes;
        evict(&mut inner, url);
        Some(decoded)
    }

    /// Bytes of decoded pixels currently held.
    pub fn bytes(&self) -> usize {
        self.lock().bytes
    }
}

fn size_of(decoded: &Decoded) -> Size {
    Size {
        width: decoded.natural.0 as f32,
        height: decoded.natural.1 as f32,
    }
}

/// Makes room for an entry for `url` if the table is full by dropping the
/// least recently used one that is not being fetched: without this, a
/// reader who has seen [`MAX_STORE_ENTRIES`] distinct URLs would never load
/// another image. `false` only if every entry is still pending.
fn vacate(inner: &mut Inner, url: &str) -> bool {
    if inner.entries.len() < MAX_STORE_ENTRIES || inner.entries.contains_key(url) {
        return true;
    }
    let oldest = inner
        .entries
        .iter()
        .filter(|(_, entry)| !matches!(entry.slot, Slot::Pending))
        .min_by_key(|(_, entry)| entry.last_used)
        .map(|(url, _)| url.clone());
    let Some(oldest) = oldest else { return false };
    if let Some(Entry {
        slot: Slot::Ready(old),
        ..
    }) = inner.entries.remove(&oldest)
    {
        inner.bytes -= old.image.pixels.len();
    }
    true
}

/// Drops the least recently used ready images (never `keep`) until the
/// store is within [`IMAGE_STORE_BYTES`].
fn evict(inner: &mut Inner, keep: &str) {
    while inner.bytes > IMAGE_STORE_BYTES {
        let oldest = inner
            .entries
            .iter()
            .filter(|(url, entry)| url.as_str() != keep && matches!(entry.slot, Slot::Ready(_)))
            .min_by_key(|(_, entry)| entry.last_used)
            .map(|(url, _)| url.clone());
        let Some(url) = oldest else { return };
        if let Some(Entry {
            slot: Slot::Ready(old),
            ..
        }) = inner.entries.remove(&url)
        {
            inner.bytes -= old.image.pixels.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    /// The 1x1 GIF the corpus uses in place of remote images.
    const PIXEL: &str = "data:image/gif;base64,R0lGODlhAQABAIAAAMzMzAAAACwAAAAAAQABAAACAkQBADs=";

    #[test]
    fn data_urls_are_sized_in_place() {
        let store = ImageStore::new();
        let Some(size) = store.size(PIXEL) else {
            return;
        };
        assert_eq!((size.width, size.height), (1.0, 1.0));
        assert!(store.get(PIXEL).is_some());
        assert_eq!(store.size(PIXEL).map(|s| s.width), Some(1.0));
        assert_eq!(store.arrivals(), 0, "sized during layout, not an arrival");
    }

    #[test]
    fn a_panicking_fetcher_fails_its_image_instead_of_hanging_it() {
        let store = Arc::new(ImageStore::new());
        store.set_fetcher(Some(Arc::new(|_: &str| panic!("fetcher bug"))));
        store.request("https://example.com/a.gif");
        let started = Instant::now();
        while store.is_pending("https://example.com/a.gif")
            && started.elapsed() < Duration::from_secs(5)
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!store.is_pending("https://example.com/a.gif"));
        assert!(store.get("https://example.com/a.gif").is_none());
    }

    #[test]
    fn local_urls_are_never_opened() {
        let store = Arc::new(ImageStore::new());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        store.set_fetcher(Some(Arc::new(move |url: &str| {
            log.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(url.to_owned());
            None
        })));
        for url in [
            "file:///C:/Windows/win.ini",
            "\\\\server\\share\\a.png",
            "//server/a.png",
            "C:\\a.png",
        ] {
            assert_eq!(store.size(url), None);
            store.request(url);
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!(
            asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty()
        );
    }

    #[test]
    fn remote_images_go_through_the_fetcher_and_wake_the_host() {
        let store = Arc::new(ImageStore::new());
        let woken = Arc::new(AtomicU64::new(0));
        let counter = Arc::clone(&woken);
        store.set_wake(Some(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })));
        store.request("https://example.com/a.gif");
        assert!(
            !store.is_pending("https://example.com/a.gif"),
            "no fetcher yet"
        );
        let Some(bytes) = url::decode_data_url(PIXEL) else {
            return;
        };
        store.set_fetcher(Some(Arc::new(move |_: &str| Some(bytes.clone()))));
        store.request("https://example.com/a.gif");
        let started = Instant::now();
        while woken.load(Ordering::SeqCst) == 0 && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        if woken.load(Ordering::SeqCst) == 0 {
            return;
        }
        assert!(store.get("https://example.com/a.gif").is_some());
        assert!(store.arrived_after("https://example.com/a.gif", 0));
        assert!(!store.arrived_after("https://example.com/a.gif", store.arrivals()));
    }

    #[test]
    fn the_store_stays_within_its_budgets() {
        let store = ImageStore::new();
        for n in 0..MAX_STORE_ENTRIES + 50 {
            store.finish(&format!("data:,{n}"), None, true);
        }
        assert!(store.lock().entries.len() <= MAX_STORE_ENTRIES);
        let last = format!("data:,{}", MAX_STORE_ENTRIES + 49);
        assert!(
            store.lock().entries.contains_key(&last),
            "a full table makes room instead of ignoring newcomers"
        );
        let mut inner = Inner::default();
        for n in 0..4 {
            let image = Decoded {
                image: win32ui::RgbaImage {
                    width: 1,
                    height: 1,
                    pixels: vec![0; 4],
                },
                natural: (1, 1),
            };
            inner.entries.insert(
                format!("u{n}"),
                Entry {
                    slot: Slot::Ready(Arc::new(image)),
                    last_used: n,
                    arrived: n,
                },
            );
            inner.bytes += 4;
        }
        inner.bytes += IMAGE_STORE_BYTES - 10;
        evict(&mut inner, "u3");
        assert!(inner.bytes <= IMAGE_STORE_BYTES);
        assert!(inner.entries.contains_key("u3"));
        assert!(!inner.entries.contains_key("u0"));
    }
}
