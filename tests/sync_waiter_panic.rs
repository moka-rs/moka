#![cfg(feature = "sync")]

use moka::sync::Cache;
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn get_with_recovers_after_weigher_panics() {
    let panic_once = AtomicBool::new(true);
    let cache = Cache::builder()
        .max_capacity(10)
        .weigher(move |_: &u8, _: &u32| {
            if panic_once.swap(false, Ordering::SeqCst) {
                panic!("weigher panic");
            }
            1
        })
        .build();

    let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        cache.get_with(1, || 100);
    }));
    assert!(first.is_err());

    assert_eq!(cache.get_with(1, || 200), 200);
    assert_eq!(cache.get(&1), Some(200));
}

#[test]
fn compute_cleanup_skips_key_comparisons_during_unwind() {
    static COMPARED_DURING_UNWIND: AtomicBool = AtomicBool::new(false);

    #[derive(Eq)]
    struct Key(u8);

    impl std::hash::Hash for Key {
        fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
            state.write_u8(0);
        }
    }

    impl PartialEq for Key {
        fn eq(&self, other: &Self) -> bool {
            if std::thread::panicking() {
                COMPARED_DURING_UNWIND.store(true, Ordering::Relaxed);
            }
            self.0 == other.0
        }
    }

    let cache = Cache::<Key, u32>::new(10);
    // Keep a colliding waiter in the probe path during the inner panic.
    cache.entry(Key(1)).and_upsert_with(|_| {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            cache
                .entry(Key(2))
                .and_upsert_with(|_| panic!("compute panic"));
        }));
        assert!(result.is_err());
        assert!(!COMPARED_DURING_UNWIND.load(Ordering::Relaxed));
        1
    });
    assert_eq!(*cache.entry(Key(2)).and_upsert_with(|_| 2).value(), 2);
}
