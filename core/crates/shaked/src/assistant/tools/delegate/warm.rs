//! Warming the prompt cache. Subagents with the same model, instructions and tools send the same
//! prompt prefix, and a cache entry can be read once the provider has begun to answer. So of
//! [`WARM_FROM`] or more with one prefix, the first starts alone and the rest when its answer
//! begins to stream, or when its call ends in any way. Nothing ever waits for nothing: a group
//! too small, or a conversation without the cache, starts at once.

use std::time::Duration;

use tokio::sync::watch;

/// The fewest subagents with one prefix that start one after another (our own E8: 83% of the
/// prompt read from the cache instead of 7%).
pub const WARM_FROM: usize = 3;
/// The longest the others wait. A prompt is cached once the provider has read it, which takes
/// seconds; longer waits only cost time.
pub const WARM_WAIT: Duration = Duration::from_secs(15);

/// What a subagent gives those that wait for it: the word to start.
#[derive(Default)]
pub struct Warm(Option<watch::Sender<bool>>);

impl Warm {
    /// Lets those that wait start. Dropping it does the same, so a subagent that ends in any way
    /// never keeps the others waiting.
    pub fn go(&mut self) {
        if let Some(start) = self.0.take() {
            let _ = start.send(true);
        }
    }
}

/// How one subagent starts: what it waits for first, and what it gives those that wait for it.
#[derive(Default)]
pub struct Start {
    pub after: Option<watch::Receiver<bool>>,
    pub warm: Warm,
}

impl Start {
    /// Waits for the word to start, if there is one to wait for, at most [`WARM_WAIT`]: a first
    /// call that stalls, or goes straight to its tool calls, must not keep the others waiting.
    pub async fn ready(&mut self) {
        self.ready_within(WARM_WAIT).await;
    }

    async fn ready_within(&mut self, wait: Duration) {
        if let Some(mut after) = self.after.take() {
            let _ = tokio::time::timeout(wait, after.wait_for(|go| *go)).await;
        }
    }
}

/// How each subagent starts, in order, given the prompt prefix of each, and whether to warm.
pub fn starts<P: PartialEq>(prefixes: &[P], warm: bool) -> Vec<Start> {
    let mut out: Vec<Start> = prefixes.iter().map(|_| Start::default()).collect();
    if !warm {
        return out;
    }
    for (first, prefix) in prefixes.iter().enumerate() {
        let same: Vec<usize> = (0..prefixes.len())
            .filter(|&i| prefixes[i] == *prefix)
            .collect();
        if same[0] != first || same.len() < WARM_FROM {
            continue;
        }
        let (start, started) = watch::channel(false);
        out[first].warm = Warm(Some(start));
        for &i in &same[1..] {
            out[i].after = Some(started.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waits(starts: &[Start]) -> Vec<bool> {
        starts.iter().map(|s| s.after.is_some()).collect()
    }

    /// Only a group of three or more waits, and only behind its own first one.
    #[test]
    fn only_a_large_group_waits_for_its_first() {
        let prefixes = ["a", "b", "a", "b", "a", "c"];
        assert_eq!(
            waits(&starts(&prefixes, true)),
            [false, false, true, false, true, false]
        );
        assert_eq!(waits(&starts(&prefixes, false)), [false; 6]);
        assert_eq!(waits(&starts(&["a", "a"], true)), [false, false]);
        assert_eq!(WARM_FROM, 3);
    }

    /// The rest start when the first one says so, or when it ends without a word.
    #[tokio::test]
    async fn the_rest_start_when_the_first_begins_or_ends() {
        let mut said = starts(&["a"; 3], true);
        said[0].warm.go();
        for start in &mut said[1..] {
            start.ready().await;
        }
        let mut dropped = starts(&["a"; 3], true);
        drop(std::mem::take(&mut dropped[0].warm));
        for start in &mut dropped[1..] {
            start.ready().await;
        }
    }

    /// When the first one says nothing for long, the rest start anyway.
    #[tokio::test]
    async fn the_rest_wait_for_a_silent_first_one_only_so_long() {
        let mut silent = starts(&["a"; 3], true);
        let wait = Duration::from_millis(50);
        let waited = tokio::time::timeout(wait * 20, silent[1].ready_within(wait)).await;
        assert!(waited.is_ok(), "it never started");
        assert!(silent[0].warm.0.is_some(), "the first one is still working");
        assert_eq!(WARM_WAIT.as_secs(), 15);
    }
}
