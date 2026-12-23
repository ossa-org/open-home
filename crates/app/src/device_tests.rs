//! Devices, played from the side of a device with a key of its own.

use std::sync::Arc;
use std::time::Duration;

use open_home_documents::{Archive, Document, Documents, MemoryDocuments};
use open_home_protocol::{Access, FailureCode, Grant, Level, Target};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use tokio::time::timeout;

use crate::devices::{Devices, Joining};
use crate::pairing::{self, key_of};
use crate::people::Endings;
use crate::secrets::hex;
use crate::testing::{Bench, PASSWORD, bench};
use crate::{Admitted, Begun, DeviceView, NewPerson, Outcome, Role, Secrets, SignedIn, now};

/// What a device does: it keeps its key, and signs what the protocol says.
struct Pocket {
    key: SigningKey,
    nonce: String,
    name: String,
}

impl Pocket {
    fn new(seed: u8, name: &str) -> Self {
        Self {
            key: SigningKey::from_slice(&[seed; 32]).expect("key"),
            nonce: hex(&[seed.wrapping_add(100); 32]),
            name: name.to_owned(),
        }
    }

    fn public(&self) -> String {
        hex(self.key.verifying_key().to_sec1_point(true).as_bytes())
    }

    fn sign(&self, message: &str) -> String {
        let signature: Signature = self.key.sign(message.as_bytes());
        hex(&signature.to_bytes())
    }

    fn begin(&self, bench: &Bench) -> Outcome<Begun> {
        let commitment = pairing::commitment(&self.public(), &self.nonce);
        let certificates = bench.portal.certificates.leaves();
        bench
            .portal
            .people
            .begin_pairing(&commitment, &certificates)
    }

    fn join_as(&self, bench: &Bench, begun: &Begun, name: &str) -> Outcome<()> {
        let message = pairing::text(&[
            pairing::JOIN,
            &begun.home,
            &pairing::digest(&begun.ticket),
            &pairing::digest(name),
        ]);
        bench.portal.people.join_pairing(&Joining {
            ticket: &begun.ticket,
            key: &self.public(),
            nonce: &self.nonce,
            name,
            signature: &self.sign(&message),
        })
    }

    fn join(&self, bench: &Bench, begun: &Begun) -> Outcome<()> {
        self.join_as(bench, begun, &self.name)
    }

    fn code(&self, begun: &Begun) -> String {
        pairing::code(&self.public(), &begun.home, &self.nonce, &begun.nonce)
    }

    async fn pair(&self, bench: &Bench, who: &SignedIn, level: Level) -> Outcome<DeviceView> {
        bench.portal.people.open_window(who);
        let begun = self.begin(bench)?;
        self.join(bench, &begun)?;
        let people = &bench.portal.people;
        people
            .add_device(who, &self.code(&begun), level, PASSWORD.to_owned())
            .await
    }

    fn greet(&self, bench: &Bench) -> (String, String, String) {
        let certificates = bench.portal.certificates.leaves();
        let greeting = bench.portal.people.greet(&hex(&[7; 32]), &certificates);
        let greeting = greeting.expect("greeting");
        let message = pairing::text(&[
            pairing::SESSION,
            &greeting.home,
            &pairing::digest(&greeting.pass),
        ]);
        (self.public(), greeting.pass, self.sign(&message))
    }

    async fn session(&self, bench: &Bench) -> Outcome<Admitted> {
        let (key, pass, signature) = self.greet(bench);
        bench.portal.people.admit(&key, &pass, &signature).await
    }
}

fn refused(outcome: Outcome<impl std::fmt::Debug>) -> String {
    let failure = outcome.expect_err("refused");
    assert_ne!(failure.code, FailureCode::Failed, "{failure}");
    failure.message
}

async fn another(bench: &Bench, name: &str) -> SignedIn {
    let new = NewPerson {
        name: name.to_owned(),
        password: PASSWORD.to_owned(),
        role: "family".to_owned(),
    };
    let people = &bench.portal.people;
    people.add(new).await.expect("add");
    let key = match people.sign_in(name, PASSWORD.to_owned(), None).await {
        Ok(crate::Entry::In(key)) => key,
        other => panic!("{other:?}"),
    };
    people.recognize(&key.session).expect("session")
}

#[tokio::test]
async fn a_device_pairs_by_a_code_and_gets_in_with_its_key() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    assert_eq!(
        refused(pocket.begin(&bench)),
        "nobody is adding a device",
        "no window"
    );
    people.open_window(&admin);
    let begun = pocket.begin(&bench).expect("begun");
    let certificates = bench.portal.certificates.leaves();
    assert_eq!(begun.certificates, certificates);
    let home = key_of(&begun.home).expect("home key");
    let message = pairing::text(&[
        pairing::PAIR,
        &pairing::commitment(&pocket.public(), &pocket.nonce),
        &begun.nonce,
        &certificates,
        &pairing::digest(&begun.ticket),
    ]);
    assert!(pairing::is_signed(&home, &message, &begun.signature));
    pocket.join(&bench, &begun).expect("join");
    assert!(people.devices_of(&admin.id).is_empty(), "waits for a code");
    let code = pocket.code(&begun);
    assert_eq!(code.len(), 6);
    let typed = format!("{} {}", &code[..3], code[3..].to_lowercase());
    let added = people
        .add_device(&admin, &typed, Level::Control, PASSWORD.to_owned())
        .await
        .expect("added");
    assert_eq!(
        (added.name.as_str(), added.level),
        ("Pocket", Level::Control)
    );
    assert_eq!(people.devices_of(&admin.id).len(), 1);
    assert_eq!(
        refused(pocket.begin(&bench)),
        "nobody is adding a device",
        "the window closes after a device was added"
    );
    let admitted = pocket.session(&bench).await.expect("session");
    assert_eq!(admitted.seconds, 3600);
    assert_eq!(
        (admitted.name.as_str(), admitted.person.as_str()),
        ("Pocket", "Ala")
    );
    let owned = people.recognize_device(&admitted.token).expect("device");
    assert_eq!(owned.principal.name, "Ala \u{b7} Pocket");
    assert_eq!(
        owned.principal.access,
        Access(vec![Grant {
            target: Target::Everything,
            level: Level::Control
        }])
    );
    assert!(people.recognize_device("00").is_none());
    assert!(people.recognize(&admitted.token).is_none(), "no browser");
    let again = pocket.session(&bench).await.expect("again");
    assert!(
        people.recognize_device(&admitted.token).is_none(),
        "replaced"
    );
    assert!(people.recognize_device(&again.token).is_some());
}

#[tokio::test]
async fn adding_is_refused_without_a_window_and_the_seventeenth_ticket() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    let stranger = Pocket::new(2, "Stranger");
    let begun = {
        people.open_window(&admin);
        pocket.begin(&bench).expect("begun")
    };
    people.close_window(&admin);
    for failure in [
        refused(pocket.begin(&bench)),
        refused(pocket.join(&bench, &begun)),
        refused(
            people
                .add_device(&admin, "ABCDEF", Level::View, PASSWORD.to_owned())
                .await,
        ),
    ] {
        assert_eq!(failure, "nobody is adding a device");
    }
    people.open_window(&admin);
    for _ in 0..15 {
        stranger.begin(&bench).expect("ticket");
    }
    let later = "too many devices ask, try again later";
    assert_eq!(refused(stranger.begin(&bench)), later);
    people.open_window(&admin);
    assert_eq!(
        refused(stranger.begin(&bench)),
        later,
        "an open window is no new start"
    );
    people.close_window(&admin);
    people.open_window(&admin);
    assert_eq!(
        refused(stranger.begin(&bench)),
        later,
        "nor is a close and an open"
    );
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(299)).await;
    assert_eq!(refused(stranger.begin(&bench)), later, "not yet");
    tokio::time::advance(Duration::from_secs(2)).await;
    assert!(
        pocket
            .begin(&bench)
            .is_ok_and(|begun| !begun.ticket.is_empty())
    );
}

#[tokio::test]
async fn a_guest_who_opens_and_closes_cannot_get_more_than_sixteen_tickets() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let guest = another(&bench, "Guest").await;
    let people = &bench.portal.people;
    let stranger = Pocket::new(2, "Stranger");
    let mut given = 0;
    for round in 0..3 {
        people.open_window(&guest);
        while stranger.begin(&bench).is_ok() {
            given += 1;
        }
        people.close_window(&guest);
        people.open_window(&admin);
        assert!(stranger.begin(&bench).is_err(), "round {round}");
        people.close_window(&admin);
    }
    assert_eq!(given, 16);
}

#[tokio::test]
async fn a_window_ends_by_itself_and_takes_the_waiting_devices_along() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    people.open_window(&admin);
    let begun = pocket.begin(&bench).expect("begun");
    pocket.join(&bench, &begun).expect("join");
    people.devices.expire_windows();
    assert_eq!(refused(pocket.begin(&bench)), "nobody is adding a device");
    people.open_window(&admin);
    let code = pocket.code(&begun);
    let failure = people
        .add_device(&admin, &code, Level::View, PASSWORD.to_owned())
        .await;
    assert_eq!(refused(failure), "this code is not right");
}

#[tokio::test]
async fn a_ticket_is_good_once_and_for_the_device_that_committed() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let (pocket, other) = (Pocket::new(1, "Pocket"), Pocket::new(2, "Other"));
    people.open_window(&admin);
    let begun = pocket.begin(&bench).expect("begun");
    pocket.join(&bench, &begun).expect("join");
    assert_eq!(
        refused(pocket.join(&bench, &begun)),
        "this took too long, start again",
        "a ticket is used twice"
    );

    let old = people
        .passes
        .give(
            "device ticket",
            serde_json::json!({ "commitment": "00", "nonce": "00" }),
            -1,
        )
        .expect("old");
    let late = Begun {
        ticket: old,
        ..pocket.begin(&bench).expect("begun")
    };
    assert_eq!(
        refused(pocket.join(&bench, &late)),
        "this took too long, start again"
    );

    let begun = pocket.begin(&bench).expect("begun");
    let mut changed = Pocket::new(1, "Pocket");
    changed.nonce = hex(&[9; 32]);
    assert_eq!(
        refused(changed.join(&bench, &begun)),
        "this device cannot be added",
        "a nonce that does not fit the commitment"
    );
    let begun = pocket.begin(&bench).expect("begun");
    assert_eq!(
        refused(other.join(&bench, &begun)),
        "this device cannot be added",
        "a key that did not commit"
    );
    let begun = pocket.begin(&bench).expect("begun");
    let failure = people.join_pairing(&Joining {
        ticket: &begun.ticket,
        key: &pocket.public(),
        nonce: &pocket.nonce,
        name: "Pocket",
        signature: &other.sign("anything"),
    });
    assert_eq!(refused(failure), "this device cannot be added");
    let begun = pocket.begin(&bench).expect("begun");
    let renamed = people.join_pairing(&Joining {
        ticket: &begun.ticket,
        key: &pocket.public(),
        nonce: &pocket.nonce,
        name: "Another name",
        signature: &pocket.sign(&pairing::text(&[
            pairing::JOIN,
            &begun.home,
            &pairing::digest(&begun.ticket),
            &pairing::digest("Pocket"),
        ])),
    });
    assert_eq!(refused(renamed), "this device cannot be added");
    for key in ["02", ""] {
        let begun = pocket.begin(&bench).expect("begun");
        let bad = Joining {
            ticket: &begun.ticket,
            key,
            nonce: &pocket.nonce,
            name: "Pocket",
            signature: "00",
        };
        assert_eq!(refused(people.join_pairing(&bad)), "this is not a key");
    }
    let begun = pocket.begin(&bench).expect("begun");
    let short = Joining {
        ticket: &begun.ticket,
        key: &pocket.public(),
        nonce: "00",
        name: "Pocket",
        signature: "00",
    };
    assert_eq!(refused(people.join_pairing(&short)), "this is not a nonce");
    let short = Joining {
        nonce: &pocket.nonce,
        ..short
    };
    assert_eq!(
        refused(people.join_pairing(&short)),
        "this is not a signature"
    );
    assert_eq!(
        refused(people.begin_pairing("00", "")),
        "this is not a commitment"
    );
}

#[tokio::test]
async fn a_key_is_paired_once_and_a_name_has_no_steering_characters() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    pocket
        .pair(&bench, &admin, Level::View)
        .await
        .expect("paired");
    people.open_window(&admin);
    let begun = pocket.begin(&bench).expect("begun");
    assert_eq!(
        refused(pocket.join(&bench, &begun)),
        "this device cannot be added",
        "a key that is known"
    );
    let waiting = Pocket::new(2, "Waiting");
    let first = waiting.begin(&bench).expect("begun");
    waiting.join(&bench, &first).expect("join");
    let second = waiting.begin(&bench).expect("begun");
    assert_eq!(
        refused(waiting.join(&bench, &second)),
        "this device cannot be added",
        "a key that waits already"
    );
    for name in [
        "Pocket\u{202e}",
        "\u{200b}",
        "Po\u{2028}cket",
        "Po\u{2029}cket",
        "\u{115f}",
        "\u{1160}",
        "\u{3164}",
        "\u{ffa0}",
        "",
        "  ",
        &"a".repeat(41),
        "a\nb",
    ] {
        let begun = waiting.begin(&bench).expect("begun");
        let failure = refused(waiting.join_as(&bench, &begun, name));
        assert_eq!(failure, "a name can have 1 to 40 characters", "{name:?}");
    }
}

#[tokio::test]
async fn a_person_types_the_right_code_with_the_right_password() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    people.open_window(&admin);
    let begun = pocket.begin(&bench).expect("begun");
    pocket.join(&bench, &begun).expect("join");
    let code = pocket.code(&begun);
    let wrong = if code.starts_with('0') { "1" } else { "0" };
    let wrong = format!("{wrong}{}", &code[1..]);
    let add = async |code: &str, level: Level, password: &str| {
        people
            .add_device(&admin, code, level, password.to_owned())
            .await
    };
    assert_eq!(
        refused(add(&code, Level::Manage, PASSWORD).await),
        "a device can only view or control"
    );
    assert_eq!(
        refused(add(&wrong, Level::View, PASSWORD).await),
        "this code is not right"
    );
    assert_eq!(
        refused(add(&code, Level::View, "wrong").await),
        "wrong current password"
    );
    assert!(people.devices_of(&admin.id).is_empty());
    for _ in 0..8 {
        let _ = add(&wrong, Level::View, PASSWORD).await;
    }
    let held = add(&code, Level::View, PASSWORD).await;
    assert_eq!(
        held.expect_err("slowed").code,
        FailureCode::Unavailable,
        "wrong codes are counted"
    );
}

#[tokio::test]
async fn two_devices_with_one_code_are_neither_added() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    people.open_window(&admin);
    let begun = pocket.begin(&bench).expect("begun");
    pocket.join(&bench, &begun).expect("join");
    let code = pocket.code(&begun);
    people
        .devices
        .wait_with_code(&"02".repeat(33), &code)
        .expect("twin");
    let failure = people
        .add_device(&admin, &code, Level::View, PASSWORD.to_owned())
        .await;
    assert_eq!(refused(failure), "this code is not right");
}

#[tokio::test]
async fn a_person_has_twenty_devices_at_most() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    for number in 0..20 {
        let record = format!("{number:02}");
        people
            .devices
            .put_for_test(&admin.id, &record, &format!("02{record:0>64}"))
            .await;
    }
    assert_eq!(people.devices_of(&admin.id).len(), 20);
    let pocket = Pocket::new(1, "Pocket");
    let failure = pocket.pair(&bench, &admin, Level::View).await;
    assert_eq!(refused(failure), "a person can have 20 devices");
    people.close_window(&admin);
    let ola = another(&bench, "Ola").await;
    pocket.pair(&bench, &ola, Level::View).await.expect("Ola");
}

#[tokio::test]
async fn a_device_is_known_by_its_key_and_a_pass_works_once() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    let stranger = Pocket::new(2, "Stranger");
    pocket
        .pair(&bench, &admin, Level::View)
        .await
        .expect("paired");
    assert_eq!(refused(stranger.session(&bench).await), "not paired");
    let (key, pass, signature) = pocket.greet(&bench);
    let (_, _, forged) = stranger.greet(&bench);
    assert_eq!(
        refused(people.admit(&key, &pass, &forged).await),
        "not paired"
    );
    people
        .admit(&key, &pass, &signature)
        .await
        .expect("session");
    assert_eq!(
        refused(people.admit(&key, &pass, &signature).await),
        "this took too long, start again"
    );
    assert_eq!(
        refused(people.admit(&key, "00", &signature).await),
        "this took too long, start again"
    );
    assert_eq!(
        refused(people.admit("02", &pass, &signature).await),
        "this is not a key"
    );
    assert_eq!(
        refused(people.admit(&key, &pass, "00").await),
        "this is not a signature"
    );
    assert_eq!(refused(people.greet("00", "")), "this is not a nonce");
}

#[tokio::test]
async fn a_token_lasts_an_hour_and_a_removed_device_is_gone_at_once() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    let added = pocket
        .pair(&bench, &admin, Level::View)
        .await
        .expect("paired");
    let admitted = pocket.session(&bench).await.expect("session");
    let owned = people.recognize_device(&admitted.token).expect("owned");
    assert!(people.look_again(&owned.seat).is_some());
    people.devices.expire_tokens();
    assert!(
        people.recognize_device(&admitted.token).is_none(),
        "after its hour"
    );
    assert!(people.look_again(&owned.seat).is_none());
    let admitted = pocket.session(&bench).await.expect("again");
    assert!(people.recognize_device(&admitted.token).is_some());
    let ola = another(&bench, "Ola").await;
    assert_eq!(
        refused(people.remove_device(&ola, &added.id).await),
        "there is no such device",
        "only the owner removes it"
    );
    people
        .remove_device(&admin, &added.id)
        .await
        .expect("remove");
    assert!(people.recognize_device(&admitted.token).is_none());
    assert_eq!(refused(pocket.session(&bench).await), "not paired");
    assert!(people.devices_of(&admin.id).is_empty());
}

#[tokio::test]
async fn an_end_before_the_first_look_is_news_and_each_end_after_it_too() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let added = Pocket::new(1, "Pocket")
        .pair(&bench, &admin, Level::View)
        .await
        .expect("paired");
    let mut endings = people.follow_endings();
    assert!(endings.has_changed().expect("open"), "look at once");
    endings.mark_unchanged();
    people
        .remove_device(&admin, &added.id)
        .await
        .expect("remove");
    assert!(endings.has_changed().expect("open"), "a removed device");
    endings.mark_unchanged();
    people.sign_out(&admin).await.expect("sign out");
    assert!(endings.has_changed().expect("open"), "a session that ended");
}

#[tokio::test]
async fn a_device_leaves_by_itself() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    pocket
        .pair(&bench, &admin, Level::View)
        .await
        .expect("paired");
    let admitted = pocket.session(&bench).await.expect("session");
    let owned = people.recognize_device(&admitted.token).expect("owned");
    people.leave(&owned).await.expect("leave");
    assert!(people.recognize_device(&admitted.token).is_none());
    assert!(people.devices_of(&admin.id).is_empty());
}

#[tokio::test]
async fn the_role_of_the_person_caps_the_device_at_once() {
    let bench = bench().await;
    bench.admin().await;
    let people = &bench.portal.people;
    let ola = another(&bench, "Ola").await;
    let pocket = Pocket::new(1, "Pocket");
    pocket
        .pair(&bench, &ola, Level::Control)
        .await
        .expect("paired");
    let admitted = pocket.session(&bench).await.expect("session");
    let granted = |level| {
        Access(vec![Grant {
            target: Target::Everything,
            level,
        }])
    };
    let reach = || {
        people
            .recognize_device(&admitted.token)
            .expect("owned")
            .principal
            .access
    };
    let all = people
        .save_role(None, "Looker", granted(Level::View))
        .await
        .expect("role");
    people.change_role(&ola.id, &all).await.expect("change");
    assert_eq!(reach(), granted(Level::View));
    let wide = people
        .save_role(None, "Wide", granted(Level::Control))
        .await
        .expect("role");
    people.change_role(&ola.id, &wide).await.expect("change");
    assert_eq!(reach(), granted(Level::Control));
    people
        .change_role(&ola.id, Role::ADMINISTRATOR)
        .await
        .expect("change");
    assert_eq!(reach(), granted(Level::Control), "never manage");
    let view = Pocket::new(2, "Viewer");
    let viewer = view.pair(&bench, &ola, Level::View).await.expect("paired");
    let admitted = view.session(&bench).await.expect("session");
    let seen = people.recognize_device(&admitted.token).expect("owned");
    assert_eq!(seen.level, Level::View);
    assert_eq!(seen.principal.access, granted(Level::View));
    assert_eq!(viewer.level, Level::View);
}

#[derive(Debug, Clone, Copy)]
enum Way {
    Password,
    Others,
    Recover,
    Remove,
    Unguard,
    SecondStep,
}

async fn sign_out_everywhere(way: Way, bench: &Bench, who: &SignedIn) -> Outcome<()> {
    let people = &bench.portal.people;
    match way {
        Way::Password => {
            let password = "another horse staple".to_owned();
            people
                .change_password(&who.id, password, Some(&who.session))
                .await
        }
        Way::Others => people.sign_out_others(who).await,
        Way::Recover => people.recover(&who.principal.name).await.map(drop),
        Way::Remove => people.remove(&who.id).await,
        Way::Unguard => people.unguard(&who.id).await,
        Way::SecondStep => {
            let setup = people.begin_codes(who, PASSWORD.to_owned()).await?;
            let code = crate::codes::code_of(&setup.secret, now());
            people.add_codes(who, &setup.pass, &code).await.map(drop)
        }
    }
}

/// Every way to sign a person out everywhere also removes their devices, and none of them hangs.
#[tokio::test]
async fn whatever_signs_a_person_out_everywhere_removes_their_devices() {
    let ways = [
        Way::Password,
        Way::Others,
        Way::Recover,
        Way::Remove,
        Way::Unguard,
        Way::SecondStep,
    ];
    for way in ways {
        let bench = bench().await;
        bench.admin().await;
        let ola = another(&bench, "Ola").await;
        let people = &bench.portal.people;
        let pocket = Pocket::new(1, "Pocket");
        let level = Level::Control;
        pocket.pair(&bench, &ola, level).await.expect("paired");
        let admitted = pocket.session(&bench).await.expect("session");
        assert!(people.recognize_device(&admitted.token).is_some());
        let done = timeout(
            Duration::from_secs(30),
            sign_out_everywhere(way, &bench, &ola),
        )
        .await;
        done.unwrap_or_else(|_| panic!("{way:?} hangs"))
            .expect("done");
        assert!(
            people.recognize_device(&admitted.token).is_none(),
            "{way:?}"
        );
        assert_eq!(
            refused(pocket.session(&bench).await),
            "not paired",
            "{way:?}"
        );
    }
}

#[tokio::test]
async fn a_removal_between_a_known_key_and_a_stored_token_wins() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    pocket
        .pair(&bench, &admin, Level::View)
        .await
        .expect("paired");
    let (key, pass, signature) = pocket.greet(&bench);
    let turn = people.changing.lock().await;
    let admit = people.admit(&key, &pass, &signature);
    let mut admit = Box::pin(admit);
    let waiting = timeout(Duration::from_millis(300), &mut admit).await;
    assert!(waiting.is_err(), "the session waits for the lock");
    people
        .end_sessions(&admin.id, None, &turn)
        .await
        .expect("end");
    drop(turn);
    assert_eq!(refused(admit.await), "not paired");
    let (key, pass, signature) = pocket.greet(&bench);
    assert_eq!(
        refused(people.admit(&key, &pass, &signature).await),
        "not paired"
    );
}

#[tokio::test]
async fn a_device_unused_for_ninety_days_is_over() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    pocket
        .pair(&bench, &admin, Level::View)
        .await
        .expect("paired");
    people.devices.use_at(now() - 91 * 24 * 60 * 60).await;
    assert_eq!(refused(pocket.session(&bench).await), "not paired");
    assert!(people.devices_of(&admin.id).is_empty());
    let documents: Arc<dyn Documents> = Arc::new(MemoryDocuments::default());
    let secrets = Secrets::new(&[1; 32]);
    let devices = Devices::open(documents.clone(), &secrets, Endings::default())
        .await
        .expect("open");
    devices.put_for_test("ala", "old", &"02".repeat(33)).await;
    devices.use_at(now() - 91 * 24 * 60 * 60).await;
    drop(devices);
    let again = Devices::open(documents, &secrets, Endings::default())
        .await
        .expect("open");
    assert!(again.is_empty(), "swept at the start");
}

#[tokio::test]
async fn devices_are_in_no_archive_and_an_import_removes_them() {
    let first = bench().await;
    let admin = first.admin().await;
    let pocket = Pocket::new(1, "Pocket");
    pocket
        .pair(&first, &admin, Level::View)
        .await
        .expect("paired");
    let admitted = pocket.session(&first).await.expect("session");
    let file = first.portal.export().await.expect("export");
    let archive = Archive::read(&file).expect("archive");
    let collections: Vec<_> = archive
        .documents
        .iter()
        .map(|one| one.collection.as_str())
        .collect();
    assert!(!collections.contains(&"devices"), "{collections:?}");
    assert!(!collections.contains(&"identity"), "{collections:?}");
    let text = String::from_utf8_lossy(&file);
    assert!(!text.contains(&pocket.public()));
    assert!(!text.contains("identity"));
    first.portal.import(&file).await.expect("import");
    assert!(
        first
            .portal
            .people
            .recognize_device(&admitted.token)
            .is_none()
    );
    assert_eq!(refused(pocket.session(&first).await), "not paired");
    let second = bench().await;
    second.portal.import(&file).await.expect("import");
    assert_ne!(
        first.portal.people.devices.home(),
        second.portal.people.devices.home(),
        "each home has its own identity"
    );
}

#[tokio::test]
async fn a_home_that_lost_its_identity_removes_its_devices() {
    let documents: Arc<dyn Documents> = Arc::new(MemoryDocuments::default());
    let one = Devices::open(
        documents.clone(),
        &Secrets::new(&[1; 32]),
        Endings::default(),
    )
    .await
    .expect("open");
    one.put_for_test("ala", "a", &"02".repeat(33)).await;
    drop(one);
    let same = Devices::open(
        documents.clone(),
        &Secrets::new(&[1; 32]),
        Endings::default(),
    )
    .await
    .expect("open");
    assert!(!same.is_empty());
    drop(same);
    let other = Devices::open(documents, &Secrets::new(&[2; 32]), Endings::default())
        .await
        .expect("open");
    assert!(other.is_empty());
}

#[tokio::test]
async fn the_time_of_use_never_goes_back() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    pocket
        .pair(&bench, &admin, Level::View)
        .await
        .expect("paired");
    let later = now() + 1000;
    people.devices.use_at(later).await;
    pocket.session(&bench).await.expect("session");
    assert_eq!(people.devices_of(&admin.id)[0].used, later);
}

#[tokio::test]
async fn two_approvals_of_one_waiting_key_at_once_give_one_device() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let guest = another(&bench, "Guest").await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    people.open_window(&admin);
    people.open_window(&guest);
    let begun = pocket.begin(&bench).expect("begun");
    pocket.join(&bench, &begun).expect("join");
    let code = pocket.code(&begun);
    let turn = people.changing.lock().await;
    let (one, two, ()) = tokio::join!(
        people.add_device(&admin, &code, Level::View, PASSWORD.to_owned()),
        people.add_device(&guest, &code, Level::View, PASSWORD.to_owned()),
        async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            drop(turn);
        },
    );
    let (done, failed): (Vec<_>, Vec<_>) = [one, two].into_iter().partition(Result::is_ok);
    assert_eq!((done.len(), failed.len()), (1, 1));
    let failure = failed.into_iter().next().expect("one failed");
    assert_eq!(refused(failure), "this device cannot be added");
    let devices = people.devices_of(&admin.id).len() + people.devices_of(&guest.id).len();
    assert_eq!(devices, 1);
}

#[tokio::test]
async fn an_import_that_stops_after_writing_leaves_no_device() {
    let bench = bench().await;
    let admin = bench.admin().await;
    let people = &bench.portal.people;
    let pocket = Pocket::new(1, "Pocket");
    pocket
        .pair(&bench, &admin, Level::View)
        .await
        .expect("paired");
    let admitted = pocket.session(&bench).await.expect("session");
    let file = bench.portal.export().await.expect("export");
    let mut archive = Archive::read(&file).expect("archive");
    archive.documents.push(Document {
        collection: "people".to_owned(),
        key: "broken".to_owned(),
        value: serde_json::json!("not a person"),
    });
    let broken = archive.write().expect("write");
    assert!(bench.portal.import(&broken).await.is_err());
    assert!(people.recognize_device(&admitted.token).is_none());
    assert!(people.devices.is_empty());
}
