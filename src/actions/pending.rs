use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub(super) struct PendingValue<T> {
    expected: T,
    expires_at: Instant,
}

impl<T> PendingValue<T> {
    pub(super) fn new(expected: T, now: Instant, lifetime: Duration) -> Self {
        Self {
            expected,
            expires_at: now + lifetime,
        }
    }

    pub(super) const fn expected(&self) -> &T {
        &self.expected
    }

    pub(super) fn is_expired(&self, now: Instant) -> bool {
        now >= self.expires_at
    }
}

impl<T: Eq> PendingValue<T> {
    pub(super) fn is_settled(&self, persisted: &T, now: Instant) -> bool {
        persisted == &self.expected || self.is_expired(now)
    }
}

pub(super) fn effective_optional_value<T: Clone + Eq>(
    pending_value: &mut Option<PendingValue<T>>,
    persisted_value: Option<&T>,
    now: Instant,
) -> Option<T> {
    let Some(pending) = pending_value else {
        return persisted_value.cloned();
    };

    if persisted_value.is_some_and(|persisted| pending.is_settled(persisted, now))
        || pending.is_expired(now)
    {
        *pending_value = None;
        persisted_value.cloned()
    } else {
        Some(pending.expected().clone())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{PendingValue, effective_optional_value};

    #[test]
    fn uses_the_pending_value_until_persistence_catches_up() {
        let now = Instant::now();
        let mut pending = Some(PendingValue::new("new", now, Duration::from_secs(3)));

        assert_eq!(
            effective_optional_value(&mut pending, Some(&"old"), now),
            Some("new")
        );
        assert!(pending.is_some());
    }

    #[test]
    fn clears_a_confirmed_or_expired_pending_value() {
        let now = Instant::now();
        let mut confirmed = Some(PendingValue::new("new", now, Duration::from_secs(3)));
        assert_eq!(
            effective_optional_value(&mut confirmed, Some(&"new"), now),
            Some("new")
        );
        assert!(confirmed.is_none());

        let mut expired = Some(PendingValue::new("new", now, Duration::from_secs(3)));
        assert_eq!(
            effective_optional_value(&mut expired, Some(&"old"), now + Duration::from_secs(3),),
            Some("old")
        );
        assert!(expired.is_none());
    }
}
