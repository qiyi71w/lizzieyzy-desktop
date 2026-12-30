//! Managed history is independent of both text channels and the legacy capture bit.
//! The challenge stays on this transport, never in the view, settings or journal.
use super::{logging::CAPABILITY_TIMEOUT, timeline::Peer};
use crate::api::{CaptureRange, CaptureState, CaptureStats, CaptureView};
use crate::settings::{CaptureConsent, BoardCaptureSettings};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Mode {
    #[default]
    Off,
    Normal,
    All,
    Clear,
}

#[derive(Default)]
pub(crate) struct History {
    identity: String,
    request: u64,
    waiting: bool,
    pub deadline: Option<Instant>,
    pub mode: Mode,
    pub view: CaptureView,
}

impl History {
    pub fn open(&mut self, process: &str, peer: Peer, now: Instant) -> String {
        self.identity = format!("{process} {} {}", peer.run, peer.connection);
        self.request = 1;
        self.waiting = true;
        self.deadline = Some(now + CAPABILITY_TIMEOUT);
        format!("readboardHistoryOpen {} 1", self.identity)
    }

    pub fn set(&mut self, mode: Mode, settings: BoardCaptureSettings, now: Instant) -> String {
        self.mode = mode;
        self.view = CaptureView {
            settings,
            session: self.view.session,
            generation: self.view.generation + 1,
            state: CaptureState::Waiting,
            boosted: mode == Mode::All,
            clearing: mode == Mode::Clear,
            ..CaptureView::default()
        };
        self.request += 1;
        self.waiting = true;
        self.deadline = Some(now + CAPABILITY_TIMEOUT);
        let name = match mode { Mode::Normal => "normal", Mode::All => "all", Mode::Off => "off", Mode::Clear => "clear" };
        let session = if mode == Mode::All { self.view.session } else { 0 };
        format!("readboardHistorySet {} {} {} {name} {} {} {session}", self.identity, self.request,
            self.view.generation, u64::from(settings.mib) << 20, settings.days)
    }

    /// Only one outstanding request. After silence invalidate the receipt and ask again;
    /// a query can never retry a grant or a destructive operation.
    pub fn tick(&mut self, now: Instant) -> Option<String> {
        if now < self.deadline? { return None; }
        if self.view.generation == 0 {
            self.deadline = None;
            self.waiting = false;
            return None;
        }
        if self.waiting {
            self.view.state = CaptureState::Unknown;
            self.view.stats = None;
        }
        self.request += 1;
        self.waiting = true;
        self.deadline = Some(now + CAPABILITY_TIMEOUT);
        Some(format!("readboardHistoryQuery {} {}", self.identity, self.request))
    }

    /// None rejects the line. A successful probe alone can trigger a new Set.
    pub fn receive(&mut self, line: &str, settings: BoardCaptureSettings, now: Instant) -> Option<Option<String>> {
        if !self.waiting || now >= self.deadline? { return None; }
        let (verb, rest) = line.split_once(' ')?;
        let mut fields = rest.strip_prefix(&self.identity)?.strip_prefix(' ')?.split(' ');
        if number(fields.next()?)? != self.request { return None; }
        if self.view.generation == 0 {
            let nonce = fields.next()?;
            if verb != "readboardHistoryReady" || nonce.len() != 32 || !nonce.bytes().all(|b| b.is_ascii_hexdigit())
                || fields.next()? != "2" || fields.next().is_some() { return None; }
            self.identity.push(' ');
            self.identity.push_str(nonce);
            let mode = if settings.consent == CaptureConsent::Allowed { Mode::Normal } else { Mode::Off };
            return Some(Some(self.set(mode, settings, now)));
        }
        if verb != "readboardHistoryObserved" || number(fields.next()?)? != self.view.generation { return None; }
        // The helper demotes all to normal at sync stop without changing generation.
        let actual = match (fields.next()?, self.mode) {
            ("off", Mode::Off | Mode::Clear) => CaptureState::Off,
            ("normal", Mode::Normal | Mode::All) => CaptureState::Normal,
            ("all", Mode::All) => CaptureState::All,
            _ => return None,
        };
        let health = fields.next()?;
        let applied = number(fields.next()?)?;
        if applied > self.view.generation || number(fields.next()?)? != u64::from(settings.mib) << 20
            || number(fields.next()?)? != u64::from(settings.days) { return None; }
        let used = number(fields.next()?)?;
        let (first_ms, last_ms) = period(&mut fields)?;
        let stats = CaptureStats {
            used, first_ms, last_ms,
            failed: gap(&mut fields)?, dropped: gap(&mut fields)?,
            removed: gap(&mut fields)?, damaged: gap(&mut fields)?,
        };
        number(fields.next()?)?; // queued samples and bytes
        number(fields.next()?)?;
        let session = number(fields.next()?)?;
        if fields.next().is_some() || (actual == CaptureState::All && (session == 0 || session != self.view.session)) { return None; }
        let state = match health {
            "pending" => CaptureState::Waiting,
            "ready" if applied != self.view.generation || (self.mode == Mode::Clear && (used != 0 || first_ms.is_some())) => CaptureState::Waiting,
            "ready" => actual,
            "space" => CaptureState::Space,
            "storage" => CaptureState::Storage,
            "limit" => CaptureState::Limit,
            _ => return None,
        };
        if actual == CaptureState::Normal {
            self.mode = Mode::Normal;
            self.view.boosted = false;
        }
        if state == CaptureState::Off {
            self.mode = Mode::Off;
            self.view.clearing = false;
        }
        self.view.session = session;
        self.view.state = state;
        self.view.stats = (applied == self.view.generation).then_some(stats);
        self.waiting = false;
        self.deadline = Some(now + if state == CaptureState::Waiting { Duration::from_millis(350) } else { Duration::from_secs(2) });
        Some(None)
    }
}

fn number(s: &str) -> Option<u64> {
    if s.len() > 19 || !s.bytes().all(|b| b.is_ascii_digit()) { return None; }
    s.parse().ok().filter(|&n| n <= i64::MAX as u64)
}

fn period(fields: &mut std::str::Split<'_, char>) -> Option<(Option<i64>, Option<i64>)> {
    let first = number(fields.next()?)?;
    let last = number(fields.next()?)?;
    if first > last || last > 3_155_378_975_999_999_999 { return None; }
    let ms = |ticks: u64| (ticks != 0).then(|| (ticks / 10_000) as i64 - 62_135_596_800_000);
    Some((ms(first), ms(last)))
}

fn gap(fields: &mut std::str::Split<'_, char>) -> Option<CaptureRange> {
    let count = number(fields.next()?)?;
    let (first_ms, last_ms) = period(fields)?;
    Some(CaptureRange { count, first_ms, last_ms })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_receipts_cannot_restore_sampling_or_confirm_a_clear() {
        let mut h = History::default();
        let mut s = BoardCaptureSettings::default();
        let now = Instant::now();
        h.open("P", Peer { run: 1798541045214132499, connection: 3 }, now);
        let ready = "readboardHistoryReady P 1798541045214132499 3 1 d017a42710024e6ba4fde03ee8fda47c 2";
        assert!(h.receive(&ready.replace("47c 2", "47c 1"), s, now).is_none());
        assert!(h.receive(ready, s, now + CAPABILITY_TIMEOUT).is_none());
        assert!(h.receive(&ready.replace(" 3 ", " 4 "), s, now).is_none());
        assert!(h.receive(ready, s, now).unwrap().unwrap().ends_with(" 2 1 off 2147483648 7 0"));
        s.consent = CaptureConsent::Allowed;
        h.view.session = 9;
        assert!(h.set(Mode::All, s, now).ends_with(" 7 9"));
        let observed = "readboardHistoryObserved P 1798541045214132499 3 d017a42710024e6ba4fde03ee8fda47c 3 2 all ready 1 2147483648 7 1314 639341378453374142 639341378453767504 2 639341378453433001 639341378453439234 0 0 0 0 0 0 0 0 0 0 0 9";
        assert!(h.receive(&observed.replace("0 9", "0 10"), s, now).is_none());
        h.receive(observed, s, now).unwrap();
        assert_eq!(h.view.state, CaptureState::Waiting);
        let now = now + Duration::from_secs(1);
        assert!(h.tick(now).unwrap().ends_with(" 4"));
        let receipt = observed.replace("3 2 all ready 1", "4 2 all ready 2");
        assert!(h.receive(&receipt.replace("d017", "0000"), s, now).is_none());
        h.receive(&receipt, s, now).unwrap();
        assert_eq!(h.view.state, CaptureState::All);
        assert_eq!(h.view.stats.unwrap().failed.count, 2);
        h.set(Mode::Clear, s, now);
        assert!(h.receive(&receipt, s, now).is_none());
        assert!(h.receive(ready, s, now).is_none());
        let clear = observed.replace("3 2 all ready 1", "5 3 off ready 3");
        h.receive(&clear, s, now).unwrap();
        assert!(h.view.clearing);
        let now = now + Duration::from_secs(1);
        h.tick(now).unwrap();
        let empty = clear.replace("5 3 off", "6 3 off").replace("1314 639341378453374142 639341378453767504", "0 0 0");
        h.receive(&empty, s, now).unwrap();
        assert_eq!(h.view.state, CaptureState::Off);
        assert!(!h.view.clearing);
    }
}
