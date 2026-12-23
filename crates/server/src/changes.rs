use std::collections::BTreeSet;
use std::convert::Infallible;
use std::time::Duration;

use axum::extract::State;
use axum::response::Sse;
use axum::response::sse::{Event, KeepAlive};
use futures_util::Stream;
use open_home_app::{Hub, Signal};
use open_home_protocol::{Access, ThingRef};
use serde::Serialize;
use tokio::sync::broadcast::error::{RecvError, TryRecvError};

use crate::Server;
use crate::guard::Anyone;

const GATHER: Duration = Duration::from_millis(40);
const LOOK_AGAIN: Duration = Duration::from_secs(15);

fn event(name: &str, data: &impl Serialize) -> Event {
    Event::default()
        .event(name)
        .json_data(data)
        .unwrap_or_else(|_| Event::default().event("reload").data(""))
}

/// Tells a page or a device about the things it may see, first all of them and then each that
/// changes. What changes many times in a moment is told once. It ends at once with a session
/// or a device that is removed, and looks again who asks every 15 seconds for a token or a session
/// that ran out. A proxy is asked to pass each on at once.
pub async fn follow(
    State(server): State<Server>,
    Anyone(principal, seat): Anyone,
) -> (
    [(&'static str, &'static str); 1],
    Sse<impl Stream<Item = Result<Event, Infallible>>>,
) {
    let stream = async_stream::stream! {
        let mut signals = server.portal.hub.subscribe();
        let mut endings = server.portal.people.follow_endings();
        let mut before = principal.access;
        let all = server.portal.hub.visible(&before);
        let mut known: BTreeSet<_> = all.iter().map(at).collect();
        yield Ok(event("things", &all));
        let first = tokio::time::Instant::now() + LOOK_AGAIN;
        let mut looking = tokio::time::interval_at(first, LOOK_AGAIN);
        loop {
            let mut changed = BTreeSet::new();
            let mut missed = false;
            tokio::select! {
                signal = signals.recv() => match signal {
                    Ok(Signal::Changed(at)) => { changed.insert(at); }
                    Ok(Signal::Event(..)) => continue,
                    Err(RecvError::Lagged(_)) => missed = true,
                    Err(RecvError::Closed) => return,
                },
                ending = endings.changed() => if ending.is_err() { return },
                _ = looking.tick() => {}
            }
            if !changed.is_empty() || missed {
                tokio::time::sleep(GATHER).await;
                loop {
                    match signals.try_recv() {
                        Ok(Signal::Changed(at)) => { changed.insert(at); }
                        Ok(Signal::Event(..)) => {}
                        Err(TryRecvError::Lagged(_)) => missed = true,
                        Err(_) => break,
                    }
                }
            }
            let Some(now) = server.portal.people.look_again(&seat) else {
                return;
            };
            let now = now.access;
            if missed || now != before {
                let all = server.portal.hub.visible(&now);
                known = all.iter().map(at).collect();
                before = now;
                yield Ok(event("things", &all));
                continue;
            }
            for thing in changed {
                if let Some(told) = tell(&server.portal.hub, &now, &mut known, thing) {
                    yield Ok(told);
                }
            }
        }
    };
    let stream = Sse::new(stream).keep_alive(KeepAlive::default());
    ([("x-accel-buffering", "no")], stream)
}

fn at(shown: &open_home_app::Shown) -> ThingRef {
    ThingRef::new(shown.plugin.clone(), shown.thing.id.clone())
}

fn tell(
    hub: &Hub,
    access: &Access,
    known: &mut BTreeSet<ThingRef>,
    thing: ThingRef,
) -> Option<Event> {
    match hub.look(access, &thing) {
        Some(shown) => {
            let told = event("thing", &shown);
            known.insert(thing);
            Some(told)
        }
        None => known.remove(&thing).then(|| event("gone", &thing)),
    }
}
