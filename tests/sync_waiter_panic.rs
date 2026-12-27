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
