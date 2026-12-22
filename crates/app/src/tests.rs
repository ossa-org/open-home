use std::sync::atomic::Ordering;
use std::time::Duration;

use open_home_documents::Archive;
use open_home_protocol::{
    Access, Act, Action, ActionSpec, FailureCode, Grant, Kind, Level, PluginId, Property, Target,
    Thing, ThingRef, Trace,
};
use serde_json::json;
use tokio::time::sleep;

use crate::codes::code_of;
use crate::testing::{Bench, PASSWORD, bench, write};
use crate::{
    Board, Choices, Entry, Every, Health, NewPerson, Outcome, People, Person, Place, Principal,
    Role, Secrets, SignedIn, now,
};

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
async fn an_action_has_to_exist_and_to_be_possible() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let lamps = bench.install("lamps@1").await;
    is_on(&bench, &admin, &lamps).await;
    let home = bench.home_of(&lamps);
    let sensor = Thing::new("sensor", "Sensor")
        .property("warm", Property::on_off(), false)
        .action("test", ActionSpec::new("Test").ready(false));
    home.put(&sensor).await.expect("put");
    sleep(Duration::from_millis(10)).await;
    let act = async |act: Act| {
        let act = act.at(lamps.clone());
        let done = bench.portal.hub.act(&admin.principal, act).await;
        done.expect_err("refused").code
    };
    let on = json!(true);
    for (tried, code) in [
        (Act::write("sensor", "warm", true), FailureCode::Invalid),
        (Act::write("sensor", "cold", true), FailureCode::NotFound),
        (
            Act::call("sensor", "test", json!(null)),
            FailureCode::Unavailable,
        ),
        (Act::call("sensor", "fly", on), FailureCode::NotFound),
        (Act::write("nothing", "on", true), FailureCode::NotFound),
    ] {
        assert_eq!(act(tried.clone()).await, code, "{tried:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_plugin_gets_nothing_that_its_manifest_does_not_name() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let lamps = bench.install("lamps@1").await;
    let echo = bench.install("echo@1").await;
    is_on(&bench, &admin, &lamps).await;
    let home = bench.home_of(&lamps);
    let watch = home.watch(Kind::LIGHT).await;
    assert_eq!(watch.expect_err("refused").code, FailureCode::Refused);

    let theirs = bench.home_of(&echo);
    let bell = Thing::new("bell", "Bell").property("on", Property::on_off().writable(), false);
    theirs.put(&bell).await.expect("put");
    sleep(Duration::from_millis(10)).await;
    let ring = home
        .act(Act::write("bell", "on", true).at(echo), None)
        .await;
    assert_eq!(ring.expect_err("refused").code, FailureCode::NotFound);

    home.measure("secret", 1.0).await.expect("sent");
    home.set("lamp", [("made up".to_owned(), json!(1))].into())
        .await
        .expect("sent");
    home.set("nothing", [("on".to_owned(), json!(true))].into())
        .await
        .expect("sent");
    assert_eq!(is_on(&bench, &admin, &lamps).await, json!(false));
    let shown = bench
        .portal
        .hub
        .look(&admin.principal.access, &lamp(&lamps));
    assert!(!shown.expect("lamp").thing.values.contains_key("made up"));
    let view = bench.portal.plugin(&lamps).expect("plugin");
    assert!(!view.numbers.own.contains_key("secret"));
}

#[tokio::test(start_paused = true)]
async fn a_plugin_cannot_flood_the_home_and_takes_its_things_back() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let lamps = bench.install("lamps@1").await;
    is_on(&bench, &admin, &lamps).await;
    let home = bench.home_of(&lamps);
    for number in 0..2_100 {
        let thing = Thing::new(format!("thing-{number}"), "Thing");
        home.put(&thing).await.expect("sent");
    }
    sleep(Duration::from_millis(50)).await;
    let count = || bench.portal.hub.visible(&admin.principal.access).len();
    assert_eq!(count(), 2_000);
    home.remove("lamp").await.expect("sent");
    sleep(Duration::from_millis(10)).await;
    assert_eq!(count(), 1_999);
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
    let again = people.settle_in("Eve", PASSWORD.to_owned(), None).await;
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
        password: PASSWORD.to_owned(),
        role: "family".to_owned(),
    };
    let ola = people.add(new("Ola")).await.expect("add");
    assert!(
        people.add(new(" ola ")).await.is_err(),
        "a name is taken once"
    );
    let token = enter(people, "OLA").await;
    assert!(!people.recognize(&token).expect("known").administers());
    people
        .change_role(&ola, Role::ADMINISTRATOR)
        .await
        .expect("role");
    assert!(people.recognize(&token).expect("known").administers());
    people
        .change_password(&ola, "another horse staple".to_owned(), None)
        .await
        .expect("password");
    assert!(people.recognize(&token).is_none());
    assert!(
        people.recognize(&admin.session).is_none(),
        "a digest is no token"
    );
}

async fn entry(people: &People, name: &str, device: Option<&str>) -> Outcome<Entry> {
    people.sign_in(name, PASSWORD.to_owned(), device).await
}

async fn enter(people: &People, name: &str) -> String {
    match entry(people, name, None).await.expect("sign in") {
        Entry::In(key) => key.session,
        Entry::Code(_) => panic!("a code was asked for"),
    }
}

async fn asked_for_code(people: &People) -> String {
    match entry(people, "Ala", None).await.expect("sign in") {
        Entry::In(_) => panic!("no code was asked for"),
        Entry::Code(pass) => pass,
    }
}

#[tokio::test]
async fn guessing_gets_slow_but_keeps_nobody_out_of_their_home() {
    let bench = bench().await;
    let people = &bench.portal.people;
    let key = people.settle_in("Ala", PASSWORD.to_owned(), None).await;
    let key = key.expect("settle in");
    for name in ["Ala", "nobody"] {
        for _ in 0..5 {
            let wrong = people.sign_in(name, "wrong one".to_owned(), None).await;
            assert_eq!(wrong.expect_err("wrong").code, FailureCode::Refused);
        }
        let more = entry(people, &name.to_lowercase(), None).await;
        assert_eq!(more.expect_err("wait").code, FailureCode::Unavailable);
    }
    for device in ["", "a.b.c", &key.device.replace('.', "0.")] {
        let made_up = entry(people, "ala", Some(device)).await;
        assert_eq!(made_up.expect_err("wait").code, FailureCode::Unavailable);
    }
    let known = entry(people, "ala", Some(&key.device)).await;
    assert!(matches!(known.expect("known device"), Entry::In(_)));
}

#[tokio::test]
async fn a_weak_password_is_refused_and_an_old_one_is_noticed() {
    let bench = bench().await;
    let people = &bench.portal.people;
    for weak in ["short", "password123"] {
        let refused = people.settle_in("Ala", weak.to_owned(), None).await;
        assert_eq!(refused.expect_err("weak").code, FailureCode::Invalid);
    }
    let admin = bench.admin().await;
    assert!(!admin.weak);
    let person = people.all()[0].clone();
    let dated = Person {
        password: argon2_from_before("password"),
        ..Person::clone(&person)
    };
    people.replace(dated).await;
    let entry = people.sign_in("Ala", "password".to_owned(), None).await;
    let Ok(Entry::In(key)) = entry else {
        panic!("{entry:?}");
    };
    let who = people.recognize(&key.session).expect("known");
    assert!(who.weak);
    assert!(!Secrets::is_dated(&people.all()[0].password));
    let next = people.change_password(&who.id, PASSWORD.to_owned(), Some(&who.session));
    next.await.expect("change");
    assert!(!people.recognize(&key.session).expect("still in").weak);
}

fn argon2_from_before(password: &str) -> String {
    use argon2::password_hash::PasswordHasher;
    let hash = argon2::Argon2::default().hash_password(password.as_bytes());
    hash.expect("hash").to_string()
}

#[tokio::test]
async fn a_code_is_asked_for_and_recovery_codes_work_once() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let other = enter(people, "Ala").await;
    let wrong = people.begin_codes(&admin, "wrong".to_owned()).await;
    assert_eq!(wrong.expect_err("password").code, FailureCode::Invalid);
    let setup = people.begin_codes(&admin, PASSWORD.to_owned()).await;
    let setup = setup.expect("setup");
    let start = now();
    let code = |ahead: i64| code_of(&setup.secret, start + ahead);
    assert!(
        people
            .add_codes(&admin, &setup.pass, "000000")
            .await
            .is_err()
    );
    assert!(!people.protection(&admin).asks_for_code);
    let codes = people.add_codes(&admin, &setup.pass, &code(0)).await;
    let codes = codes.expect("codes");
    assert!(people.recognize(&other).is_none(), "other devices are out");
    assert!(people.recognize(&admin.session).is_none());
    assert_eq!(people.protection(&admin).codes_left, codes.len());

    let pass = asked_for_code(people).await;
    assert!(people.recognize(&pass).is_none(), "a pass is no session");
    let used = people.give_code(&pass, &code(0)).await;
    assert_eq!(used.expect_err("used").code, FailureCode::Refused);
    let key = people.give_code(&pass, &code(30)).await.expect("in");
    assert!(people.recognize(&key.session).expect("known").guarded);
    assert!(people.give_code(&pass, &codes[0]).await.is_err(), "once");

    let pass = asked_for_code(people).await;
    people.give_code(&pass, &codes[0]).await.expect("recovery");
    let pass = asked_for_code(people).await;
    assert!(people.give_code(&pass, &codes[0]).await.is_err());
    let fresh = people.renew_codes(&admin, PASSWORD.to_owned()).await;
    let fresh = fresh.expect("new codes");
    assert!(people.give_code(&pass, &codes[1]).await.is_err());
    people.give_code(&pass, &fresh[1]).await.expect("new one");

    let removed = people.remove_codes(&admin, PASSWORD.to_owned()).await;
    removed.expect("off");
    enter(people, "Ala").await;
}

#[tokio::test]
async fn guessing_codes_gets_slow_with_every_new_pass() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let setup = people.begin_codes(&admin, PASSWORD.to_owned()).await;
    let setup = setup.expect("setup");
    let code = code_of(&setup.secret, now());
    let codes = people.add_codes(&admin, &setup.pass, &code).await;
    for _ in 0..5 {
        let pass = asked_for_code(people).await;
        assert!(people.give_code(&pass, "123456").await.is_err());
    }
    let pass = asked_for_code(people).await;
    let right = people.give_code(&pass, &codes.expect("codes")[0]).await;
    assert_eq!(right.expect_err("wait").code, FailureCode::Unavailable);
}

#[tokio::test]
async fn somebody_who_lost_everything_is_let_in_again() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let setup = people.begin_codes(&admin, PASSWORD.to_owned()).await;
    let setup = setup.expect("setup");
    let code = code_of(&setup.secret, now());
    let codes = people.add_codes(&admin, &setup.pass, &code).await;
    codes.expect("codes");
    let file = bench.portal.export().await.expect("export");
    assert!(!String::from_utf8_lossy(&file).contains("guards"));
    assert!(people.recover("nobody").await.is_err());
    let password = people.recover("ala").await.expect("recover");
    assert!(entry(people, "Ala", None).await.is_err());
    let entry = people.sign_in("Ala", password, None).await;
    assert!(matches!(entry.expect("in"), Entry::In(_)));
}

#[tokio::test(start_paused = true)]
async fn a_home_nobody_settled_in_closes_after_an_hour() {
    let bench = bench().await;
    tokio::time::advance(Duration::from_secs(3601)).await;
    let people = &bench.portal.people;
    let late = people.settle_in("Eve", PASSWORD.to_owned(), None).await;
    assert_eq!(late.expect_err("late").code, FailureCode::Refused);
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
    let token = enter(&second.portal.people, "Ala").await;
    let who = second.portal.people.recognize(&token).expect("known");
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
