#![cfg(feature = "sync")]

// Regression: `KeyLockMap::key_lock` can hand out a stale per-key lock.
//
// `insert_if_not_present` loads the existing bucket pointer, compares keys, and
// then clones the lock out of that bucket. If the current holder drops its
// `KeyLock` in between (count == 2, so it removes the entry from the lock map),
// the caller gets the removed mutex. A later caller inserts a fresh mutex for
// the same key, so two writers run inside the key-locked section at once.
//
// Thread B is paused inside `K::eq` during its key-lock lookup to make the
// interleaving deterministic.

use std::{
    cell::{Cell, RefCell},
    hash::{Hash, Hasher},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    time::Duration,
};

use moka::sync::Cache;

const T: Duration = Duration::from_secs(10);

type Gate = (Sender<()>, Receiver<()>);

thread_local! {
    // When set, the next `K::eq` on this thread signals and blocks.
    static EQ_GATE: RefCell<Option<Gate>> = const { RefCell::new(None) };
    // When set, the next `V::clone` on this thread is tracked as a
    // critical-section entry, and optionally blocks.
    static CLONE_TRACKED: Cell<bool> = const { Cell::new(false) };
    static CLONE_GATE: RefCell<Option<Gate>> = const { RefCell::new(None) };
}

#[derive(Clone, Debug)]
struct K(u32);

impl Hash for K {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl PartialEq for K {
    fn eq(&self, other: &Self) -> bool {
        if let Some((entered, release)) = EQ_GATE.with(|g| g.borrow_mut().take()) {
            entered.send(()).unwrap();
            release.recv_timeout(T).expect("eq gate never released");
        }
        self.0 == other.0
    }
}

impl Eq for K {}

#[derive(Default)]
struct Tracker {
    inside: AtomicUsize,
    max_inside: AtomicUsize,
}

#[derive(Debug)]
struct V(Arc<Tracker>);

impl std::fmt::Debug for Tracker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tracker")
    }
}

impl Clone for V {
    fn clone(&self) -> Self {
        if CLONE_TRACKED.with(|t| t.replace(false)) {
            let now = self.0.inside.fetch_add(1, Ordering::SeqCst) + 1;
            self.0.max_inside.fetch_max(now, Ordering::SeqCst);
            if let Some((entered, release)) = CLONE_GATE.with(|g| g.borrow_mut().take()) {
                entered.send(()).unwrap();
                release.recv_timeout(T).expect("clone gate never released");
            } else {
                // Give an overlapping writer time to be observed.
                std::thread::sleep(Duration::from_millis(50));
            }
            self.0.inside.fetch_sub(1, Ordering::SeqCst);
        }
        V(Arc::clone(&self.0))
    }
}

fn gate() -> (Gate, Sender<()>, Receiver<()>) {
    let (entered_tx, entered_rx) = channel();
    let (release_tx, release_rx) = channel();
    ((entered_tx, release_rx), release_tx, entered_rx)
}

#[test]
fn key_lock_keeps_writers_on_same_key_mutually_exclusive() {
    let cache: Cache<K, V> = Cache::builder()
        .max_capacity(100)
        .eviction_listener(|_, _, _| {})
        .build();
    let tracker = Arc::new(Tracker::default());

    std::thread::scope(|s| {
        // 1. A inserts; its value clone (inside the key-locked section) blocks.
        let (a_clone_gate, a_release, a_entered) = gate();
        let a = s.spawn({
            let cache = cache.clone();
            let v = V(Arc::clone(&tracker));
            move || {
                CLONE_TRACKED.with(|t| t.set(true));
                CLONE_GATE.with(|g| *g.borrow_mut() = Some(a_clone_gate));
                cache.insert(K(1), v);
            }
        });
        a_entered
            .recv_timeout(T)
            .expect("A never entered critical section");

        // 2. B inserts the same key; it blocks inside eq during the key-lock
        //    lookup (after loading A's lock bucket pointer).
        let (b_eq_gate, b_eq_release, b_eq_entered) = gate();
        let (b_clone_gate, b_clone_release, b_clone_entered) = gate();
        let b = s.spawn({
            let cache = cache.clone();
            let v = V(Arc::clone(&tracker));
            move || {
                EQ_GATE.with(|g| *g.borrow_mut() = Some(b_eq_gate));
                CLONE_TRACKED.with(|t| t.set(true));
                CLONE_GATE.with(|g| *g.borrow_mut() = Some(b_clone_gate));
                cache.insert(K(1), v);
            }
        });
        b_eq_entered
            .recv_timeout(T)
            .expect("B never reached gated eq");

        // 3. Release A. It finishes and drops its KeyLock, removing the lock
        //    from the lock map.
        a_release.send(()).unwrap();
        a.join().unwrap();

        // 4. Release B's eq. With the bug, B gets the removed lock and enters
        //    the critical section. With correct locking it also enters (A is
        //    gone).
        b_eq_release.send(()).unwrap();
        b_clone_entered
            .recv_timeout(T)
            .expect("B never entered critical section");

        // 5. C inserts the same key while B is inside. Correct locking makes C
        //    wait for B; with the bug C gets a fresh lock and enters too.
        let c = s.spawn({
            let cache = cache.clone();
            let v = V(Arc::clone(&tracker));
            move || {
                CLONE_TRACKED.with(|t| t.set(true));
                cache.insert(K(1), v);
            }
        });
        // Give C a chance to (incorrectly) run concurrently with B.
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while tracker.max_inside.load(Ordering::SeqCst) < 2 && std::time::Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        b_clone_release.send(()).unwrap();
        b.join().unwrap();
        c.join().unwrap();
    });

    let max = tracker.max_inside.load(Ordering::SeqCst);
    println!("max concurrent writers inside key-locked section: {max}");
    assert_eq!(
        max, 1,
        "two inserts on the same key ran inside the key-locked section at once"
    );
}
