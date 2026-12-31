//! A transport owns exactly one negotiation. The helper run is a local lookup key only;
//! it is never a UI number or a duration relative to the host clock.
use super::logging::CAPABILITY_TIMEOUT;
use super::protocol::Inbound;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Peer {
    pub run: u64,
    pub connection: u64,
}

#[derive(Default)]
pub(crate) struct Timeline {
    offer: Option<(String, Instant)>,
    pub peer: Option<Peer>,
    /// The writer can be confirmed before the journal offer is accepted.
    pub recording_confirmed: bool,
    highest: u64,
    header: Option<u64>,
    batch: bool,
    pub number: u64,
}

fn number(field: &str) -> Option<u64> {
    if field.starts_with('0') || !field.bytes().all(|b| b.is_ascii_digit()) { return None; }
    field.parse().ok()
}

impl Timeline {
    pub fn open(&mut self, process: &str, request: String, now: Instant) -> String {
        let open = format!("readboardJournalOpen {process} {request}");
        self.offer = Some((request, now + CAPABILITY_TIMEOUT));
        open
    }

    pub fn open_failed(&mut self) {
        self.offer = None;
    }

    /// The caller commits this peer only after writing Accept to this same pipe.
    pub fn ready(&mut self, process: &str, line: &str, now: Instant) -> Option<(String, Peer)> {
        let (request, deadline) = self.offer.as_ref()?;
        let mut fields = line.split(' ');
        if now >= *deadline || fields.next()? != "readboardJournalReady"
            || fields.next()? != process || fields.next()? != request { return None; }
        let peer = Peer { run: number(fields.next()?)?, connection: number(fields.next()?)? };
        if fields.next().is_some() { return None; }
        let accept = format!("readboardJournalAccept {process} {request} {} {}", peer.run, peer.connection);
        self.offer = None;
        Some((accept, peer))
    }

    /// Reserve each header once, even if its batch is subsequently interrupted.
    pub fn header(&mut self, line: &str) -> Option<()> {
        let peer = self.peer?;
        let mut fields = line.split(' ');
        if fields.next()? != "readboardJournalFrame" || number(fields.next()?)? != peer.run
            || number(fields.next()?)? != peer.connection { return None; }
        let frame = number(fields.next()?)?;
        if fields.next().is_some() || frame <= self.highest { return None; }
        self.highest = frame;
        if self.batch { return None; }
        self.header = Some(frame);
        Some(())
    }

    pub fn interrupt(&mut self) -> Option<u64> {
        self.header.take()
    }

    /// Only a contiguous group of context, rows and end can spend the header. A
    /// second header must not be attached to rows already in the session's buffer.
    pub fn observe(&mut self, line: &Inbound) -> Option<u64> {
        match line {
            Inbound::Row(_) | Inbound::FoxMoveNumber(_) | Inbound::LastMoveSource(_)
            | Inbound::SyncPlatform { .. } | Inbound::RoomToken(_) | Inbound::LiveTitleMove(_)
            | Inbound::RecordCurrentMove(_) | Inbound::RecordTotalMove(_) | Inbound::RecordAtEnd(_)
            | Inbound::RecordTitleFingerprint(_) | Inbound::ForceRebuild => self.batch = true,
            Inbound::End => {
                self.number += 1;
                self.batch = false;
                return self.header.take();
            }
            _ => {
                if matches!(line, Inbound::Start(_) | Inbound::Clear | Inbound::StopSync | Inbound::EndSync) {
                    self.batch = false;
                }
                return self.interrupt();
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_outstanding_offer_and_a_complete_batch_can_link_a_frame() {
        let mut t = Timeline::default();
        let now = Instant::now();
        t.open("a", "r".into(), now);
        for line in ["readboardJournalReady b r 1 2", "readboardJournalReady a old 1 2",
            "readboardJournalReady a r 0 2", "readboardJournalReady a r 1 2 extra"] {
            assert!(t.ready("a", line, now).is_none());
        }
        let ready = "readboardJournalReady a r 1798537720660147376 2";
        assert!(t.ready("a", ready, now + CAPABILITY_TIMEOUT).is_none());
        t.open("a", "new".into(), now);
        assert!(t.ready("a", ready, now).is_none());
        let (accept, peer) = t.ready("a", "readboardJournalReady a new 1798537720660147376 2", now).unwrap();
        assert_eq!(accept, "readboardJournalAccept a new 1798537720660147376 2");
        t.peer = Some(peer);
        let header = "readboardJournalFrame 1798537720660147376 2 3";
        assert!(t.header("readboardJournalFrame 1798537720660147377 2 3").is_none());
        assert!(t.header("readboardJournalFrame 1798537720660147376 1 3").is_none());
        t.header(header).unwrap();
        t.observe(&Inbound::ForceRebuild);
        t.observe(&Inbound::Row(Some(vec![1])));
        assert_eq!(t.observe(&Inbound::End), Some(3));
        assert!(t.header(header).is_none());
        assert_eq!(t.observe(&Inbound::End), None);
        t.header("readboardJournalFrame 1798537720660147376 2 4").unwrap();
        t.observe(&Inbound::Row(None));
        assert_eq!(t.observe(&Inbound::Other), Some(4));
        assert!(t.header("readboardJournalFrame 1798537720660147376 2 5").is_none());
        assert_eq!(t.observe(&Inbound::End), None);
    }
}
