use std::sync::atomic::Ordering;
use std::time::Duration;

use open_home_documents::Archive;
use open_home_protocol::{
    Access, Act, Action, FailureCode, Grant, Level, PluginId, Target, ThingRef, Trace,
};
use serde_json::json;
use tokio::time::sleep;

use crate::testing::{Bench, bench, write};
use crate::{Board, Choices, Every, Health, NewPerson, Place, Principal, Role, SignedIn};

fn with(target: Target, level: Level) -> Principal {
    Principal {
        name: "Ola".to_owned(),
        access: Access(vec![Grant { target, level }]),
    }
}

fn lamp(plugin: &PluginId) -> ThingRef {
    ThingRef::new(plugin.clone(), "lamp")
}

async fn is_on(bench: &Bench, admin: &SignedIn, plugin: &PluginId) -> serde_json::Value {
    sleep(Duration::from_millis(20)).await;
    let shown = bench
        .portal
        .hub
        .look(&admin.principal.access, &lamp(plugin));
    shown.expect("lamp").thing.values["on"].clone()
}

#[tokio::test(start_paused = true)]
async fn a_person_does_what_their_role_says_and_nothing_else() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let lamps = bench.install("lamps@1").await;
    assert_eq!(is_on(&bench, &admin, &lamps).await, json!(false));
    let hub = &bench.portal.hub;
    let code = |outcome: crate::Outcome<_>| outcome.map_err(|failure| failure.code);

    let stranger = Principal {
        name: "Ewa".to_owned(),
        access: Access::default(),
    };
    assert!(hub.visible(&stranger.access).is_empty());
    assert_eq!(hub.caller(&stranger, &lamps), None);
    assert_eq!(
        code(hub.act(&stranger, write(&lamps, true)).await),
        Err(FailureCode::NotFound),
        "a thing out of sight does not exist"
    );

    let guest = with(
        Target::Area {
            area: "Kitchen".to_owned(),
        },
        Level::View,
    );
    assert_eq!(hub.visible(&guest.access).len(), 1);
    assert_eq!(
        code(hub.act(&guest, write(&lamps, true)).await),
        Err(FailureCode::Refused)
    );

    let family = with(Target::Everything, Level::Control);
    assert!(hub.act(&family, write(&lamps, true)).await.is_ok());
    assert_eq!(is_on(&bench, &admin, &lamps).await, json!(true));
    let reset = Act::call("lamp", "reset", json!(null)).at(lamps.clone());
    assert_eq!(
        code(hub.act(&family, reset.clone()).await),
        Err(FailureCode::Refused)
    );
    assert!(hub.act(&admin.principal, reset).await.is_ok());

    let outcomes: Vec<_> = bench
        .portal
        .meter
        .spans(Some(&lamps))
        .iter()
        .map(|span| span.outcome)
        .collect();
    assert_eq!(
        outcomes,
        ["done", "refused", "done", "refused", "not-found"]
    );
    sleep(Duration::from_millis(10)).await;
    let audit = bench.portal.audit.latest(10).await.expect("audit");
    assert_eq!(audit.len(), 5, "every try is on record");
}

#[tokio::test(start_paused = true)]
async fn a_value_has_to_fit_and_a_secret_stays_inside() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let lamps = bench.install("lamps@1").await;
    is_on(&bench, &admin, &lamps).await;
    let mut wrong = write(&lamps, true);
    wrong.action = Action::Write {
        property: "on".to_owned(),
        value: json!("yes"),
    };
    let refused = bench.portal.hub.act(&admin.principal, wrong).await;
    assert_eq!(refused.expect_err("refused").code, FailureCode::Invalid);
    let shown = bench
        .portal
        .hub
        .look(&admin.principal.access, &lamp(&lamps));
    let values = &shown.expect("lamp").thing.values;
    assert!(values.contains_key("on") && !values.contains_key("key"));
}

#[tokio::test(start_paused = true)]
async fn plugins_use_each_others_things_and_a_loop_ends() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let lamps = bench.install("lamps@1").await;
    bench.install("echo@1").await;
    let hub = &bench.portal.hub;
    hub.act(&admin.principal, write(&lamps, true))
        .await
        .expect("act");
    sleep(Duration::from_secs(5)).await;
    let spans = bench.portal.meter.spans(Some(&lamps));
    assert_eq!(spans.len(), usize::from(Trace::HOPS) + 1);
    assert_eq!(spans[0].by, "echo");
    assert_eq!(spans[0].outcome, "refused");
    assert!(spans.iter().all(|span| span.trace == spans[0].trace));
    assert_eq!(is_on(&bench, &admin, &lamps).await, json!(true));
}

#[tokio::test(start_paused = true)]
async fn a_crashed_plugin_comes_back_by_itself() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let lamps = bench.install("lamps@1").await;
    is_on(&bench, &admin, &lamps).await;
    let crash = bench
        .tasks
        .crash
        .lock()
        .expect("crash")
        .remove(&lamps)
        .expect("running");
    crash.send("exit code 1".to_owned()).expect("crash");
    sleep(Duration::from_millis(10)).await;
    let view = bench.portal.plugin(&lamps).expect("plugin");
    assert_eq!(view.health, Health::Failing("exit code 1".to_owned()));
    let shown = bench
        .portal
        .hub
        .look(&admin.principal.access, &lamp(&lamps));
    assert!(!shown.expect("still in sight").thing.available);
    let act = bench
        .portal
        .hub
        .act(&admin.principal, write(&lamps, true))
        .await;
    assert_eq!(act.expect_err("away").code, FailureCode::Unavailable);

    sleep(Duration::from_secs(2)).await;
    let view = bench.portal.plugin(&lamps).expect("plugin");
    assert_eq!((view.health, view.numbers.starts), (Health::Running, 2));
    assert!(
        bench
            .portal
            .hub
            .act(&admin.principal, write(&lamps, true))
            .await
            .is_ok()
    );
}

#[tokio::test(start_paused = true)]
async fn a_backup_brings_the_data_back() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let lamps = bench.install("lamps@1").await;
    let portal = &bench.portal;
    let act = |on| portal.hub.act(&admin.principal, write(&lamps, on));
    is_on(&bench, &admin, &lamps).await;
    act(true).await.expect("act");
    portal.backup(&lamps).await.expect("backup");
    act(false).await.expect("act");
    let files = portal.backups(&lamps).await.expect("backups");
    portal
        .restore(&lamps, &files[0].name)
        .await
        .expect("restore");
    assert_eq!(is_on(&bench, &admin, &lamps).await, json!(true));

    for name in ["../people.openhome", "x", "a/b.openhome"] {
        assert!(portal.read_backup(&lamps, name).await.is_err(), "{name}");
    }
    let archive = Archive::read(&portal.archive(&lamps).await.expect("archive")).expect("read");
    assert_eq!(
        (archive.app.as_str(), archive.documents.len()),
        ("lamps", 1)
    );
}

#[tokio::test(start_paused = true)]
async fn backups_are_made_when_due_and_old_ones_go() {
    let bench = bench().await;
    let lamps = bench.install("lamps@1").await;
    let choices = Choices {
        backups_kept: 2,
        ..Choices::default()
    };
    bench.portal.choose(&lamps, choices).await.expect("choose");
    bench.portal.keep_safe().await;
    bench.portal.keep_safe().await;
    let count = async || bench.portal.backups(&lamps).await.expect("backups").len();
    assert_eq!(count().await, 1, "one a day");
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(2));
        bench.portal.backup(&lamps).await.expect("backup");
    }
    assert_eq!(count().await, 2);
}

#[tokio::test(start_paused = true)]
async fn the_data_moves_to_another_database() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let lamps = bench.install("lamps@1").await;
    let portal = &bench.portal;
    is_on(&bench, &admin, &lamps).await;
    portal
        .hub
        .act(&admin.principal, write(&lamps, true))
        .await
        .expect("act");
    assert!(
        portal
            .add_database("Broken", "memory", "broken")
            .await
            .is_err()
    );
    let other = portal
        .add_database("Other", "memory", "other")
        .await
        .expect("added");
    let listed = portal.databases();
    assert!(listed.iter().all(|place| place.address.is_empty()));
    let choices = Choices {
        database: other.clone(),
        backup_every: Every::Week,
        ..Choices::default()
    };
    portal.choose(&lamps, choices).await.expect("move");
    assert_eq!(is_on(&bench, &admin, &lamps).await, json!(true));
    use crate::ports::Places;
    let count = async |address: &str| {
        bench
            .engine
            .at(address)
            .of("lamps")
            .all()
            .await
            .expect("all")
            .len()
    };
    assert_eq!((count("own").await, count("other").await), (0, 2));
    assert!(
        portal.remove_database(&other).await.is_err(),
        "it is in use"
    );
}

#[tokio::test(start_paused = true)]
async fn a_version_that_does_not_start_is_undone() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let lamps = bench.install("lamps@1").await;
    is_on(&bench, &admin, &lamps).await;
    let portal = &bench.portal;
    portal
        .hub
        .act(&admin.principal, write(&lamps, true))
        .await
        .expect("act");
    let failed = portal.install("lamps@bad", Choices::default()).await;
    assert!(
        failed
            .expect_err("undone")
            .message
            .contains("version 1 is back")
    );
    portal.supervisor.ready(&lamps).await.expect("running");
    let view = portal.plugin(&lamps).expect("plugin");
    assert_eq!(
        (view.record.manifest.version.as_str(), view.health),
        ("1", Health::Running)
    );
    assert_eq!(is_on(&bench, &admin, &lamps).await, json!(true));

    portal
        .install("lamps@2", Choices::default())
        .await
        .expect("update");
    let view = portal.plugin(&lamps).expect("plugin");
    assert_eq!(view.record.manifest.version, "2");
    assert_eq!(is_on(&bench, &admin, &lamps).await, json!(true));
}

#[tokio::test(start_paused = true)]
async fn a_plugin_leaves_a_last_backup_behind() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let lamps = bench.install("lamps@1").await;
    is_on(&bench, &admin, &lamps).await;
    let portal = &bench.portal;
    bench.drawer.full.store(true, Ordering::Relaxed);
    assert!(portal.uninstall(&lamps, false).await.is_err());
    assert!(
        portal.plugin(&lamps).is_ok(),
        "nothing is lost without a backup"
    );
    portal
        .supervisor
        .ready(&lamps)
        .await
        .expect("still running");
    bench.drawer.full.store(false, Ordering::Relaxed);
    portal.uninstall(&lamps, false).await.expect("uninstall");
    assert!(portal.hub.visible(&admin.principal.access).is_empty());
    use crate::ports::BackupPlace;
    assert_eq!(
        bench.drawer.list("own", "lamps").await.expect("list").len(),
        1
    );
}

#[tokio::test]
async fn a_home_always_has_an_administrator() {
    let bench = bench().await;
    let people = &bench.portal.people;
    assert!(people.is_empty());
    let admin = bench.admin().await;
    assert!(admin.administers());
    let again = people.settle_in("Eve", "password".to_owned()).await;
    assert_eq!(again.expect_err("taken").code, FailureCode::Refused);
    assert!(people.remove(&admin.id).await.is_err());
    assert!(people.change_role(&admin.id, "family").await.is_err());
    let everything = Access::everything();
    assert!(people.save_role(None, "Boss", everything).await.is_err());
    assert!(
        people
            .save_role(Some(Role::ADMINISTRATOR), "Weak", Access::default())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_session_ends_with_the_password_the_role_follows_at_once() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let new = |name: &str| NewPerson {
        name: name.to_owned(),
        password: "password".to_owned(),
        role: "family".to_owned(),
    };
    let ola = people.add(new("Ola")).await.expect("add");
    assert!(
        people.add(new(" ola ")).await.is_err(),
        "a name is taken once"
    );
    let token = people
        .sign_in("OLA", "password".to_owned())
        .await
        .expect("sign in");
    assert!(!people.recognize(&token).expect("known").administers());
    people
        .change_role(&ola, Role::ADMINISTRATOR)
        .await
        .expect("role");
    assert!(people.recognize(&token).expect("known").administers());
    people
        .change_password(&ola, "another one".to_owned(), None)
        .await
        .expect("password");
    assert!(people.recognize(&token).is_none());
    assert!(
        people.recognize(&admin.session).is_none(),
        "a digest is no token"
    );
}

#[tokio::test]
async fn guessing_passwords_gets_slow() {
    let bench = bench().await;
    bench.admin().await;
    let people = &bench.portal.people;
    for _ in 0..5 {
        let wrong = people.sign_in("Ala", "wrong one".to_owned()).await;
        assert_eq!(wrong.expect_err("wrong").code, FailureCode::Refused);
    }
    let right = people.sign_in("ala", "password".to_owned()).await;
    assert_eq!(right.expect_err("wait").code, FailureCode::Unavailable);
}

#[tokio::test(start_paused = true)]
async fn the_home_travels_without_plugins_and_sessions() {
    let first = bench().await;
    let admin = first.admin().await;
    let lamps = first.install("lamps@1").await;
    is_on(&first, &admin, &lamps).await;
    let board: Board = serde_json::from_value(json!({
        "id": "home",
        "name": "Home",
        "widgets": [{ "id": "a", "kind": "card", "size": "small", "thing": lamp(&lamps) }]
    }))
    .expect("board");
    let put = first.portal.boards.put(&admin.id, board.clone());
    put.await.expect("put");
    let file = first.portal.export().await.expect("export");
    assert!(!String::from_utf8_lossy(&file).contains("sessions"));

    let second = bench().await;
    second.portal.import(&file).await.expect("import");
    let token = second
        .portal
        .people
        .sign_in("Ala", "password".to_owned())
        .await;
    let who = second
        .portal
        .people
        .recognize(&token.expect("token"))
        .expect("known");
    assert_eq!(second.portal.boards.of(&who.id), [board]);
    assert!(second.portal.plugins().is_empty());
    assert_eq!(second.portal.databases()[0].id, Place::OWN);
}

#[tokio::test(start_paused = true)]
async fn numbers_are_there_for_every_plugin() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let lamps = bench.install("lamps@1").await;
    is_on(&bench, &admin, &lamps).await;
    bench
        .portal
        .hub
        .act(&admin.principal, write(&lamps, true))
        .await
        .expect("act");
    sleep(Duration::from_millis(10)).await;
    let text = bench.portal.meter.prometheus();
    for line in [
        "open_home_act_seconds_count{plugin=\"lamps\"} 1",
        "open_home_events_total{plugin=\"lamps\"} 1",
        "open_home_memory_bytes{plugin=\"lamps\"} 1024",
        "open_home_plugin_metric{plugin=\"lamps\",name=\"switched\"} 1",
    ] {
        assert!(text.contains(line), "{line} is missing in\n{text}");
    }
}
