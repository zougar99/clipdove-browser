//! A connection kept open for the next request to the same site.
//!
//! A browser that opens a fresh connection and does a fresh TLS handshake for
//! every page spends most of its time introducing itself. `Connection: close`
//! was the right default when this program fetched one page and stopped; it is
//! wrong the moment a person clicks three links on one site.
//!
//! Two rules keep a kept connection honest:
//!
//! * a connection is only reused for the same host *and* port *and* secure
//!   flag, because a connection is to a machine, not to a name;
//! * a connection whose last answer said `Connection: close` is not kept, and
//!   a connection that fails on reuse is dropped rather than retried blindly -
//!   a server is allowed to hang up at any moment and a browser has to cope.
//!
//! What is kept is small on purpose. This is not a request pool with several
//! requests in flight; it is one idle connection per site, so the second page
//! on a site is fast and the fifth does not open five sockets.

use std::collections::BTreeMap;
use std::sync::Mutex;

/// The most idle connections kept at once. Each one is a socket and a TLS
/// session; a browser with more tabs than this is not made faster by keeping
/// more of them, because the person is only reading one.
pub const MAX_IDLE: usize = 8;

/// How long an idle connection is worth keeping. A server that has been idle
/// for a minute may already have dropped its end, and a stale socket costs a
/// failed request plus a retry.
pub const IDLE_SECONDS: u64 = 45;

/// What a kept connection is for: the machine, the port, and whether it is
/// encrypted. Two sites behind one address never share, because the key is
/// the name they were reached by as well.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    pub host: String,
    pub port: u16,
    pub tls: bool,
}

impl Key {
    pub fn new(host: &str, port: u16, tls: bool) -> Key {
        Key { host: host.to_ascii_lowercase(), port, tls }
    }

    /// For the tools panel: "example.com:443 over https".
    pub fn words(&self) -> String {
        format!(
            "{}:{} over {}",
            self.host,
            self.port,
            if self.tls { "https" } else { "http" }
        )
    }
}

/// One kept connection.
///
/// `Box<dyn Any + Send>` rather than a `TcpStream` or a rustls stream: the two
/// kinds of connection are different types and a pool that held only one would
/// have to be written twice. The pool never looks inside; it hands back
/// whatever was put in.
pub struct Idle {
    pub key: Key,
    pub sock: Box<dyn std::any::Any + Send>,
    /// When it was put back, for the age check.
    pub since: u64,
}

/// The connections kept for later.
#[derive(Default)]
pub struct Pool {
    /// Behind a lock because a fetch runs on its own thread and the window
    /// keeps drawing: two tabs finished at the same moment must not write the
    /// map at once.
    inner: Mutex<BTreeMap<Key, Idle>>,
}

impl Pool {
    pub fn new() -> Pool {
        Pool::default()
    }

    /// Take the connection for this address, if one is there and still worth
    /// using.
    ///
    /// A connection that has been idle too long is dropped here rather than
    /// handed out and failed: the person's click should cost a connection,
    /// not a connection *and* a retry.
    pub fn take(&self, key: &Key, now: u64) -> Option<Box<dyn std::any::Any + Send>> {
        let mut map = self.inner.lock().ok()?;
        let idle = map.remove(key)?;
        if now.saturating_sub(idle.since) > IDLE_SECONDS {
            // Too old to trust: drop it and let the caller connect again.
            return None;
        }
        Some(idle.sock)
    }

    /// Put a connection back for the next request.
    ///
    /// When the pool is full the newest is still kept - a person who has just
    /// been reading a site is about to read it again - and the one that has
    /// been idle longest goes.
    pub fn put(&self, key: Key, sock: Box<dyn std::any::Any + Send>, now: u64) {
        let Ok(mut map) = self.inner.lock() else { return };
        if map.len() >= MAX_IDLE && !map.contains_key(&key) {
            let oldest = map
                .iter()
                .min_by_key(|(_, idle)| idle.since)
                .map(|(k, _)| k.clone());
            if let Some(oldest) = oldest {
                map.remove(&oldest);
            }
        }
        map.insert(key.clone(), Idle { key, sock, since: now });
    }

    /// How many are being kept, for the tools panel.
    pub fn len(&self) -> usize {
        self.inner.lock().map(|m| m.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The addresses being kept, for the tools panel.
    pub fn keys(&self) -> Vec<Key> {
        self.inner
            .lock()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// Drop what has been waiting too long.
    pub fn sweep(&self, now: u64) -> usize {
        let Ok(mut map) = self.inner.lock() else { return 0 };
        let before = map.len();
        map.retain(|_, idle| now.saturating_sub(idle.since) <= IDLE_SECONDS);
        before - map.len()
    }

    /// Throw every kept connection away. Called when the cache is cleared and
    /// when a private window closes, because a kept socket remembers a site
    /// the way a cookie does.
    pub fn clear(&self) -> usize {
        let Ok(mut map) = self.inner.lock() else { return 0 };
        let n = map.len();
        map.clear();
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_700_000_000;

    fn sock() -> Box<dyn std::any::Any + Send> {
        Box::new(7u32)
    }

    #[test]
    fn a_connection_is_handed_back_for_the_same_site() {
        let pool = Pool::new();
        let key = Key::new("example.com", 443, true);
        pool.put(key.clone(), sock(), NOW);
        assert!(pool.take(&key, NOW + 1).is_some());
        // Taken once, gone: a connection is one thing, not a supply.
        assert!(pool.take(&key, NOW + 2).is_none());
    }

    #[test]
    fn two_sites_never_share_a_connection() {
        let pool = Pool::new();
        pool.put(Key::new("a.example", 443, true), sock(), NOW);
        assert!(pool.take(&Key::new("b.example", 443, true), NOW).is_none());
    }

    #[test]
    fn a_different_port_or_scheme_is_a_different_connection() {
        let pool = Pool::new();
        pool.put(Key::new("example.com", 443, true), sock(), NOW);
        assert!(pool.take(&Key::new("example.com", 8443, true), NOW).is_none());
        assert!(pool.take(&Key::new("example.com", 443, false), NOW).is_none());
    }

    #[test]
    fn a_name_is_matched_without_its_case() {
        let pool = Pool::new();
        pool.put(Key::new("Example.COM", 443, true), sock(), NOW);
        assert!(pool.take(&Key::new("example.com", 443, true), NOW).is_some());
    }

    #[test]
    fn a_connection_left_too_long_is_thrown_away_rather_than_used() {
        let pool = Pool::new();
        let key = Key::new("example.com", 443, true);
        pool.put(key.clone(), sock(), NOW);
        assert!(pool.take(&key, NOW + IDLE_SECONDS).is_some());
        pool.put(key.clone(), sock(), NOW);
        // One second past the limit: not handed out.
        assert!(pool.take(&key, NOW + IDLE_SECONDS + 1).is_none());
    }

    #[test]
    fn the_pool_has_a_ceiling_and_drops_the_oldest() {
        let pool = Pool::new();
        for i in 0..MAX_IDLE {
            pool.put(Key::new(&format!("s{i}.example"), 443, true), sock(), NOW + i as u64);
        }
        assert_eq!(pool.len(), MAX_IDLE);
        pool.put(Key::new("new.example", 443, true), sock(), NOW + 100);
        assert_eq!(pool.len(), MAX_IDLE);
        // The one that had waited longest is gone.
        assert!(pool.take(&Key::new("s0.example", 443, true), NOW + 100).is_none());
        assert!(pool.take(&Key::new("new.example", 443, true), NOW + 100).is_some());
    }

    #[test]
    fn sweeping_drops_only_the_stale() {
        let pool = Pool::new();
        pool.put(Key::new("old.example", 443, true), sock(), NOW);
        pool.put(Key::new("new.example", 443, true), sock(), NOW + 40);
        assert_eq!(pool.sweep(NOW + IDLE_SECONDS + 1), 1);
        assert_eq!(pool.len(), 1);
        assert!(pool.take(&Key::new("new.example", 443, true), NOW + 41).is_some());
    }

    #[test]
    fn clearing_leaves_nothing() {
        let pool = Pool::new();
        pool.put(Key::new("a.example", 443, true), sock(), NOW);
        pool.put(Key::new("b.example", 80, false), sock(), NOW);
        assert_eq!(pool.clear(), 2);
        assert!(pool.is_empty());
    }

    #[test]
    fn a_key_reads_the_way_a_person_would_say_it() {
        assert_eq!(Key::new("example.com", 443, true).words(), "example.com:443 over https");
        assert_eq!(Key::new("localhost", 8080, false).words(), "localhost:8080 over http");
    }

    #[test]
    fn the_pool_can_be_used_from_two_threads_at_once() {
        let pool = std::sync::Arc::new(Pool::new());
        let mut handles = Vec::new();
        for i in 0..8 {
            let pool = std::sync::Arc::clone(&pool);
            handles.push(std::thread::spawn(move || {
                let key = Key::new(&format!("t{i}.example"), 443, true);
                pool.put(key.clone(), Box::new(i as u32), NOW);
                assert!(pool.take(&key, NOW).is_some());
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        assert!(pool.is_empty(), "a connection was left behind");
    }
}
