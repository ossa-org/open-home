use std::collections::BTreeSet;
use std::convert::Infallible;
use std::time::Duration;

use axum::extract::State;
use axum::response::Sse;
use axum::response::sse::{Event, KeepAlive};
use futures_util::Stream;
use open_home_app::{Hub, Signal, SignedIn};
use open_home_protocol::{Access, ThingRef};
use serde::Serialize;
use tokio::sync::broadcast::error::{RecvError, TryRecvError};

use crate::Server;
use crate::guard::Who;

const GATHER: Duration = Duration::from_millis(40);

fn event(name: &str, data: &impl Serialize) -> Event {
    Event::default()
        .event(name)
        .json_data(data)
        .unwrap_or_else(|_| Event::default().event("reload").data(""))
}

/// Tells a page about the things it may see, first all of them and then each that changes. What
/// changes many times in a moment is told once. A proxy is asked to pass each on at once.
pub async fn follow(
    State(server): State<Server>,
    Who(who): Who,
) -> (
    [(&'static str, &'static str); 1],
    Sse<impl Stream<Item = Result<Event, Infallible>>>,
) {
    let stream = async_stream::stream! {
        let mut signals = server.portal.hub.subscribe();
        let access = |who: &SignedIn| who.principal.access.clone();
        let mut before = access(&who);
        let all = server.portal.hub.visible(&before);
        let mut known: BTreeSet<_> = all.iter().map(at).collect();
        yield Ok(event("things", &all));
        loop {
            let mut changed = BTreeSet::new();
            let mut missed = false;
            match signals.recv().await {
                Ok(Signal::Changed(at)) => { changed.insert(at); }
                Ok(Signal::Event(..)) => continue,
                Err(RecvError::Lagged(_)) => missed = true,
                Err(RecvError::Closed) => return,
            }
            tokio::time::sleep(GATHER).await;
            loop {
                match signals.try_recv() {
                    Ok(Signal::Changed(at)) => { changed.insert(at); }
                    Ok(Signal::Event(..)) => {}
                    Err(TryRecvError::Lagged(_)) => missed = true,
                    Err(_) => break,
                }
            }
            let Some(who) = server.portal.people.by_session(&who.session) else {
                return;
            };
            let now = access(&who);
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
