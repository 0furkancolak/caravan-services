use std::time::Duration;

const FIRST_DELAY: Duration = Duration::from_secs(1);
const LONGEST_DELAY: Duration = Duration::from_secs(30);
pub const MAX_ATTEMPTS: u32 = 10;
/// A service that ran this long was healthy, so its next failure starts a new series.
const STABLE_UPTIME: Duration = Duration::from_secs(60);

/// Counts the automatic restarts in a row and lengthens the pause between them.
#[derive(Default)]
pub struct Backoff {
    attempts: u32,
}

impl Backoff {
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// Returns the pause before the next start, or nothing when it is time to give up.
    pub fn next_delay(&mut self, uptime: Option<Duration>) -> Option<Duration> {
        if uptime.is_some_and(|uptime| uptime >= STABLE_UPTIME) {
            self.attempts = 0;
        }
        if self.attempts == MAX_ATTEMPTS {
            return None;
        }
        let delay = FIRST_DELAY.saturating_mul(2_u32.saturating_pow(self.attempts)).min(LONGEST_DELAY);
        self.attempts += 1;
        Some(delay)
    }
}
