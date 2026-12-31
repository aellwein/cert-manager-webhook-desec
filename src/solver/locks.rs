//! Keeps calls that change the same record apart.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

/// One lock for each name that is in use.
#[derive(Default)]
pub struct Locks(Mutex<HashMap<String, Arc<AsyncMutex<()>>>>);

impl Locks {
    /// Waits until nothing else holds `name`, and holds it until the guard is dropped.
    pub async fn hold(&self, name: String) -> OwnedMutexGuard<()> {
        let lock = {
            // The map stays usable if a thread panicked while it had it.
            let mut locks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            // Holders and waiters have a reference of their own, so the others are not in use.
            locks.retain(|_, lock| Arc::strong_count(lock) > 1);
            Arc::clone(locks.entry(name).or_default())
        };
        lock.lock_owned().await
    }
}

#[cfg(test)]
mod tests {
    use std::{pin::pin, time::Duration};

    use tokio::time;

    use super::*;

    const WAIT: Duration = Duration::from_millis(20);

    #[tokio::test]
    async fn lets_one_hold_a_name_at_a_time() {
        let locks = Locks::default();
        let first = locks.hold("a".to_owned()).await;
        let mut second = pin!(locks.hold("a".to_owned()));

        assert!(time::timeout(WAIT, &mut second).await.is_err());

        drop(first);
        assert!(time::timeout(WAIT, &mut second).await.is_ok());
    }

    #[tokio::test]
    async fn does_not_make_other_names_wait() {
        let locks = Locks::default();
        let _first = locks.hold("a".to_owned()).await;

        let other = time::timeout(WAIT, locks.hold("b".to_owned())).await;

        assert!(other.is_ok());
    }

    #[tokio::test]
    async fn forgets_names_that_are_not_in_use() {
        let locks = Locks::default();
        drop(locks.hold("a".to_owned()).await);

        let _held = locks.hold("b".to_owned()).await;

        assert_eq!(locks.0.lock().unwrap().len(), 1);
    }
}
