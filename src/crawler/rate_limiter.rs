use anyhow::Result;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::time::sleep;

#[derive(Clone)]
struct RateLimitState {
    requests_per_second: u32,
    last_request: Option<Instant>,
}

pub struct RateLimiter {
    states: Arc<Mutex<HashMap<String, RateLimitState>>>,
}

impl RateLimiter {
    pub fn new() -> Self {
        Self {
            states: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn set_rate(&self, domain: String, requests_per_second: u32) -> Result<()> {
        let mut states = self.states.lock().unwrap();
        states.insert(
            domain,
            RateLimitState {
                requests_per_second,
                last_request: None,
            },
        );

        Ok(())
    }

    pub async fn wait(&self, domain: &str) -> Result<()> {
        let wait_duration = {
            let mut states = self.states.lock().unwrap();

            if let Some(state) = states.get_mut(domain) {
                if let Some(last) = state.last_request {
                    let elapsed = last.elapsed();
                    let min_interval =
                        Duration::from_secs_f64(1.0 / state.requests_per_second as f64);

                    if elapsed < min_interval {
                        let wait = min_interval - elapsed;
                        state.last_request = Some(Instant::now() + wait);
                        Some(wait)
                    } else {
                        state.last_request = Some(Instant::now());
                        None
                    }
                } else {
                    state.last_request = Some(Instant::now());
                    None
                }
            } else {
                // No rate limit set for this domain
                None
            }
        };

        if let Some(duration) = wait_duration {
            sleep(duration).await;
        }

        Ok(())
    }
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[tokio::test]
    async fn test_rate_limiting() {
        let limiter = RateLimiter::new();
        limiter.set_rate("example.com".to_string(), 2).unwrap();

        let start = Instant::now();

        for _ in 0..3 {
            limiter.wait("example.com").await.unwrap();
        }

        let elapsed = start.elapsed();

        // Should take at least 1 second for 3 requests at 2/sec
        assert!(elapsed.as_secs() >= 1);
    }
}
