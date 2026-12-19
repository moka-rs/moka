#[cfg(feature = "sync")]
#[test]
fn sync_remove_returns_none_for_expired_entry() {
    use moka::sync::Cache;
    use std::time::Duration;

    let cache = Cache::builder()
        .time_to_live(Duration::from_millis(10))
        .build();
    cache.insert(1, "value");
    std::thread::sleep(Duration::from_millis(50));

    assert_eq!(cache.get(&1), None);
    assert_eq!(cache.remove(&1), None);
}

#[cfg(feature = "future")]
#[tokio::test]
async fn future_remove_returns_none_for_expired_entry() {
    use moka::future::Cache;
    use std::time::Duration;

    let cache = Cache::builder()
        .time_to_live(Duration::from_millis(10))
        .build();
    cache.insert(1, "value").await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    assert_eq!(cache.get(&1).await, None);
    assert_eq!(cache.remove(&1).await, None);
}
