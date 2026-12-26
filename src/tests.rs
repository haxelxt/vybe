//! Everything that needs a database. Each test gets an empty one from #[sqlx::test],
//! on the server indicated in DATABASE_URL.
use crate::{
    app::App,
    blocks::{self, Block},
    chats::{Chat, MESSAGES},
    closed::MOST,
    contacts::{self, Appearance, random},
    database::{self, Result, sweep},
    grid::Cell,
    nearby::{
        Around, Since,
        tests::{LAT, LON, SETTLED, at, here, north, paused, spot, update},
    },
    now::Now,
    playback::Update,
    profile::{self, Hash, Profile},
    reports::{self, Reason},
    rotate::rotate,
    seal::{Keys, Place, hex},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use sqlx::{PgPool, Row, postgres::PgPoolOptions};
use std::{collections::HashMap, time::Duration};
use tokio::{net::TcpListener, net::TcpStream, sync::watch, time::Instant};
use tower::ServiceExt;

const A: Hash = [1; 32];
const B: Hash = [2; 32];
const C: Hash = [3; 32];

fn minutes(m: u64) -> Duration {
    Duration::from_secs(m * 60)
}

fn days(d: u64) -> Duration {
    minutes(d * 24 * 60)
}

// What the phone would be told.
fn code<T>(result: Result<T>) -> u16 {
    match result {
        Ok(_) => 204,
        Err(e) => {
            if e.status().is_server_error() {
                println!("{e}");
            }
            e.status().as_u16()
        }
    }
}

fn ok<T>(result: Result<T>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

async fn join(app: &App, key: Hash, update: &Update, now: Now) {
    let profile = Profile {
        name: update.name.clone(),
        avatar: update.avatar,
        adult: true,
    };
    ok(app.register(&key, &profile, now).await);
    ok(app.store(&key, update, now).await);
}

// Phones 1, 2, 3… in the same place, each with its own song. All have looked around.
async fn crowd(db: &PgPool, songs: &[(&str, &str)], now: Now) -> App {
    let app = App::test(db.clone()).await;
    for (id, (title, artist)) in (1..).zip(songs) {
        join(&app, [id; 32], &update(title, artist), now).await;
        look(&app, [id; 32], here(), now).await;
    }
    for id in (1..).take(songs.len()) {
        look(&app, [id; 32], None, now).await;
    }
    app
}

async fn look(app: &App, key: Hash, place: Option<Cell>, now: Now) -> Around {
    ok(app.around(&key, place, None, now).await)
}

async fn chats(app: &App, key: Hash, now: Now) -> Vec<Chat> {
    look(app, key, None, now).await.chats
}

async fn blocked(app: &App, key: Hash, now: Now) -> Value {
    json!(look(app, key, None, now).await.blocked)
}

async fn id(app: &App, key: Hash) -> i64 {
    sqlx::query_scalar("SELECT account FROM credentials WHERE hash = $1")
        .bind(&key[..])
        .fetch_optional(&app.db)
        .await
        .unwrap()
        .unwrap_or(-1)
}

// The handle one phone has for another, or one that means nothing.
async fn who(app: &App, viewer: Hash, other: Hash) -> String {
    let handle: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT handle FROM contacts WHERE viewer = $1 AND person = $2 ORDER BY met DESC LIMIT 1",
    )
    .bind(id(app, viewer).await)
    .bind(id(app, other).await)
    .fetch_optional(&app.db)
    .await
    .unwrap();
    hex(&handle.unwrap_or(vec![0; 16]))
}

async fn write(app: &App, from: Hash, to: Hash, text: &str, now: Now) -> u16 {
    code(
        app.write(&from, &who(app, from, to).await, text, &random(), now)
            .await,
    )
}

async fn count(db: &PgPool, table: &'static str) -> i64 {
    let query = format!("SELECT count(*) FROM {table}");
    sqlx::query_scalar(sqlx::AssertSqlSafe(query))
        .fetch_one(db)
        .await
        .unwrap()
}

const TABLES: [&str; 10] = [
    "keys",
    "accounts",
    "credentials",
    "profiles",
    "contacts",
    "chats",
    "messages",
    "blocks",
    "reports",
    "closed",
];

// Every row of every table, binary values in hexadecimal.
async fn dump(db: &PgPool) -> String {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables
         WHERE table_schema = 'public' AND table_name <> '_sqlx_migrations'",
    )
    .fetch_all(db)
    .await
    .unwrap();
    assert_eq!(tables.len(), TABLES.len());
    let mut text = String::new();
    for table in TABLES {
        let query = format!("SELECT '{table} ' || t::text FROM {table} t ORDER BY 1");
        let rows: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(query))
            .fetch_all(db)
            .await
            .unwrap();
        text += &rows.join("\n");
        text += "\n";
    }
    text
}

async fn wipe(db: &PgPool) {
    sqlx::query("TRUNCATE keys, accounts, reports CASCADE")
        .execute(db)
        .await
        .unwrap();
}

#[sqlx::test]
async fn note_then_reply_opens_the_chat(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    assert_eq!(write(&app, A, B, "Ciao", now).await, 204);
    assert_eq!(write(&app, A, B, "Ehi", now).await, 409);
    let chat = &chats(&app, B, now).await[0];
    assert!(chat.name.is_none() && !chat.messages[0].mine);
    // Ignoring is silent for the sender, and can still turn into a reply.
    ok(app.ignore(&B, &who(&app, B, A).await, now).await);
    assert!(chats(&app, B, now).await.is_empty());
    assert_eq!(chats(&app, A, now).await.len(), 1);
    let now = now + Duration::from_secs(10);
    look(&app, B, north(500.0), now).await;
    let now = now + SETTLED;
    assert!(look(&app, B, None, now).await.people.is_empty());
    assert_eq!(write(&app, B, A, "Eccomi", now).await, 204);
    assert_eq!(write(&app, A, B, "Bello", now).await, 204);
    for person in [A, B] {
        let chat = &chats(&app, person, now).await[0];
        assert_eq!(chat.name.as_deref(), Some("Echo"));
        assert_eq!(chat.messages.len(), 3);
    }
    assert_eq!(code(app.ignore(&B, &who(&app, B, A).await, now).await), 404);
    for n in 0..MESSAGES {
        assert_eq!(write(&app, A, B, &n.to_string(), now).await, 204);
    }
    let chat = &chats(&app, A, now).await[0];
    assert_eq!(chat.total, MESSAGES + 3);
    let texts: Vec<_> = chat.messages.iter().map(|m| m.text.clone()).collect();
    assert_eq!(
        texts,
        (0..MESSAGES).map(|n| n.to_string()).collect::<Vec<_>>()
    );
    assert_eq!(count(&db, "messages").await, MESSAGES);
}

#[sqlx::test]
async fn first_note_needs_range_and_block_hides_both(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    let now = now + Duration::from_secs(10);
    look(&app, B, north(500.0), now).await;
    let now = now + SETTLED;
    assert_eq!(write(&app, A, B, "Ciao", now).await, 404);
    assert_eq!(write(&app, A, A, "Io", now).await, 404);
    look(&app, B, here(), now).await;
    let now = now + SETTLED;
    for (key, title) in [(A, "One"), (B, "Two")] {
        ok(app.store(&key, &update(title, "A"), now).await);
    }
    assert_eq!(write(&app, A, B, "Ciao", now).await, 204);
    ok(app.block(&B, &who(&app, B, A).await, now).await);
    for person in [A, B] {
        let around = look(&app, person, None, now).await;
        assert!(around.people.is_empty() && around.chats.is_empty());
    }
    assert_eq!(write(&app, A, B, "Ehi", now).await, 404);
    for other in [A, [99; 32]] {
        assert_eq!(
            code(app.block(&A, &who(&app, A, other).await, now).await),
            404
        );
    }
}

#[sqlx::test]
async fn only_the_blocker_unblocks(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    let (b, a) = (who(&app, A, B).await, who(&app, B, A).await);
    ok(app.block(&A, &b, now).await);
    ok(app.block(&A, &b, now).await);
    assert_eq!(
        blocked(&app, A, now).await,
        json!([{"person":b,"avatar":1,"name":null,"song":{"title":"Two","artist":"B"}}])
    );
    // The other side is not told, and cannot lift it.
    assert_eq!(blocked(&app, B, now).await, json!([]));
    assert_eq!(code(app.unblock(&B, &a, now).await), 404);
    // With both blocks in place, one is not enough.
    ok(app.block(&B, &a, now).await);
    ok(app.unblock(&A, &b, now).await);
    assert!(look(&app, A, None, now).await.people.is_empty());
    ok(app.unblock(&B, &a, now).await);
    assert_eq!(look(&app, A, None, now).await.people.len(), 1);
    assert_eq!(count(&db, "chats").await, 0);
}

#[sqlx::test]
async fn unblocking_does_not_allow_a_second_note(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    let (b, a) = (who(&app, A, B).await, who(&app, B, A).await);
    assert_eq!(write(&app, A, B, "Ciao", now).await, 204);
    ok(app.ignore(&B, &a, now).await);
    ok(app.block(&A, &b, now).await);
    ok(app.unblock(&A, &b, now).await);
    assert_eq!(write(&app, A, B, "Ehi", now).await, 409);
    // The other person can still start over, and be answered.
    assert_eq!(write(&app, B, A, "Ciao", now).await, 204);
    assert!(chats(&app, A, now).await[0].name.is_none());
    assert_eq!(write(&app, A, B, "Eccomi", now).await, 204);
    assert!(chats(&app, A, now).await[0].name.is_some());
    // Whoever unblocks the author of a note lets them write again.
    wipe(&db).await;
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    assert_eq!(write(&app, A, B, "Ciao", now).await, 204);
    let a = who(&app, B, A).await;
    ok(app.block(&B, &a, now).await);
    ok(app.unblock(&B, &a, now).await);
    assert_eq!(write(&app, A, B, "Ehi", now).await, 204);
}

#[sqlx::test]
async fn a_report_blocks_and_tells_who_wrote_what(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    for (from, to, text) in [(A, B, "Ciao"), (B, A, "Offesa"), (A, B, "Privato")] {
        assert_eq!(write(&app, from, to, text, now).await, 204);
    }
    let b = who(&app, A, B).await;
    let (number, done) = ok(app.report(&A, &b, Reason::Harassment, now).await);
    let number = number.unwrap();
    assert_eq!(done, Ok(()));
    let mut one = db.acquire().await.unwrap();
    let open = ok(reports::list(&mut one, &app.keys, None).await);
    let (a_id, b_id) = (id(&app, A).await, id(&app, B).await);
    assert!(!open[0].summary().contains("Offesa"));
    let open = [open[0].detail()];
    for part in [
        format!("Segnalazione {number}, aperta"),
        "molestie".into(),
        format!("segnalata: {b_id} \"Echo\""),
        format!("da: persona {a_id}"),
        format!("persona {a_id} (segnala): \"Privato\""),
        "Ultimo messaggio: \"Offesa\"".into(),
    ] {
        assert!(open[0].contains(&part), "{open:?}");
    }
    assert_eq!(open.len(), 1);
    let around = look(&app, A, None, now).await;
    assert!(around.chats.is_empty() && around.people.is_empty());
    assert_eq!(around.blocked.unwrap()[0].name.as_deref(), Some("Echo"));
    for other in [A, [99; 32]] {
        let handle = who(&app, A, other).await;
        assert_eq!(code(app.report(&A, &handle, Reason::Spam, now).await), 404);
    }
    // It stays for as long as it is open, then for 90 days.
    ok(sweep(&app, now + days(400)).await);
    assert_eq!(count(&db, "reports").await, 1);
    assert_eq!(count(&db, "profiles").await, 0);
    let closed = now + days(400);
    assert!(ok(reports::close_report(&mut one, number, closed).await));
    assert!(!ok(reports::close_report(&mut one, number, closed).await));
    assert!(ok(reports::list(&mut one, &app.keys, None).await).is_empty());
    for (after, left) in [(89, 1), (90, 0)] {
        ok(sweep(&app, closed + days(after)).await);
        assert_eq!(count(&db, "reports").await, left);
    }
}

// The same report again and again, as if every phone request reached a different server.
#[sqlx::test]
async fn a_thousand_reports_of_one_person_make_one(db: PgPool) {
    let mut app = App::test(db.clone()).await;
    app.db = pool(&db);
    let known = handles(&crate::router(app.clone(), true)).await;
    let path = format!("/api/people/{}/report", known[&(0, 1)].as_str().unwrap());
    let tasks: Vec<_> = (0..10)
        .map(|_| {
            let (server, path) = (crate::router(app.twin(), true), path.clone());
            tokio::spawn(async move {
                for _ in 0..100 {
                    let answer = call(&server, "a", "POST", &path, json!({"reason":"spam"})).await;
                    assert_eq!(answer, (204, Value::Null));
                }
            })
        })
        .collect();
    for task in tasks {
        task.await.unwrap();
    }
    assert_eq!(count(&db, "blocks").await, 1);
    assert_eq!(count(&db, "reports").await, 1);
}

// Spam must not hide that somebody seems a minor, and neither may be repeated.
#[sqlx::test]
async fn a_thousand_reports_with_every_reason_make_one_each(db: PgPool) {
    const REASONS: [&str; 4] = ["spam", "minor", "harassment", "other"];
    let mut app = App::test(db.clone()).await;
    app.db = pool(&db);
    let server = crate::router(app.clone(), true);
    let known = handles(&server).await;
    let path = format!("/api/people/{}/report", known[&(0, 1)].as_str().unwrap());
    for (reason, rows) in [("spam", 1), ("minor", 2)] {
        let answer = call(&server, "a", "POST", &path, json!({"reason":reason})).await;
        assert_eq!(answer, (204, Value::Null));
        assert_eq!(count(&db, "reports").await, rows, "{reason}");
    }
    let tasks: Vec<_> = (0..10)
        .map(|_| {
            let (server, path) = (crate::router(app.twin(), true), path.clone());
            tokio::spawn(async move {
                for n in 0..100 {
                    let body = json!({"reason":REASONS[n % 4]});
                    let answer = call(&server, "a", "POST", &path, body).await;
                    assert_eq!(answer, (204, Value::Null));
                }
            })
        })
        .collect();
    for task in tasks {
        task.await.unwrap();
    }
    let reasons: Vec<String> = sqlx::query_scalar("SELECT reason FROM reports ORDER BY reason")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(reasons, ["harassment", "minor", "other", "spam"]);
    assert_eq!(count(&db, "blocks").await, 1);
}

async fn quoted(app: &App) -> Vec<String> {
    let mut db = app.db.acquire().await.unwrap();
    let open = ok(reports::list(&mut db, &app.keys, None).await);
    let last = |r: &reports::Report| r.detail().rsplit(": ").next().unwrap().to_string();
    open.iter().map(last).collect()
}

// The number of the report, if it was a new one. Also when there is nobody to block.
async fn accuse(app: &App, from: Hash, handle: &str, now: Now) -> Option<i64> {
    let (number, done) = ok(app.report(&from, handle, Reason::Harassment, now).await);
    assert_eq!(done, Ok(()));
    number
}

// Everything whoever runs the server reads in the open reports.
async fn details(app: &App) -> Vec<String> {
    let mut db = app.db.acquire().await.unwrap();
    let open = ok(reports::list(&mut db, &app.keys, None).await);
    open.iter().map(|r| r.detail()).collect()
}

#[sqlx::test]
async fn blocking_first_does_not_hide_a_threat(db: PgPool) {
    let now = Now::new();
    for answered in [false, true] {
        wipe(&db).await;
        let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
        assert_eq!(write(&app, A, B, "MINACCIA", now).await, 204);
        if answered {
            assert_eq!(write(&app, B, A, "Smettila", now).await, 204);
        }
        let a = who(&app, B, A).await;
        ok(app.block(&A, &who(&app, A, B).await, now).await);
        accuse(&app, B, &a, now).await;
        let details = details(&app).await;
        assert!(details[0].contains("MINACCIA"), "{details:?}");
        assert_eq!(details[0].contains("Smettila"), answered, "{details:?}");
    }
}

#[sqlx::test]
async fn a_kind_message_does_not_replace_a_threat(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    for (from, to, text) in [
        (A, B, "Ciao"),
        (B, A, "Eccomi"),
        (A, B, "MINACCIA"),
        (A, B, "buona giornata"),
    ] {
        assert_eq!(write(&app, from, to, text, now).await, 204);
    }
    let a = who(&app, B, A).await;
    accuse(&app, B, &a, now).await;
    let details = details(&app).await;
    assert!(details[0].contains("MINACCIA"), "{details:?}");
    assert!(details[0].contains("buona giornata"), "{details:?}");
}

#[sqlx::test]
async fn deleting_the_profile_does_not_escape_a_report(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    assert_eq!(write(&app, A, B, "MINACCIA", now).await, 204);
    let a = who(&app, B, A).await;
    ok(app.delete(&A).await);
    let answer = app.report(&B, &a, Reason::Harassment, now).await;
    assert_eq!(code(answer), 204);
    let details = details(&app).await;
    assert!(details[0].contains("MINACCIA"), "{details:?}");
    // Nobody is left to block.
    assert_eq!(count(&db, "blocks").await, 0);
}

// Every way a conversation ends for B, whose copy must look the same in all of them.
async fn ended(db: &PgPool, by_deletion: bool, answered: bool, now: Now) -> (App, String) {
    wipe(db).await;
    let app = crowd(db, &[("One", "A"), ("Two", "B")], now).await;
    assert_eq!(write(&app, A, B, "MINACCIA", now).await, 204);
    if answered {
        assert_eq!(write(&app, B, A, "Smettila", now).await, 204);
    }
    let a = who(&app, B, A).await;
    match by_deletion {
        true => ok(app.delete(&A).await),
        false => ok(app.block(&A, &who(&app, A, B).await, now).await),
    }
    (app, a)
}

async fn closed(app: &App, key: Hash, now: Now) -> Value {
    json!(look(app, key, None, now).await.closed)
}

#[sqlx::test]
async fn a_closed_conversation_can_be_reported_for_a_week_without_saying_why(db: PgPool) {
    let now = Now::new();
    let week = now + days(7);
    for answered in [false, true] {
        for by_deletion in [false, true] {
            let name = if answered { json!("Echo") } else { Value::Null };
            let (app, a) = ended(&db, by_deletion, answered, now).await;
            let around = json!(look(&app, B, None, now).await);
            // Neither why, nor what it said.
            let entry = json!([{"person":a,"avatar":1,"name":name}]);
            assert_eq!(around["closed"], entry);
            assert!(!around.to_string().contains("MINACCIA"), "{around}");
            assert!(!around.to_string().contains("Smettila"), "{around}");
            // Nobody but whom it concerns, and moderation only knows with a report.
            assert_eq!(code(app.report(&C, &a, Reason::Spam, now).await), 404);
            assert!(details(&app).await.is_empty());
            let last = now + minutes(7 * 24 * 60 - 1);
            ok(sweep(&app, last).await);
            assert_eq!(closed(&app, B, last).await, entry);
            assert!(accuse(&app, B, &a, last).await.is_some());
            assert!(accuse(&app, B, &a, last).await.is_none());
            let details = details(&app).await;
            assert_eq!(details.len(), 1);
            assert!(
                details[0].contains("(segnalata): \"MINACCIA\""),
                "{details:?}"
            );
            assert!(details[0].contains("\"Echo\""), "{details:?}");
            // Reported: no longer in the list. Somebody who is gone is not blocked.
            assert_eq!(closed(&app, B, last).await, json!([]));
            let blocks = if by_deletion { 0 } else { 2 };
            assert_eq!(count(&db, "blocks").await, blocks);
            // After a week it is over, whether or not the cleanup came by.
            let (app, a) = ended(&db, by_deletion, answered, now).await;
            let late = week + minutes(1);
            for swept in [false, true] {
                if swept {
                    ok(sweep(&app, late).await);
                    assert_eq!(count(&db, "closed").await, 0);
                }
                assert_eq!(closed(&app, B, late).await, json!([]));
                let answer = code(app.report(&B, &a, Reason::Spam, late).await);
                assert_eq!(answer, if by_deletion { 404 } else { 204 });
            }
            assert!(!details_text(&app).await.contains("MINACCIA"));
        }
    }
}

async fn details_text(app: &App) -> String {
    details(app).await.join("\n")
}

// Blocking, unblocking and a kind note must not leave only the kind note.
#[sqlx::test]
async fn starting_over_does_not_hide_what_came_before(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    let (b, a) = (who(&app, A, B).await, who(&app, B, A).await);
    assert_eq!(write(&app, A, B, "Ciao", now).await, 204);
    assert_eq!(write(&app, B, A, "Eccomi", now).await, 204);
    assert_eq!(write(&app, A, B, "MINACCIA", now).await, 204);
    for _ in 0..2 {
        ok(app.block(&A, &b, now).await);
        ok(app.unblock(&A, &b, now).await);
    }
    assert_eq!(write(&app, A, B, "buona giornata", now).await, 204);
    ok(app.block(&A, &b, now).await);
    // Closed twice, but they are the same person for whoever looks at the list.
    assert_eq!(count(&db, "closed").await, 4);
    let entry = json!([{"person":a,"avatar":1,"name":"Echo"}]);
    assert_eq!(closed(&app, B, now).await, entry);
    ok(app.unblock(&A, &b, now).await);
    assert_eq!(write(&app, A, B, "scusa", now).await, 409);
    assert_eq!(write(&app, B, A, "Basta", now).await, 204);
    accuse(&app, B, &a, now).await;
    let text = details_text(&app).await;
    let (mine, theirs) = (id(&app, B).await, id(&app, A).await);
    let said = [
        (theirs, "segnalata", "Ciao"),
        (mine, "segnala", "Eccomi"),
        (theirs, "segnalata", "MINACCIA"),
        (theirs, "segnalata", "buona giornata"),
        (mine, "segnala", "Basta"),
    ];
    let said = said.map(|(who, role, text)| format!("\n  persona {who} ({role}): \"{text}\""));
    assert!(
        text.contains(&format!(":{}\nUltimo", said.concat())),
        "{text}"
    );
    assert_eq!(quoted(&app).await, ["\"buona giornata\""]);
}

// What each wrote in a report, without the last message quoted on its own.
async fn said(app: &App) -> Vec<String> {
    let text = details_text(app).await;
    let lines = text.lines().filter(|line| line.starts_with("  persona "));
    lines.map(String::from).collect()
}

// As long as the server keeps it, a threat is in the report, whoever wrote after it and
// however the conversation ended.
#[sqlx::test]
async fn a_threat_followed_by_forty_nine_messages_is_in_the_report(db: PgPool) {
    let now = Now::new();
    for end in ["report", "block", "delete"] {
        for kind in [A, B] {
            wipe(&db).await;
            let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
            let (b, a) = (who(&app, A, B).await, who(&app, B, A).await);
            assert_eq!(write(&app, A, B, "Ciao", now).await, 204);
            assert_eq!(write(&app, B, A, "Eccomi", now).await, 204);
            assert_eq!(write(&app, A, B, "MINACCIA", now).await, 204);
            for n in 1..MESSAGES {
                let to = if kind == A { B } else { A };
                assert_eq!(write(&app, kind, to, &format!("n{n}."), now).await, 204);
            }
            match end {
                "block" => ok(app.block(&A, &b, now).await),
                "delete" => ok(app.delete(&A).await),
                _ => {}
            }
            accuse(&app, B, &a, now).await;
            let said = said(&app).await;
            assert_eq!(said.len(), 50, "{end}: {said:?}");
            assert!(said[0].ends_with("(segnalata): \"MINACCIA\""), "{said:?}");
            assert!(said[49].ends_with("\"n49.\""), "{said:?}");
        }
    }
}

// However many times the reported person blocks, unblocks and starts again, and however
// much the other one answers.
#[sqlx::test]
async fn repeated_blocks_never_hide_the_first_threat(db: PgPool) {
    let now = Now::new();
    // More of the first conversation, times they start over, answers each time.
    for (more, rounds, answers) in [
        (1, 3, 24),
        (1, 8, 24),
        (1, 130, 1),
        (47, 8, 24),
        (47, 60, 1),
    ] {
        wipe(&db).await;
        let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
        let (b, a) = (who(&app, A, B).await, who(&app, B, A).await);
        for (from, to, text) in [(A, B, "Ciao"), (B, A, "Eccomi"), (A, B, "MINACCIA")] {
            assert_eq!(write(&app, from, to, text, now).await, 204);
        }
        for _ in 0..more {
            assert_eq!(write(&app, A, B, "buona giornata", now).await, 204);
        }
        for n in 0..rounds {
            ok(app.block(&A, &b, now).await);
            ok(app.unblock(&A, &b, now).await);
            assert_eq!(write(&app, A, B, &format!("giro {n}."), now).await, 204);
            // At least one, or there could be no other note.
            for _ in 0..answers {
                assert_eq!(write(&app, B, A, "Basta", now).await, 204);
            }
        }
        accuse(&app, B, &a, now).await;
        let said = said(&app).await;
        // The first conversation is whole and comes first.
        for (line, text) in said
            .iter()
            .zip(["Ciao", "Eccomi", "MINACCIA", "buona giornata"])
        {
            assert!(line.contains(text), "{rounds}: {said:?}");
        }
        let whole = 3 + more;
        assert_eq!(said.iter().filter(|l| l.contains("buona")).count(), more);
        assert_eq!(said.len(), (whole + rounds * (1 + answers)).min(MOST));
        // The others have at least a message by the reported person, as far as there is room.
        let first = rounds.saturating_sub(MOST - whole);
        for n in first..rounds {
            let line = format!("(segnalata): \"giro {n}.\"");
            assert!(said.iter().any(|l| l.ends_with(&line)), "{line}: {said:?}");
        }
        assert_eq!(quoted(&app).await, [format!("\"giro {}.\"", rounds - 1)]);
    }
}

// Two IDs of the same person: neither the list nor what happens to it may link them.
#[sqlx::test]
async fn closed_conversations_do_not_link_two_ids(db: PgPool) {
    let now = Now::new();
    let app = App::test(db.clone()).await;
    let two = update("Two", "B");
    let mut later = now;
    let mut ids = Vec::new();
    for text in ["Prima", "Seconda"] {
        let b = meeting(&app, &two, later).await;
        assert_eq!(write(&app, B, A, text, later).await, 204);
        let a = who(&app, B, A).await;
        ok(app.block(&B, &a, later).await);
        ok(app.unblock(&B, &a, later).await);
        // The note still without an answer would keep the ID.
        sqlx::query("DELETE FROM chats").execute(&db).await.unwrap();
        ids.insert(0, b);
        later = later + minutes(61);
    }
    let people = |list: Value| -> Vec<Value> {
        let list = list.as_array().unwrap().iter();
        list.map(|c| c["person"].clone()).collect()
    };
    assert_ne!(ids[0], ids[1]);
    assert_eq!(people(closed(&app, A, later).await), ids);
    accuse(&app, A, &ids[0], later).await;
    assert_eq!(people(closed(&app, A, later).await), ids[1..]);
    // Moderation reads both.
    let text = details_text(&app).await;
    assert!(text.contains("Prima") && text.contains("Seconda"), "{text}");
}

#[sqlx::test]
async fn copies_go_with_the_profile_and_count_towards_the_daily_limit(db: PgPool) {
    let now = Now::new();
    let songs = [("One", "A"); 24];
    let app = crowd(&db, &songs, now).await;
    look(&app, A, None, now).await;
    for n in 2..=24 {
        assert_eq!(write(&app, [n; 32], A, "Offesa", now).await, 204);
        ok(app.delete(&[n; 32]).await);
    }
    let list = closed(&app, A, now).await;
    let list = list.as_array().unwrap();
    assert_eq!((list.len(), count(&db, "profiles").await), (23, 1));
    let mut made = 0;
    for entry in list {
        let handle = entry["person"].as_str().unwrap();
        made += i64::from(accuse(&app, A, handle, now).await.is_some());
    }
    // The list does not tell which ones were beyond the limit.
    assert_eq!(
        (made, closed(&app, A, now).await),
        (reports::PER_DAY, json!([]))
    );
    assert_eq!(count(&db, "closed").await, 23);
    ok(app.delete(&A).await);
    assert_eq!(count(&db, "closed").await, 0);
    assert_eq!(count(&db, "accounts").await, 0);
    assert_eq!(count(&db, "reports").await, reports::PER_DAY);
}

// Whoever wants to leave must always be able to.
#[sqlx::test]
async fn a_damaged_message_does_not_prevent_blocking_or_leaving(db: PgPool) {
    let now = Now::new();
    for by_deletion in [false, true] {
        wipe(&db).await;
        let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
        let (b, a) = (who(&app, A, B).await, who(&app, B, A).await);
        assert_eq!(write(&app, A, B, "MINACCIA", now).await, 204);
        assert_eq!(write(&app, B, A, "Rovinato", now).await, 204);
        sqlx::query("UPDATE messages SET text = '\\x00' WHERE number = 2")
            .execute(&db)
            .await
            .unwrap();
        match by_deletion {
            true => ok(app.delete(&A).await),
            false => ok(app.block(&A, &b, now).await),
        }
        accuse(&app, B, &a, now).await;
        assert_eq!(quoted(&app).await, ["\"MINACCIA\""]);
    }
}

// As saved before there were conversations: only the last message.
async fn old_report(app: &App, person: i64, text: &str) -> i64 {
    let id: i64 = sqlx::query_scalar("SELECT nextval(pg_get_serial_sequence('reports', 'id'))")
        .fetch_one(&app.db)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO reports (id, reporter, person, reason, created_at, name, text, key)
         VALUES ($1, 0, $2, 'spam', now(), $3, $4, $5)",
    )
    .bind(id)
    .bind(person)
    .bind(app.keys.seal(Place::ReportedName(id), "Vecchio"))
    .bind(app.keys.seal(Place::ReportedText(id), text))
    .bind(app.keys.latest())
    .execute(&app.db)
    .await
    .unwrap();
    id
}

#[sqlx::test]
async fn reports_from_before_are_still_readable(db: PgPool) {
    let app = App::test(db).await;
    old_report(&app, 7, "Offesa").await;
    let text = details_text(&app).await;
    let end =
        "Persona segnalata: 7 \"Vecchio\"\nSegnalata da: persona 0\nUltimo messaggio: \"Offesa\"";
    assert!(text.ends_with(end), "{text}");
}

#[sqlx::test]
async fn only_a_new_message_or_reason_makes_another_report(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B"), ("Three", "C")], now).await;
    let b = who(&app, A, B).await;
    let report = async |reason| ok(app.report(&A, &b, reason, now).await);
    assert_eq!(report(Reason::Spam).await, (Some(1), Ok(())));
    assert_eq!(report(Reason::Spam).await, (None, Ok(())));
    assert_eq!(quoted(&app).await, ["nessuno"]);
    // The same words twice are still two messages.
    for (number, text) in [(2, "Offesa"), (3, "Offesa"), (4, "Altra")] {
        ok(app.unblock(&A, &b, now).await);
        assert_eq!(write(&app, B, A, text, now).await, 204);
        assert_eq!(report(Reason::Spam).await, (Some(number), Ok(())));
        assert_eq!(report(Reason::Spam).await, (None, Ok(())));
    }
    let all = ["nessuno", "\"Offesa\"", "\"Offesa\"", "\"Altra\""];
    assert_eq!(quoted(&app).await, all);
    // Unblocked and silent since: nothing to add, but blocked again.
    ok(app.unblock(&A, &b, now).await);
    assert_eq!(report(Reason::Spam).await, (None, Ok(())));
    assert_eq!(look(&app, A, None, now).await.blocked.unwrap().len(), 1);
    assert_eq!(quoted(&app).await, all);
    // Somebody else's report of the same person, and one of somebody else, are others.
    let other = who(&app, C, B).await;
    assert_eq!(
        ok(app.report(&C, &other, Reason::Spam, now).await).0,
        Some(5)
    );
    let other = who(&app, A, C).await;
    assert_eq!(
        ok(app.report(&A, &other, Reason::Spam, now).await).0,
        Some(6)
    );
    // Closing all but one changes nothing, closing the last one allows another.
    let mut one = db.acquire().await.unwrap();
    for (number, next) in [(1, None), (2, None), (3, None), (4, Some(7))] {
        assert!(ok(reports::close_report(&mut one, number, now).await));
        assert_eq!(report(Reason::Spam).await, (next, Ok(())));
    }
    // Another reason needs no message. Once it is closed, it can be given again.
    assert_eq!(report(Reason::Minor).await, (Some(8), Ok(())));
    assert_eq!(report(Reason::Minor).await, (None, Ok(())));
    assert!(ok(reports::close_report(&mut one, 8, now).await));
    assert_eq!(report(Reason::Spam).await, (None, Ok(())));
    assert_eq!(report(Reason::Minor).await, (Some(9), Ok(())));
}

#[sqlx::test]
async fn open_reports_about_minors_come_first(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B"), ("Three", "C")], now).await;
    look(&app, A, None, now).await;
    for other in [B, C] {
        let handle = who(&app, A, other).await;
        for reason in [Reason::Spam, Reason::Minor, Reason::Other] {
            assert_eq!(ok(app.report(&A, &handle, reason, now).await).1, Ok(()));
        }
    }
    let mut one = db.acquire().await.unwrap();
    let open = ok(reports::list(&mut one, &app.keys, None).await);
    let lines: Vec<_> = open.iter().map(|r| r.summary()).collect();
    let numbers: Vec<_> = lines.iter().map(|l| l.split(' ').next().unwrap()).collect();
    assert_eq!(numbers, ["2", "5", "1", "3", "4", "6"]);
    assert!(lines[..2].iter().all(|l| l.contains("sembra minorenne")));
}

#[sqlx::test]
async fn a_report_shows_the_others_on_the_same_person(db: PgPool) {
    let now = Now::new();
    let songs = [("One", "A"); 24];
    let app = crowd(&db, &songs, now).await;
    let mut one = db.acquire().await.unwrap();
    let report = async |from: Hash, on: Hash, reason, now| {
        let handle = who(&app, from, on).await;
        ok(app.report(&from, &handle, reason, now).await).0.unwrap()
    };
    look(&app, A, None, now).await;
    assert_eq!(write(&app, B, A, "Offesa\n\u{1b}[2J", now).await, 204);
    assert_eq!(report(A, B, Reason::Spam, now).await, 1);
    // Somebody else, who does not count.
    assert_eq!(report(A, C, Reason::Other, now).await, 2);
    let mut others = async |id| {
        let found = ok(reports::list(&mut one, &app.keys, Some(id)).await);
        ok(reports::others(&mut one, &app.keys, &found[0]).await)
    };
    let none = "Altre segnalazioni sulla stessa persona: nessuna";
    assert_eq!(others(1).await, none);
    assert_eq!(report(A, B, Reason::Minor, now + days(1)).await, 3);
    assert_eq!(report(C, B, Reason::Other, now + days(2)).await, 4);
    let mut two = db.acquire().await.unwrap();
    // Closing one names those still open, and leaves them so.
    assert!(ok(reports::close_report(&mut two, 1, now + days(3)).await));
    assert_eq!(
        ok(reports::still_open(&mut two, 1).await).unwrap(),
        "Sulla stessa persona restano aperte: 3 (sembra minorenne), 4 (altro)"
    );
    assert_eq!(ok(reports::list(&mut two, &app.keys, None).await).len(), 3);
    let day = |n| (now + days(n)).time.date();
    let title = "Altre segnalazioni sulla stessa persona:";
    let first = format!(
        "1  |  {}  |  spam o truffa  |  chiusa il {}  |  \"Offesa\\n\\u{{1b}}[2J\"",
        day(0),
        day(3)
    );
    let third = format!(
        "3  |  {}  |  sembra minorenne  |  aperta  |  \"Offesa\\n\\u{{1b}}[2J\"",
        day(1)
    );
    assert_eq!(others(4).await, format!("{title}\n{third}\n{first}"));
    assert_eq!(others(2).await, none);
    // Exactly as many as are shown, then one more: the oldest is only counted.
    for n in 4..=21 {
        report([n; 32], B, Reason::Spam, now + days(2)).await;
    }
    let shown = others(4).await;
    assert_eq!(shown.lines().count(), 1 + reports::OTHERS as usize);
    assert!(shown.ends_with(&first), "{shown}");
    let last = report([22; 32], B, Reason::Spam, now + days(2)).await;
    let shown = others(4).await;
    let lines: Vec<_> = shown.lines().collect();
    assert_eq!(lines.len(), 2 + reports::OTHERS as usize);
    assert!(lines[1].starts_with(&format!("{last}  |")), "{shown}");
    assert_eq!(lines[20], third);
    assert_eq!(lines[21], "Altre meno recenti, non mostrate: 1");
    // The only one on somebody leaves nothing to say.
    assert!(ok(reports::close_report(&mut two, 2, now).await));
    assert_eq!(ok(reports::still_open(&mut two, 2).await), None);
}

// Without room for the block the conversation stays, and its last message with it.
#[sqlx::test]
async fn a_message_already_reported_is_not_new_even_if_it_is_still_there(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    fill_blocks(&db, id(&app, A).await).await;
    let b = who(&app, A, B).await;
    for (text, number) in [("Offesa", 1), ("Altra", 2)] {
        assert_eq!(write(&app, B, A, text, now).await, 204);
        for expected in [Some(number), None, None] {
            let (made, done) = ok(app.report(&A, &b, Reason::Spam, now).await);
            assert_eq!(made, expected);
            assert!(done.is_err());
        }
        assert_eq!(write(&app, A, B, "Basta", now).await, 204);
        assert_eq!(ok(app.report(&A, &b, Reason::Spam, now).await).0, None);
    }
    assert_eq!(quoted(&app).await, ["\"Offesa\"", "\"Altra\""]);
    // With another reason it is quoted there as well, then both are known.
    for (reason, expected) in [
        (Reason::Other, Some(3)),
        (Reason::Other, None),
        (Reason::Spam, None),
    ] {
        assert_eq!(ok(app.report(&A, &b, reason, now).await).0, expected);
    }
    assert_eq!(quoted(&app).await[2], "\"Altra\"");
}

// Many people reported at the same time, each request on a different server.
#[sqlx::test]
async fn beyond_twenty_a_day_reports_only_block(db: PgPool) {
    let now = Now::new();
    let songs = [("One", "A"); 31];
    let mut app = crowd(&db, &songs, now).await;
    look(&app, A, None, now).await;
    app.db = pool(&db);
    let report = async |people: std::ops::RangeInclusive<u8>, now: Now| {
        let mut tasks = Vec::new();
        for n in people {
            let (app, handle) = (app.twin(), who(&app, A, [n; 32]).await);
            tasks.push(tokio::spawn(async move {
                ok(app.report(&A, &handle, Reason::Spam, now).await)
            }));
        }
        let mut made = 0;
        for task in tasks {
            let (number, done) = task.await.unwrap();
            assert_eq!(done, Ok(()));
            made += i64::from(number.is_some());
        }
        made
    };
    assert_eq!(report(2..=26, now).await, reports::PER_DAY);
    assert_eq!(count(&db, "reports").await, reports::PER_DAY);
    assert_eq!(count(&db, "blocks").await, 25);
    // Nor does another reason, for somebody already reported.
    let person: i64 = sqlx::query_scalar("SELECT person FROM reports LIMIT 1")
        .fetch_one(&db)
        .await
        .unwrap();
    for n in 2..=26 {
        if id(&app, [n; 32]).await == person {
            let handle = who(&app, A, [n; 32]).await;
            let answer = ok(app.report(&A, &handle, Reason::Minor, now).await);
            assert_eq!(answer, (None, Ok(())));
        }
    }
    assert_eq!(count(&db, "reports").await, reports::PER_DAY);
    // Closing them does not make room, only time does.
    let mut one = db.acquire().await.unwrap();
    for report in 1..=reports::PER_DAY {
        ok(reports::close_report(&mut one, report, now).await);
    }
    assert_eq!(report(27..=27, now + minutes(24 * 60 - 1)).await, 0);
    assert_eq!(count(&db, "blocks").await, 26);
    // Somebody else has their own limit.
    let other = who(&app, B, C).await;
    assert!(
        ok(app.report(&B, &other, Reason::Spam, now).await)
            .0
            .is_some()
    );
    assert_eq!(report(28..=31, now + days(1)).await, 4);
}

// Whoever was blocked could wait a year and come back with the same credential.
#[sqlx::test]
async fn a_block_outlives_the_profiles(db: PgPool) {
    let now = Now::new();
    for silent in [vec![A], vec![B], vec![A, B]] {
        wipe(&db).await;
        let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
        assert_eq!(write(&app, A, B, "Ciao", now).await, 204);
        ok(app.block(&A, &who(&app, A, B).await, now).await);
        let year = now + days(367);
        for key in [A, B].iter().filter(|key| !silent.contains(key)) {
            look(&app, *key, None, year).await;
        }
        ok(sweep(&app, year).await);
        assert_eq!(count(&db, "profiles").await, 2 - silent.len() as i64);
        assert_eq!(count(&db, "credentials").await, 2);
        for key in [A, B] {
            join(&app, key, &update("Back", "A"), year).await;
            look(&app, key, here(), year).await;
        }
        for key in [A, B] {
            assert!(look(&app, key, None, year).await.people.is_empty());
        }
        assert_eq!(blocked(&app, B, year).await, json!([]));
        let mine = look(&app, A, None, year).await.blocked.unwrap();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].song.as_ref().unwrap().title, "Two");
        ok(app.unblock(&A, &mine[0].person, year).await);
        for key in [A, B] {
            assert_eq!(look(&app, key, None, year).await.people.len(), 1);
        }
    }
}

async fn fill_blocks(db: &PgPool, owner: i64) {
    sqlx::query(
        "INSERT INTO blocks (owner, handle, person, avatar, key)
         SELECT $1, int8send(n), $1, 0, 1 FROM generate_series(1, 200) n",
    )
    .bind(owner)
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test]
async fn at_the_limit_new_blocks_are_refused_and_reports_still_count(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    let b = who(&app, A, B).await;
    fill_blocks(&db, id(&app, A).await).await;
    assert_eq!(code(app.block(&A, &b, now).await), 507);
    let (_, done) = ok(app.report(&A, &b, Reason::Spam, now).await);
    assert!(done.is_err());
    assert_eq!(count(&db, "reports").await, 1);
    let around = look(&app, A, None, now).await;
    let blocked = around.blocked.unwrap();
    assert_eq!((blocked.len(), around.people.len()), (200, 1));
    ok(app.unblock(&A, "0000000000000001", now).await);
    ok(app.block(&A, &b, now).await);
}

#[sqlx::test]
async fn any_request_keeps_the_profile_and_silence_ends_it(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B"), ("Three", "C")], now).await;
    assert_eq!(write(&app, A, B, "Ciao", now).await, 204);
    ok(app.block(&A, &who(&app, A, C).await, now).await);
    for key in [A, B, C] {
        ok(app.store(&key, &paused(), now).await);
    }
    // Eleven months at a time, each with a different request, even a failing one.
    let mut later = now;
    for action in 0..8 {
        later = later + days(330);
        let other = who(&app, A, B).await;
        match action {
            0 => drop(app.around(&A, None, None, later).await),
            1 => drop(app.write(&A, &other, "Ehi", &random(), later).await),
            2 => drop(app.ignore(&A, &other, later).await),
            3 => drop(app.block(&A, &"0".repeat(32), later).await),
            4 => drop(app.unblock(&A, &other, later).await),
            5 => drop(app.report(&A, "x", Reason::Spam, later).await),
            6 => drop(app.read(&A, later).await),
            _ => drop(app.store(&A, &paused(), later).await),
        }
        ok(app.around(&B, None, None, later).await);
        ok(sweep(&app, later).await);
        assert_eq!(
            count(&db, "profiles").await,
            if action == 0 { 3 } else { 2 }
        );
        let around = look(&app, A, None, later).await;
        let blocked = around.blocked.unwrap();
        assert_eq!((around.chats.len(), blocked.len()), (1, 1));
    }
    // One of the two goes silent, and the conversation goes with them.
    later = later + days(300);
    look(&app, A, None, later).await;
    ok(sweep(&app, later + days(67)).await);
    assert_eq!(code(app.around(&B, None, None, later).await), 404);
    assert!(chats(&app, A, later).await.is_empty());
    assert_eq!(count(&db, "messages").await, 0);
}

// Two phones side by side, both playing: what the first one calls the second.
async fn meeting(app: &App, theirs: &Update, now: Now) -> String {
    join(app, A, &update("One", "A"), now).await;
    join(app, B, theirs, now).await;
    for key in [A, B, A] {
        look(app, key, here(), now).await;
    }
    let around = look(app, A, None, now).await;
    assert_eq!(around.people.len(), 1);
    around.people[0].person.clone()
}

#[sqlx::test]
async fn meeting_again_after_an_hour_gives_a_new_id(db: PgPool) {
    let mut now = Now::new();
    let app = App::test(db).await;
    let two = update("Two", "B");
    let first = meeting(&app, &two, now).await;
    // Hours together, or apart for less than one: the same person.
    for apart in [1, 30, 59, 59, 59] {
        now = now + minutes(apart);
        assert_eq!(meeting(&app, &two, now).await, first);
    }
    now = now + minutes(60);
    let second = meeting(&app, &two, now).await;
    assert_ne!(second, first);
    // Looking around alone does not make them the same person again.
    for _ in 0..4 {
        now = now + minutes(20);
        look(&app, A, here(), now).await;
    }
    let third = meeting(&app, &two, now).await;
    assert!(third != second && third != first);
    // A note is enough to keep it, for both.
    ok(app.write(&A, &third, "Ciao", &random(), now).await);
    let back = chats(&app, B, now).await[0].person.clone();
    for _ in 0..9 {
        now = now + days(31);
        ok(sweep(&app, now).await);
        assert_eq!(meeting(&app, &two, now).await, third);
        assert_eq!(chats(&app, A, now).await[0].person, third);
        assert_eq!(chats(&app, B, now).await[0].person, back);
    }
}

// Everything a hostile client can read after using an ID from an earlier meeting,
// whatever the person is doing now.
#[sqlx::test]
async fn an_old_id_says_nothing_about_the_present(db: PgPool) {
    let start = Now::new();
    let now = start + minutes(40 * 60);
    let mut answers = Vec::new();
    for present in ["near", "seen", "chat", "far", "paused", "silent"] {
        for actions in [["note", "block"], ["ignore", "report"]] {
            wipe(&db).await;
            let app = App::test(db.clone()).await;
            let old = meeting(&app, &update("Two", "B"), start).await;
            app.table.lock().unwrap().sweep(now.tick);
            ok(app.store(&A, &update("One", "A"), now).await);
            let mut theirs = update("Now", "N");
            (theirs.name, theirs.avatar) = ("Nova".into(), 3);
            match present {
                // In range, before the viewer could look around.
                "near" => {
                    look(&app, A, here(), now).await;
                    ok(app.store(&B, &theirs, now).await);
                    look(&app, B, here(), now).await;
                }
                "seen" => assert_ne!(meeting(&app, &theirs, now).await, old),
                "chat" => {
                    let new = meeting(&app, &theirs, now).await;
                    ok(app.write(&A, &new, "Ciao", &random(), now).await);
                    assert_eq!(write(&app, B, A, "Eccomi", now).await, 204);
                }
                "far" => {
                    ok(app.store(&B, &theirs, now).await);
                    look(&app, B, north(3000.0), now).await;
                }
                "paused" => ok(app.store(&B, &paused(), now).await),
                _ => {}
            }
            let mut answer = Vec::new();
            for action in actions.iter().chain(&["note", "ignore", "block"]) {
                let status = match *action {
                    "note" => code(app.write(&A, &old, "Ciao", &random(), now).await),
                    "ignore" => code(app.ignore(&A, &old, now).await),
                    "block" => code(app.block(&A, &old, now).await),
                    _ => code(app.report(&A, &old, Reason::Spam, now).await),
                };
                let mut blocked = blocked(&app, A, now).await;
                for entry in blocked.as_array_mut().unwrap() {
                    assert_eq!(entry["person"], json!(old), "{present}");
                    entry["person"] = Value::Null;
                }
                answer.push((status, blocked));
            }
            assert!(look(&app, A, None, now).await.people.is_empty());
            answers.push((present, actions, answer));
        }
    }
    let expected: Vec<_> = answers[..2].iter().map(|(_, _, a)| a.clone()).collect();
    assert_eq!((expected[0][0].0, expected[0][1].0), (404, 204));
    // The song and the avatar of that meeting, not those of today.
    assert_eq!(
        expected[1][1].1,
        json!([{"person":null,"avatar":1,"name":null,"song":{"title":"Two","artist":"B"}}])
    );
    for (i, (present, actions, answer)) in answers.iter().enumerate() {
        assert_eq!(*answer, expected[i % 2], "{present} {actions:?}");
    }
}

#[sqlx::test]
async fn two_ids_of_one_person_stay_two_people(db: PgPool) {
    let now = Now::new();
    let later = now + minutes(60);
    let two = update("Two", "B");
    for reversed in [false, true] {
        wipe(&db).await;
        let app = App::test(db.clone()).await;
        let mut ids = [
            meeting(&app, &two, now).await,
            meeting(&app, &two, later).await,
        ];
        if reversed {
            ids.reverse();
        }
        for (i, id) in ids.iter().enumerate() {
            ok(app.block(&A, id, later).await);
            let mine = look(&app, A, None, later).await.blocked.unwrap();
            let mine: Vec<_> = mine.into_iter().map(|b| b.person).collect();
            assert_eq!(mine, ids[..=i]);
        }
        ok(app.unblock(&A, &ids[0], later).await);
        assert!(look(&app, A, None, later).await.people.is_empty());
        ok(app.unblock(&A, &ids[1], later).await);
        assert!(!ids.contains(&meeting(&app, &two, later).await));
    }
    // Lifting the block set with an old ID does not bring today's back either.
    wipe(&db).await;
    let app = App::test(db).await;
    let old = meeting(&app, &two, now).await;
    let new = meeting(&app, &two, later).await;
    ok(app.block(&A, &old, later).await);
    ok(app.unblock(&A, &old, later).await);
    assert_ne!(meeting(&app, &two, later).await, new);
}

#[sqlx::test]
async fn meetings_are_forgotten_after_thirty_days(db: PgPool) {
    let start = Now::new();
    for (day, answer) in [(29, 204), (30, 404)] {
        for swept in [false, true] {
            wipe(&db).await;
            let app = App::test(db.clone()).await;
            let old = meeting(&app, &update("Two", "B"), start).await;
            let now = start + days(day);
            if swept {
                ok(sweep(&app, now).await);
                assert_eq!(count(&db, "contacts").await, if day < 30 { 2 } else { 0 });
            }
            assert_eq!(code(app.block(&A, &old, now).await), answer);
        }
    }
}

#[sqlx::test]
async fn room_is_made_by_forgetting_the_oldest_meetings(db: PgPool) {
    let start = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], start).await;
    assert_eq!(write(&app, A, B, "Ciao", start).await, 204);
    let friend = who(&app, A, B).await;
    let me = id(&app, A).await;
    // Two thousand people who came by later, one every second.
    for statement in [
        "INSERT INTO accounts OVERRIDING SYSTEM VALUE SELECT n + 1000 FROM generate_series(1, 2000) n",
        "INSERT INTO profiles SELECT id, '', 0, false, now(), 1 FROM accounts WHERE id > 1000",
        "INSERT INTO contacts (viewer, handle, person, seen_at, avatar, key)
         SELECT c.account, int8send(id), id, now() + (id - 1000) * interval '1 second', 0, 1
         FROM accounts, credentials c WHERE id > 1000 AND c.hash = decode(repeat('01', 32), 'hex')",
    ] {
        sqlx::query(statement).execute(&db).await.unwrap();
    }
    let later = start + minutes(40);
    join(&app, C, &update("Three", "C"), later).await;
    ok(app.store(&A, &update("One", "A"), later).await);
    for key in [C, A] {
        look(&app, key, here(), later).await;
    }
    let kept: Vec<Vec<u8>> =
        sqlx::query_scalar("SELECT handle FROM contacts WHERE viewer = $1 ORDER BY seen_at")
            .bind(me)
            .fetch_all(&db)
            .await
            .unwrap();
    let kept: Vec<_> = kept.iter().map(|handle| hex(handle)).collect();
    assert!((1900..=2000).contains(&kept.len()), "{}", kept.len());
    // The very oldest are gone, not the one with a chat nor the recent ones.
    let passer = |n: i64| hex(&(1000 + n).to_be_bytes());
    assert!(kept.contains(&friend) && kept.contains(&who(&app, A, C).await));
    assert!(!kept.contains(&passer(1)) && kept.contains(&passer(100)));
    assert!(kept.contains(&passer(2000)));
}

#[sqlx::test]
async fn only_people_met_can_be_blocked_or_reported(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    let (four, five) = ([4; 32], [5; 32]);
    join(&app, C, &update("Three", "C"), now).await;
    look(&app, C, spot(41.9, 12.49), now).await;
    let far = who(&app, A, C).await;
    assert_eq!(code(app.block(&A, &far, now).await), 404);
    assert_eq!(code(app.report(&A, &far, Reason::Spam, now).await), 404);
    // Phone 4 sees phone 1 before being seen back: only one's own list counts.
    join(&app, four, &update("Four", "D"), now).await;
    look(&app, four, here(), now).await;
    assert_eq!(
        code(app.block(&A, &who(&app, A, four).await, now).await),
        404
    );
    assert_eq!(look(&app, A, None, now).await.people.len(), 2);
    ok(app.block(&A, &who(&app, A, four).await, now).await);
    // Seen once, then gone.
    let later = now + Duration::from_secs(30);
    look(&app, B, north(2000.0), later).await;
    let later = later + SETTLED;
    assert!(look(&app, A, None, later).await.people.is_empty());
    let b = who(&app, A, B).await;
    ok(app.block(&A, &b, later).await);
    ok(app.unblock(&A, &b, later).await);
    assert_eq!(ok(app.report(&A, &b, Reason::Spam, later).await).1, Ok(()));
    // A note is enough, even from somebody who never showed up in the list.
    join(&app, five, &update("Five", "E"), later).await;
    look(&app, five, here(), later).await;
    assert_eq!(write(&app, five, A, "Ciao", later).await, 204);
    let five = who(&app, A, five).await;
    assert_eq!(
        ok(app.report(&A, &five, Reason::Spam, later).await).1,
        Ok(())
    );
}

#[sqlx::test]
async fn beyond_the_limit_only_chats_go_on(db: PgPool) {
    let mut now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    assert_eq!(write(&app, A, B, "Ciao", now).await, 204);
    assert_eq!(write(&app, B, A, "Eccomi", now).await, 204);
    // Away as fast as possible, one new window of cells at a time.
    let mut away = 0.0;
    while !look(&app, A, at(away, 0.0), now).await.limited {
        now = now + Duration::from_secs(4);
        away += 300.0;
        assert!(away < 9000.0, "no limit");
        ok(app.store(&A, &update("One", "A"), now).await);
        ok(app.store(&B, &update("Two", "B"), now).await);
    }
    assert!(away > 2000.0);
    // Somebody already there does not see it arrive, not even after a while.
    join(&app, C, &update("Three", "C"), now).await;
    for seconds in [0, 10, 10] {
        now = now + Duration::from_secs(seconds);
        let theirs = look(&app, C, at(away, 0.0), now).await;
        assert!(theirs.people.is_empty());
        let mine = look(&app, A, at(away, 0.0), now).await;
        assert!(mine.people.is_empty() && !mine.visible);
        assert_eq!(mine.chats[0].name.as_deref(), Some("Echo"));
    }
    assert_eq!(write(&app, A, B, "Ci sei?", now).await, 204);
    // Pausing does not fill it up again.
    ok(app.store(&A, &paused(), now).await);
    ok(app.store(&A, &update("One", "A"), now).await);
    now = now + Duration::from_secs(4);
    assert!(look(&app, A, at(away + 300.0, 0.0), now).await.limited);
    // Cells seen in the last hour are free: going back works at once.
    let mut back = now;
    while away > 0.0 {
        away -= 300.0;
        back = back + Duration::from_secs(4);
        look(&app, A, at(away, 0.0), back).await;
    }
    back = back + SETTLED;
    let mine = look(&app, A, at(0.0, 0.0), back).await;
    assert!(mine.visible && !mine.limited);
    // With time it recovers by itself.
    let later = back + minutes(5);
    for key in [A, B] {
        ok(app.store(&key, &update("Two", "B"), later).await);
    }
    look(&app, B, at(0.0, 0.0), later).await;
    assert_eq!(look(&app, A, at(0.0, 0.0), later).await.people.len(), 1);
    look(&app, A, at(0.0, 3000.0), later).await;
    let far = look(&app, A, at(0.0, 3000.0), later + SETTLED).await;
    assert!(far.visible && !far.limited);
}

#[sqlx::test]
async fn pausing_and_blocking_are_immediate(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    ok(app.store(&B, &paused(), now).await);
    assert!(look(&app, A, None, now).await.people.is_empty());
    ok(app.store(&B, &update("Two", "B"), now).await);
    look(&app, B, here(), now).await;
    assert_eq!(look(&app, A, None, now).await.people.len(), 1);
    // Even while a crossing is still on its way.
    let later = now + Duration::from_secs(10);
    look(&app, B, north(500.0), later).await;
    assert_eq!(look(&app, A, None, later).await.people.len(), 1);
    let b = who(&app, A, B).await;
    ok(app.block(&A, &b, later).await);
    for key in [A, B] {
        assert!(look(&app, key, None, later).await.people.is_empty());
    }
    ok(app.unblock(&A, &b, later).await);
    ok(app.store(&B, &paused(), later).await);
    assert!(look(&app, A, None, later).await.people.is_empty());
}

// A new process on the same database: profiles, chats and blocks are there, what
// somebody is listening to and where is not.
#[sqlx::test]
async fn a_restart_keeps_what_matters_and_forgets_the_present(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B"), ("Three", "C")], now).await;
    assert_eq!(write(&app, A, B, "Ciao", now).await, 204);
    assert_eq!(write(&app, B, A, "Eccomi", now).await, 204);
    ok(app.block(&A, &who(&app, A, C).await, now).await);
    let before = look(&app, A, None, now).await;
    let app = App::new(db, (*app.keys).clone(), 10_000);
    let me = ok(app.read(&A, now).await);
    assert_eq!((&*me.name, me.avatar, me.sharing), ("Echo", 1, true));
    assert!(me.song.is_none());
    let after = look(&app, A, None, now).await;
    assert!(!after.visible && after.people.is_empty());
    assert_eq!(json!(before.chats), json!(after.chats));
    assert_eq!(json!(before.blocked), json!(after.blocked));
    // Back in the list with the next song, under the same ID.
    ok(app.store(&B, &update("Two", "B"), now).await);
    look(&app, B, here(), now).await;
    let people = look(&app, A, here(), now).await.people;
    assert_eq!(people.len(), 1);
    assert_eq!(people[0].person, before.chats[0].person);
}

#[sqlx::test]
async fn deleting_a_profile_leaves_only_what_a_report_may_need(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B"), ("Three", "C")], now).await;
    assert_eq!(write(&app, A, B, "Ciao", now).await, 204);
    assert_eq!(write(&app, B, A, "Eccomi", now).await, 204);
    let (a, c) = (who(&app, B, A).await, who(&app, A, C).await);
    ok(app.block(&A, &c, now).await);
    let gone = id(&app, A).await;
    ok(app.delete(&A).await);
    assert!(!app.table.lock().unwrap().listeners.contains_key(&gone));
    assert!(
        app.table
            .lock()
            .unwrap()
            .cells
            .values()
            .all(|p| !p.contains(&gone))
    );
    let text = dump(&db).await;
    assert!(!text.contains(&hex(&A)), "{text}");
    for (table, rows) in [
        ("accounts", 2),
        ("credentials", 2),
        ("profiles", 2),
        // B and C still see each other.
        ("contacts", 2),
        ("chats", 0),
        ("messages", 0),
        ("blocks", 0),
        // For B, who had a chat with A.
        ("closed", 1),
    ] {
        assert_eq!(count(&db, table).await, rows, "{table}");
    }
    assert!(chats(&app, B, now).await.is_empty());
    assert_eq!(code(app.block(&B, &a, now).await), 404);
    // Nothing the app may still have been sending brings it back.
    for _ in 0..2 {
        assert_eq!(code(app.store(&A, &update("One", "A"), now).await), 404);
        assert_eq!(code(app.around(&A, here(), None, now).await), 404);
        assert_eq!(code(app.delete(&A).await), 404);
    }
    assert_eq!(count(&db, "profiles").await, 2);
    assert_eq!(app.table.lock().unwrap().listeners.len(), 2);
    ok(sweep(&app, now + days(8)).await);
    assert_eq!(count(&db, "closed").await, 0);
    // Registering again starts from nothing.
    join(&app, A, &update("One", "A"), now).await;
    assert_ne!(id(&app, A).await, gone);
    let around = look(&app, A, here(), now).await;
    assert!(around.chats.is_empty() && around.blocked.unwrap().is_empty());
}

#[sqlx::test]
async fn a_deleted_profile_stays_blocked_and_reported(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    assert_eq!(write(&app, A, B, "Offesa", now).await, 204);
    let a = who(&app, B, A).await;
    assert_eq!(ok(app.report(&B, &a, Reason::Spam, now).await).1, Ok(()));
    ok(app.delete(&A).await);
    for (table, rows) in [
        ("accounts", 2),
        ("credentials", 2),
        ("profiles", 1),
        ("contacts", 0),
        ("chats", 0),
        ("blocks", 1),
        ("reports", 1),
    ] {
        assert_eq!(count(&db, table).await, rows, "{table}");
    }
    // The same credential comes back: still blocked.
    join(&app, A, &update("One", "A"), now).await;
    look(&app, A, here(), now).await;
    assert!(look(&app, B, None, now).await.people.is_empty());
    ok(app.delete(&A).await);
    // Once the block is lifted, the hash has no reason to stay.
    ok(app.unblock(&B, &a, now).await);
    assert_eq!(count(&db, "accounts").await, 1);
    assert!(!dump(&db).await.contains(&hex(&A)));
    assert_eq!(count(&db, "reports").await, 1);
    // The same for somebody whose profile only expired, if the owner deletes theirs.
    join(&app, A, &update("One", "A"), now).await;
    look(&app, A, here(), now).await;
    look(&app, B, here(), now).await;
    ok(app.block(&B, &who(&app, B, A).await, now).await);
    let year = now + days(367);
    look(&app, B, None, year).await;
    ok(sweep(&app, year).await);
    assert_eq!(count(&db, "accounts").await, 2);
    ok(app.delete(&B).await);
    assert_eq!(count(&db, "accounts").await, 0);
    // And for an owner whose own profile expired: their blocks can still be deleted.
    join(&app, A, &update("One", "A"), now).await;
    join(&app, B, &update("Two", "B"), now).await;
    look(&app, A, here(), now).await;
    look(&app, B, here(), now).await;
    ok(app.block(&B, &who(&app, B, A).await, now).await);
    ok(sweep(&app, year).await);
    assert_eq!(count(&db, "profiles").await, 0);
    assert_eq!(count(&db, "blocks").await, 1);
    // Whoever is only blocked has nothing left to delete.
    assert_eq!(code(app.delete(&A).await), 404);
    ok(app.delete(&B).await);
    assert_eq!(count(&db, "accounts").await, 0);
    assert_eq!(code(app.delete(&B).await), 404);
}

// A song on its way while the profile is being deleted, whichever comes first.
#[sqlx::test]
async fn a_song_sent_during_a_deletion_leaves_nothing(db: PgPool) {
    let now = Now::new();
    let app = App::test(db.clone()).await;
    for _ in 0..30 {
        join(&app, A, &update("One", "A"), now).await;
        let mut tasks = Vec::new();
        for n in 0..8 {
            let app = app.clone();
            tasks.push(tokio::spawn(async move {
                match n {
                    3 => code(app.delete(&A).await),
                    _ if n % 2 == 0 => code(app.store(&A, &update("Two", "B"), now).await),
                    _ => code(app.around(&A, here(), None, now).await),
                }
            }));
        }
        for task in tasks {
            assert!([204, 404].contains(&task.await.unwrap()));
        }
        let table = app.table.lock().unwrap();
        assert!(table.listeners.is_empty() && table.cells.is_empty());
    }
    assert_eq!(count(&db, "accounts").await, 0);
}

// As many connections as the server, but patient: here a 503 can only be a deadlock.
fn pool(db: &PgPool) -> PgPool {
    PgPoolOptions::new()
        .max_connections(16)
        .connect_lazy_with((*db.connect_options()).clone())
}

#[sqlx::test]
async fn twenty_notes_at_once_make_one(db: PgPool) {
    let now = Now::new();
    let mut app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    app.db = pool(&db);
    let b = who(&app, A, B).await;
    let tasks: Vec<_> = (0..20)
        .map(|n| {
            // As if every request reached a different server.
            let (app, b) = (app.twin(), b.clone());
            tokio::spawn(async move {
                code(
                    app.write(&A, &b, &format!("Nota {n}"), &random(), now)
                        .await,
                )
            })
        })
        .collect();
    let mut answers = Vec::new();
    for task in tasks {
        answers.push(task.await.unwrap());
    }
    answers.sort();
    assert_eq!(answers[0], 204);
    assert!(answers[1..].iter().all(|a| *a == 409), "{answers:?}");
    assert_eq!(count(&db, "messages").await, 1);
    let chat = &chats(&app, B, now).await[0];
    assert_eq!((chat.total, chat.messages.len()), (1, 1));
}

// Four people doing everything to each other at the same time, on many servers.
#[sqlx::test]
async fn concurrent_actions_never_contradict_each_other(db: PgPool) {
    let now = Now::new();
    let songs = [("One", "A"), ("Two", "B"), ("Three", "C"), ("Four", "D")];
    let mut app = crowd(&db, &songs, now).await;
    app.db = pool(&db);
    let tasks: Vec<_> = (0..12_u32)
        .map(|worker| {
            let app = app.twin();
            tokio::spawn(async move {
                let mut random = worker + 1;
                let mut next = |limit: u32| {
                    random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (random >> 16) % limit
                };
                for _ in 0..60 {
                    let me = [next(4) as u8 + 1; 32];
                    let other = [next(4) as u8 + 1; 32];
                    let handle = who(&app, me, other).await;
                    let answer = match next(10) {
                        0..=2 => code(app.around(&me, here(), None, now).await),
                        3 | 4 => code(
                            app.write(&me, &handle, "Ciao", &contacts::random(), now)
                                .await,
                        ),
                        5 => code(app.ignore(&me, &handle, now).await),
                        6 => code(app.block(&me, &handle, now).await),
                        7 => code(app.unblock(&me, &handle, now).await),
                        8 => code(app.report(&me, &handle, Reason::Other, now).await),
                        _ => {
                            let gone = code(app.delete(&me).await);
                            // Somebody else may be deleting them again already.
                            let profile = Profile {
                                name: "Echo".into(),
                                avatar: 1,
                                adult: true,
                            };
                            ok(app.register(&me, &profile, now).await);
                            code(app.store(&me, &update("Back", "A"), now).await);
                            gone
                        }
                    };
                    assert!([204, 404, 409].contains(&answer), "{answer}");
                }
            })
        })
        .collect();
    for task in tasks {
        task.await.unwrap();
    }
    // Nobody writes to somebody behind a block, and no message is miscounted.
    for (what, query) in [
        (
            "a chat behind a block",
            "SELECT count(*) FROM chats t JOIN blocks b
             ON (b.owner, b.person) IN ((t.low, t.high), (t.high, t.low)) WHERE t.total > 0",
        ),
        (
            "two notes without an answer",
            "SELECT count(*) FROM chats t WHERE NOT open AND
             (SELECT count(*) FROM messages m WHERE m.chat = t.id) <> total",
        ),
        (
            "an account nobody needs",
            "SELECT count(*) FROM accounts a WHERE id NOT IN (SELECT id FROM profiles)
             AND id NOT IN (SELECT person FROM blocks) AND id NOT IN (SELECT owner FROM blocks)",
        ),
    ] {
        let rows: i64 = sqlx::query_scalar(query).fetch_one(&db).await.unwrap();
        assert_eq!(rows, 0, "{what}");
    }
}

// Registering through the limit from many servers at once.
#[sqlx::test]
async fn more_than_256_profiles_work_up_to_the_limit(db: PgPool) {
    let now = Now::new();
    let mut app = App::test(db.clone()).await;
    app.db = pool(&db);
    app.limit = 300;
    let key = |n: u16| {
        let mut key = [0; 32];
        key[..2].copy_from_slice(&n.to_be_bytes());
        key
    };
    let tasks: Vec<_> = (0..310)
        .map(|n| {
            let app = app.twin();
            tokio::spawn(async move {
                let profile = Profile {
                    name: "Echo".into(),
                    avatar: 1,
                    adult: true,
                };
                (n, code(app.register(&key(n), &profile, now).await))
            })
        })
        .collect();
    let mut inside = Vec::new();
    for task in tasks {
        match task.await.unwrap() {
            (n, 204) => inside.push(n),
            (_, answer) => assert_eq!(answer, 503),
        }
    }
    assert_eq!(inside.len(), 300);
    assert_eq!(count(&db, "accounts").await, 300);
    // The ones already there go on, and one leaving makes room for another.
    for n in &inside {
        ok(app.store(&key(*n), &update("One", "A"), now).await);
    }
    let around = look(&app, key(inside[0]), here(), now).await;
    assert!(around.visible);
    ok(app.delete(&key(inside[0])).await);
    join(&app, A, &update("One", "A"), now).await;
}

#[sqlx::test]
async fn a_copy_of_the_database_tells_no_names_songs_or_messages(db: PgPool) {
    let now = Now::new();
    let app = App::test(db.clone()).await;
    for (key, name, title) in [
        (A, "Pseudonimo-Ada", "Titolo-Uno"),
        (B, "Pseudonimo-Leo", "Titolo-Due"),
    ] {
        let mut update = update(title, "Artista-Segreto");
        update.name = name.into();
        join(&app, key, &update, now).await;
        look(&app, key, here(), now).await;
    }
    look(&app, A, None, now).await;
    for (from, to, text) in [(A, B, "Messaggio-Ciao"), (B, A, "Messaggio-Eccomi")] {
        assert_eq!(write(&app, from, to, text, now).await, 204);
    }
    let check = async |app: &App| {
        let text = dump(&app.db).await.to_lowercase();
        for secret in ["pseudonimo", "titolo", "artista", "messaggio", "deadbeef"] {
            let found = text.contains(secret) || text.contains(&hex(secret.as_bytes()));
            assert!(!found, "{secret} in {text}");
        }
    };
    check(&app).await;
    assert_eq!(
        ok(app
            .report(&A, &who(&app, A, B).await, Reason::Spam, now)
            .await)
        .1,
        Ok(())
    );
    let blocked = look(&app, A, None, now).await.blocked.unwrap();
    assert_eq!(blocked[0].name.as_deref(), Some("Pseudonimo-Leo"));
    assert!(blocked[0].song.is_some());
    check(&app).await;
}

// At least two rows for every encrypted column. The reports from before have a text only.
async fn full(db: &PgPool, now: Now) -> App {
    let app = App::test(db.clone()).await;
    for (n, song) in (1..=6).zip(["One", "Two", "Three", "Four", "Five", "Six"]) {
        let mut update = update(song, "Artist");
        update.name = format!("Name {n}");
        join(&app, [n; 32], &update, now).await;
        look(&app, [n; 32], here(), now).await;
    }
    look(&app, A, None, now).await;
    for other in [B, C, [4; 32], [5; 32]] {
        assert_eq!(write(&app, A, other, "Ciao", now).await, 204);
        assert_eq!(write(&app, other, A, "Eccomi", now).await, 204);
    }
    for other in [[4; 32], [5; 32]] {
        let handle = who(&app, A, other).await;
        assert_eq!(
            ok(app.report(&A, &handle, Reason::Spam, now).await).1,
            Ok(())
        );
    }
    for text in ["Prima", "Seconda"] {
        old_report(&app, 0, text).await;
    }
    app
}

async fn everything(app: &App, now: Now) -> String {
    let mut all = String::new();
    for n in 1..=6 {
        let mut around = json!(look(app, [n; 32], None, now).await);
        // Only in memory: another server starts without.
        (around["people"], around["visible"]) = (Value::Null, Value::Null);
        around["version"] = Value::Null;
        around["me"] = json!(ok(app.read(&[n; 32], now).await).name);
        all += &around.to_string();
    }
    let mut db = app.db.acquire().await.unwrap();
    let open = ok(reports::list(&mut db, &app.keys, None).await);
    all + &open.iter().map(|r| r.detail()).collect::<String>()
}

#[sqlx::test]
async fn altered_and_moved_values_are_refused(db: PgPool) {
    let now = Now::new();
    let app = full(&db, now).await;
    let (me, other) = (id(&app, A).await, id(&app, B).await);
    let b = who(&app, A, B).await;
    let four = [4; 32];
    let a = who(&app, four, A).await;
    let row = format!("viewer = {}", id(&app, four).await);
    let read = async |table: &str| match table {
        "reports" => {
            let mut one = db.acquire().await.unwrap();
            code(reports::list(&mut one, &app.keys, None).await)
        }
        "contacts" => code(app.report(&A, &b, Reason::Spam, now).await),
        // The list reads the names, a report the messages.
        "closed" => match code(app.around(&four, None, None, now).await) {
            200..=299 => code(app.report(&four, &a, Reason::Spam, now).await),
            failed => failed,
        },
        _ => code(app.around(&A, None, None, now).await),
    };
    let mut checked = 0;
    // A row that somebody will read, for every encrypted column.
    for (table, column, row) in [
        ("profiles", "name", format!("id = {other}")),
        (
            "contacts",
            "song",
            format!("viewer = {me} AND person = {other}"),
        ),
        (
            "messages",
            "text",
            format!(
                "number = 1 AND chat = (SELECT id FROM chats WHERE low = {me} AND high = {other})"
            ),
        ),
        (
            "blocks",
            "name",
            "made = (SELECT min(made) FROM blocks)".into(),
        ),
        (
            "blocks",
            "song",
            "made = (SELECT min(made) FROM blocks)".into(),
        ),
        (
            "reports",
            "name",
            "id = (SELECT min(id) FROM reports)".into(),
        ),
        (
            "reports",
            "text",
            "id = (SELECT min(id) FROM reports)".into(),
        ),
        (
            "reports",
            "messages",
            "id = (SELECT min(id) FROM reports)".into(),
        ),
        ("closed", "name", row.clone()),
        ("closed", "messages", row),
    ] {
        let run = async |query: String, value: Option<&Vec<u8>>| {
            let mut run = sqlx::query_scalar::<_, Vec<u8>>(sqlx::AssertSqlSafe(query));
            if let Some(value) = value {
                run = run.bind(value);
            }
            run.fetch_all(&db).await.unwrap()
        };
        let mine = run(format!("SELECT {column} FROM {table} WHERE {row}"), None).await;
        assert_eq!(mine.len(), 1, "{table}.{column}");
        let mut altered = mine[0].clone();
        *altered.last_mut().unwrap() ^= 1;
        let mut values = vec![altered];
        // From every other row, and from the other columns of the same one.
        values.extend(
            run(
                format!("SELECT {column} FROM {table} WHERE NOT ({row}) AND {column} IS NOT NULL"),
                None,
            )
            .await,
        );
        assert!(values.len() > 1, "{table}.{column}");
        if let Some(near) = match column {
            "name" if table == "blocks" => Some("song"),
            "song" if table == "blocks" => Some("name"),
            "name" if table == "reports" => Some("text"),
            "text" | "messages" if table == "reports" => Some("name"),
            "name" if table == "closed" => Some("messages"),
            "messages" if table == "closed" => Some("name"),
            _ => None,
        } {
            values.extend(run(format!("SELECT {near} FROM {table} WHERE {row}"), None).await);
        }
        let write = format!("UPDATE {table} SET {column} = $1 WHERE {row} RETURNING {column}");
        for value in &values {
            run(write.clone(), Some(value)).await;
            assert_eq!(read(table).await, 500, "{table}.{column}");
            checked += 1;
        }
        run(write, Some(&mine[0])).await;
        if table != "contacts" {
            assert_eq!(read(table).await, 204, "{table}.{column}");
        }
    }
    assert!(checked > 20, "{checked}");
    let sealed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
         WHERE table_schema = 'public' AND data_type = 'bytea'
         AND table_name <> '_sqlx_migrations' AND column_name NOT IN ('hash', 'handle', 'proof', 'code')",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(
        sealed, 10,
        "a new encrypted column is missing above and in rotate.rs"
    );
}

#[sqlx::test]
async fn replacing_the_key_loses_nothing(db: PgPool) {
    let now = Now::new();
    let dir = std::env::temp_dir().join(format!("vybe-rotazione-{}", std::process::id()));
    let path = dir.join("chiave");
    let app = full(&db, now).await;
    app.keys.create(&path).unwrap();
    let before = everything(&app, now).await;
    let mut one = db.acquire().await.unwrap();
    for version in 2..4 {
        // The first time interrupted right after the new key was written.
        if version == 2 {
            let mut keys = Keys::read(&path).unwrap();
            keys.add();
            keys.replace(&path).unwrap();
            // A server started now reads both and seals with the new one.
            database::prepare(&mut one, &keys).await.unwrap();
            let half = App::new(db.clone(), keys, 10_000);
            let mut changed = update("One", "Artist");
            changed.name = "Name 1".into();
            changed.avatar = 2;
            ok(half.store(&A, &changed, now).await);
            changed.avatar = 1;
            ok(half.store(&A, &changed, now).await);
        }
        rotate(&mut one, &path).await.unwrap();
        let keys = Keys::read(&path).unwrap();
        assert_eq!(keys.versions().collect::<Vec<_>>(), [version]);
        for table in [
            "profiles", "contacts", "messages", "blocks", "reports", "closed",
        ] {
            let query = format!("SELECT count(*) FROM {table} WHERE key <> {version}");
            let left: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(query))
                .fetch_one(&db)
                .await
                .unwrap();
            assert_eq!(left, 0, "{table}");
        }
        assert_eq!(count(&db, "keys").await, 1);
        let new = App::new(db.clone(), keys, 10_000);
        assert_eq!(everything(&new, now).await, before);
        // The old key is good for nothing here, and cannot write either.
        assert_eq!(code(app.around(&A, None, None, now).await), 500);
        assert!(database::prepare(&mut one, &app.keys).await.is_err());
    }
    // A server that is running would go on with the old key.
    let running = database::pool((*db.connect_options()).clone());
    running.acquire().await.unwrap();
    assert!(
        rotate(&mut one, &path)
            .await
            .unwrap_err()
            .contains("acceso")
    );
    running.close().await;
    // A damaged value stops everything before any key is lost.
    sqlx::query("UPDATE messages SET text = set_byte(text, 30, get_byte(text, 30) # 1)")
        .execute(&db)
        .await
        .unwrap();
    assert!(rotate(&mut one, &path).await.is_err());
    assert_eq!(Keys::read(&path).unwrap().versions().count(), 2);
    std::fs::remove_dir_all(dir).unwrap();
}

#[derive(Clone, Copy, PartialEq)]
enum Line {
    Open,
    // Connections are dropped and refused.
    Down,
    // Nothing gets through and nobody says so. Connections made before stay dead.
    Frozen,
}

async fn proxy(host: String, port: u16, line: watch::Receiver<Line>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (mut near, _) = listener.accept().await.unwrap();
            let (host, mut line) = (host.clone(), line.clone());
            tokio::spawn(async move {
                if *line.borrow_and_update() == Line::Open {
                    let mut far = TcpStream::connect((host, port)).await.unwrap();
                    tokio::select! {
                        _ = tokio::io::copy_bidirectional(&mut near, &mut far) => return,
                        _ = line.changed() => {}
                    }
                }
                if *line.borrow() == Line::Frozen {
                    std::future::pending::<()>().await;
                }
            });
        }
    });
    address.port()
}

#[sqlx::test]
async fn an_outage_answers_503_and_ends_by_itself(db: PgPool) {
    let options = (*db.connect_options()).clone();
    let (switch, line) = watch::channel(Line::Open);
    let port = proxy(options.get_host().into(), options.get_port(), line).await;
    let mut app = App::test(db.clone()).await;
    app.db = database::pool(options.host("127.0.0.1").port(port));
    let router = crate::router(app, true);
    for key in ["a", "b"] {
        register(&router, key).await;
    }
    let place = json!({"place":{"lat":LAT,"lon":LON}});
    let song = json!({"name":"Echo","avatar":1,"adult":true,"sharing":true,
        "song":{"title":"One","artist":"A"}});
    for outage in [Line::Down, Line::Frozen, Line::Down, Line::Frozen] {
        let started = call(&router, "a", "PUT", "/api/me/playback", song.clone()).await;
        assert_eq!(started.0, 204);
        switch.send(outage).unwrap();
        // More requests than connections, all answered in time for the app.
        let start = Instant::now();
        let mut tasks = Vec::new();
        for n in 0..40 {
            let (router, place) = (router.clone(), place.clone());
            let key = if n % 2 == 0 { "a" } else { "b" };
            tasks.push(tokio::spawn(async move {
                call(&router, key, "POST", "/api/me/nearby", place).await.0
            }));
        }
        // Whatever is only in memory still works meanwhile.
        let live = call(&router, "", "GET", "/api/live", Value::Null).await;
        assert_eq!(live.1.as_array().unwrap().len(), 1);
        assert!(start.elapsed() < Duration::from_millis(500));
        for task in tasks {
            assert_eq!(task.await.unwrap(), 503);
        }
        assert!(start.elapsed() < Duration::from_millis(2500));
        assert_eq!(
            call(&router, "a", "DELETE", "/api/me", Value::Null).await.0,
            503
        );
        switch.send(Line::Open).unwrap();
        let back = Instant::now();
        while call(&router, "a", "POST", "/api/me/nearby", place.clone())
            .await
            .0
            != 200
        {
            assert!(back.elapsed() < Duration::from_secs(10), "still down");
        }
    }
}

// Every request with ten thousand profiles around: no table may be read from start
// to end. Only registering counts all the profiles.
#[sqlx::test]
async fn searches_use_indexes_with_ten_thousand_profiles(db: PgPool) {
    let now = Now::new();
    let mut app = App::test(db.clone()).await;
    // Connections tell for certain what they did only when they close.
    let setup = pool(&db);
    app.db = setup.clone();
    for statement in [
        "INSERT INTO accounts OVERRIDING SYSTEM VALUE SELECT n + 1000000 FROM generate_series(0, 9999) n",
        "INSERT INTO credentials SELECT 'installation', sha256(int8send(id)), id FROM accounts",
        "INSERT INTO profiles SELECT id, '', 0, true, now() - (id % 300) * interval '1 day', 1 FROM accounts",
        "INSERT INTO contacts (viewer, handle, person, seen_at, avatar, key)
         SELECT p.id, int4send(n) || int8send(p.id), 1000000 + (p.id + n) % 10000,
             now() - n * interval '1 day', 0, 1
         FROM profiles p, generate_series(1, 20) n",
        "INSERT INTO chats (low, high, total, open)
         SELECT id, id + n, 5, true FROM profiles, generate_series(1, 3) n WHERE id + n < 1010000",
        "INSERT INTO messages SELECT id, n, low, '', 1 FROM chats, generate_series(1, 5) n",
        "INSERT INTO blocks (owner, handle, person, avatar, key)
         SELECT id, int8send(n), 1000000 + (id + 100 * n) % 10000, 0, 1
         FROM accounts, generate_series(1, 3) n",
        "INSERT INTO reports (reporter, person, reason, created_at, closed_at, name, key)
         SELECT id, id + 1, 'spam', now(), now() - (id % 80) * interval '1 day', '', 1 FROM accounts",
        "INSERT INTO closed (viewer, chat, handle, person, closed_at, open, avatar, name, messages, key)
         SELECT id, 9000000 + id, int8send(id), id + 1, now() - (id % 160) * interval '1 hour',
             true, 0, '', '', 1 FROM accounts",
    ] {
        sqlx::query(statement).execute(&setup).await.unwrap();
    }
    app.limit = 20_000;
    for (key, title) in [(A, "One"), (B, "Two"), (C, "Three")] {
        join(&app, key, &update(title, "A"), now).await;
    }
    sqlx::query("VACUUM ANALYZE").execute(&setup).await.unwrap();
    setup.close().await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    app.db = pool(&db);
    let mut one = db.acquire().await.unwrap();
    sqlx::query("SELECT pg_stat_reset()")
        .execute(&mut *one)
        .await
        .unwrap();
    let start = Instant::now();
    for round in 0..8 {
        let now = now + Duration::from_secs(round * 40);
        for key in [A, B, C, A] {
            let mut song = update("Song", "A");
            song.avatar = (round % 4) as u8;
            ok(app.store(&key, &song, now).await);
            look(&app, key, here(), now).await;
            ok(app.read(&key, now).await);
        }
        let (b, a, c) = (
            look(&app, A, None, now).await.people[0].person.clone(),
            look(&app, B, None, now).await.people[0].person.clone(),
            look(&app, C, None, now).await.people[0].person.clone(),
        );
        for (key, handle) in [(A, &b), (B, &a), (C, &c)] {
            code(app.write(&key, handle, "Ciao", &random(), now).await);
            code(app.ignore(&key, handle, now).await);
        }
        assert_eq!(ok(app.report(&A, &b, Reason::Spam, now).await).1, Ok(()));
        ok(app.unblock(&A, &b, now).await);
        ok(app.block(&A, &b, now).await);
        ok(app.unblock(&A, &b, now).await);
    }
    println!("{:?}", start.elapsed());
    ok(sweep(&app, now).await);
    ok(app.delete(&A).await);
    app.db.close().await;
    let mut scans = HashMap::new();
    for _ in 0..50 {
        sqlx::query("SELECT pg_stat_clear_snapshot()")
            .execute(&mut *one)
            .await
            .unwrap();
        let rows = sqlx::query("SELECT relname::text, seq_scan, idx_scan FROM pg_stat_user_tables")
            .fetch_all(&mut *one)
            .await
            .unwrap();
        scans = rows
            .iter()
            .map(|r| {
                (
                    r.get::<String, _>(0),
                    (r.get::<i64, _>(1), r.get::<Option<i64>, _>(2)),
                )
            })
            .collect();
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    for table in &TABLES[1..] {
        let (sequential, indexed) = scans[*table];
        assert_eq!(sequential, 0, "{table}: {scans:?}");
        assert!(indexed > Some(0), "{table}: {scans:?}");
    }
}

/// A phone with its own credential, over the real API.
pub async fn call(app: &Router, key: &str, method: &str, path: &str, body: Value) -> (u16, Value) {
    call_with(app, key, method, path, body, false).await
}

async fn call_with(
    app: &Router,
    key: &str,
    method: &str,
    path: &str,
    body: Value,
    partial: bool,
) -> (u16, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("Host", "localhost")
        .header("Content-Type", "application/json");
    if partial {
        request = request.header("Vybe-Partial", "1");
    }
    if !key.is_empty() {
        request = request.header("Authorization", format!("Bearer {}", key.repeat(64)));
    }
    let request = request.body(Body::from(body.to_string())).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    if status == 200 {
        assert_eq!(response.headers()["cache-control"], "no-store");
    }
    let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

pub async fn register(app: &Router, key: &str) {
    let body = json!({"name":"Echo","avatar":1,"adult":true});
    assert_eq!(call(app, key, "POST", "/api/me", body).await.0, 204);
}

// Phones a, b and c together: how each one refers to the others, by avatar.
async fn handles(app: &Router) -> HashMap<(usize, u64), Value> {
    let place = json!({"place":{"lat":LAT,"lon":LON}});
    for (avatar, key) in ["a", "b", "c"].iter().enumerate() {
        register(app, key).await;
        let body = json!({"name":"Echo","avatar":avatar,"adult":true,"sharing":true,
            "song":{"title":"One","artist":"A"}});
        let (status, _) = call(app, key, "PUT", "/api/me/playback", body).await;
        assert_eq!(status, 204);
        call(app, key, "POST", "/api/me/nearby", place.clone()).await;
    }
    let mut handles = HashMap::new();
    for (viewer, key) in ["a", "b", "c"].iter().enumerate() {
        let (status, body) = call(app, key, "POST", "/api/me/nearby", place.clone()).await;
        assert_eq!(status, 200);
        for p in body["people"].as_array().unwrap() {
            handles.insert((viewer, p["avatar"].as_u64().unwrap()), p["person"].clone());
        }
    }
    assert_eq!(handles.len(), 6);
    handles
}

#[sqlx::test]
async fn handles_are_random_and_differ_for_every_pair(db: PgPool) {
    let app = crate::router(App::test(db.clone()).await, true);
    let first = handles(&app).await;
    assert_eq!(first, handles(&app).await, "stable while they meet");
    let mut all: Vec<_> = first.values().cloned().collect();
    // What a calls b means nothing to c, exactly like an invented handle.
    let b = first[&(0, 1)].as_str().unwrap();
    for action in ["note", "ignore", "block", "unblock", "report"] {
        let body = match action {
            "note" => json!({"text":"Ciao","code":"0".repeat(32)}),
            "report" => json!({"reason":"spam"}),
            _ => json!({}),
        };
        for handle in [b, "0123456789abcdef0123456789abcdef", "1", "è"] {
            let handle = handle.replace('è', "%C3%A8");
            let path = format!("/api/people/{handle}/{action}");
            let answer = call(&app, "c", "POST", &path, body.clone()).await;
            assert_eq!(answer, (404, Value::Null), "{path}");
        }
    }
    let path = format!("/api/people/{b}/block");
    assert_eq!(call(&app, "a", "POST", &path, json!({})).await.0, 204);
    // Everybody deletes their profile and starts over: nothing is used again.
    for key in ["a", "b", "c"] {
        assert_eq!(
            call(&app, key, "DELETE", "/api/me", Value::Null).await.0,
            204
        );
    }
    all.extend(handles(&app).await.into_values());
    let texts: Vec<_> = all.iter().filter_map(Value::as_str).collect();
    assert_eq!(texts.len(), 12, "not strings: {all:?}");
    for (i, text) in texts.iter().enumerate() {
        assert!(text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(!texts[..i].contains(text), "reused: {text}");
    }
}

#[sqlx::test]
async fn invalid_places_are_rejected(db: PgPool) {
    let app = crate::router(App::test(db).await, true);
    register(&app, "a").await;
    for place in [
        json!({"lat":90.1,"lon":0}),
        json!({"lat":0,"lon":-180.1}),
        json!({"lat":0}),
        json!({"lat":0,"lon":0,"cell":1}),
    ] {
        let body = json!({"place":place});
        let answer = call(&app, "a", "POST", "/api/me/nearby", body).await;
        assert_eq!(answer.0, 400);
    }
}

#[sqlx::test]
async fn an_appearance_without_a_song_keeps_the_last_one(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    let (a, b) = (id(&app, A).await, id(&app, B).await);
    let mut tx = db.begin().await.unwrap();
    let wrote = Appearance {
        person: b,
        avatar: 3,
        song: None,
    };
    let handles = ok(contacts::meet(&mut tx, &app.keys, a, vec![wrote], now).await);
    tx.commit().await.unwrap();
    assert_eq!(handles[0], who(&app, A, B).await);
    ok(app.block(&A, &handles[0], now).await);
    let blocked = &look(&app, A, None, now).await.blocked.unwrap()[0];
    assert_eq!(blocked.song.as_ref().unwrap().title, "Two");
    assert_eq!(blocked.avatar, 3);
}

// Twenty people who wrote to phone A, each with as many long messages as are kept.
async fn twenty_full_chats(db: &PgPool, now: Now) -> App {
    let app = App::test(db.clone()).await;
    join(&app, A, &update("One", "A"), now).await;
    look(&app, A, here(), now).await;
    let text = "Una frase lunga come tante, per riempire la chat. ".repeat(2);
    for n in 2..22 {
        join(&app, [n; 32], &update("Two", "B"), now).await;
        look(&app, [n; 32], here(), now).await;
        for message in 0..MESSAGES {
            let (from, to) = if message % 2 == 0 {
                ([n; 32], A)
            } else {
                (A, [n; 32])
            };
            assert_eq!(write(&app, from, to, text.trim(), now).await, 204);
        }
    }
    app
}

async fn since(app: &App, key: Hash, version: &str, now: Now) -> Around {
    let since = Since {
        code: version,
        partial: true,
    };
    ok(app.around(&key, None, Some(since), now).await)
}

// The first apps: they name a version, but want both lists every time.
async fn since_before(app: &App, key: Hash, version: &str, now: Now) -> Around {
    let since = Since {
        code: version,
        partial: false,
    };
    ok(app.around(&key, None, Some(since), now).await)
}

#[sqlx::test]
async fn nothing_new_costs_almost_nothing(db: PgPool) {
    let now = Now::new();
    let app = twenty_full_chats(&db, now).await;
    // Everybody else is silent: only the chats are weighed.
    let later = now + minutes(5);
    let first = look(&app, A, None, later).await;
    assert_eq!(first.chats.len(), 20);
    assert!(first.chats.iter().all(|c| c.messages.len() == 50));
    // Every answer used to be like this one, without the two new fields.
    let mut old = json!(first);
    old.as_object_mut().unwrap().remove("version");
    old.as_object_mut().unwrap().remove("order");
    let before = old.to_string().len();
    let next = since(&app, A, &first.version, later).await;
    assert!(next.chats.is_empty() && next.order.is_none());
    assert_eq!(next.version, first.version);
    let after = json!(next).to_string().len();
    println!("20 chat piene, nessuna novità: {before} byte prima, {after} dopo");
    assert!(before > 100_000 && after < 200, "{before} {after}");
    // One new message sends one chat.
    assert_eq!(write(&app, B, A, "Novità", later).await, 204);
    let next = since(&app, A, &first.version, later).await;
    assert_eq!(next.chats.len(), 1);
    assert_eq!(next.chats[0].messages.last().unwrap().text, "Novità");
    assert_eq!(next.order.unwrap().len(), 20);
}

#[sqlx::test]
async fn two_hundred_blocks_travel_once(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A")], now).await;
    let a = id(&app, A).await;
    let mut tx = db.begin().await.unwrap();
    for n in 0..blocks::PER_PERSON {
        let block = Block {
            owner: a,
            handle: random().to_vec(),
            person: a,
            avatar: 1,
            name: Some(format!("Pseudonimo {n}")),
            song: update("Centro di gravità permanente", "Franco Battiato").song,
        };
        assert_eq!(ok(blocks::add(&mut tx, &app.keys, block).await), Ok(()));
    }
    tx.commit().await.unwrap();
    let first = look(&app, A, None, now).await;
    assert_eq!(first.blocked.as_ref().unwrap().len(), 200);
    // An app that does not say it understands keeps getting all of them.
    let old = since_before(&app, A, &first.version, now).await;
    assert_eq!((&old.version, &old.order), (&first.version, &None));
    assert_eq!(json!(old.blocked), json!(first.blocked));
    assert_eq!(json!(old.closed), json!([]));
    let before = json!(old).to_string().len();
    let next = since(&app, A, &first.version, now).await;
    assert_eq!(next.version, first.version);
    assert!(next.blocked.is_none() && next.closed.is_none());
    let after = json!(next).to_string().len();
    println!("200 blocchi, nessuna novità: {before} byte prima, {after} dopo");
    assert!(before > 25_000 && after < 200, "{before} {after}");
    // Lifting one sends the others, and nothing else.
    let gone = &first.blocked.as_ref().unwrap()[0].person;
    ok(app.unblock(&A, gone, now).await);
    let next = since(&app, A, &first.version, now).await;
    assert_ne!(next.version, first.version);
    assert_eq!(next.blocked.unwrap().len(), 199);
    assert!(next.order.is_none() && next.closed.is_none());
}

#[sqlx::test]
async fn unchanged_lists_survive_lost_answers_and_restarts(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    assert_eq!(write(&app, B, A, "Ciao", now).await, 204);
    let first = look(&app, A, None, now).await;
    let b = who(&app, A, B).await;
    ok(app.block(&A, &b, now).await);
    // However many answers are lost, both lists come again until one arrives.
    for _ in 0..3 {
        let lost = since(&app, A, &first.version, now).await;
        assert_eq!(lost.blocked.unwrap().len(), 1);
        assert_eq!(lost.closed.unwrap().len(), 1);
    }
    let second = since(&app, A, &first.version, now).await;
    let next = since(&app, A, &second.version, now).await;
    assert!(next.blocked.is_none() && next.closed.is_none());
    // A change undone while its answer was lost: what the phone has is right again.
    ok(app.unblock(&A, &b, now).await);
    let lost = since(&app, A, &second.version, now).await;
    assert!(lost.blocked.unwrap().is_empty());
    ok(app.block(&A, &b, now).await);
    let next = since(&app, A, &second.version, now).await;
    assert!(next.blocked.is_none_or(|list| list.len() == 1));
    // Another server remembers no version.
    let app = App::new(db.clone(), (*app.keys).clone(), 10_000);
    let back = since(&app, A, &next.version, now).await;
    assert_eq!(back.blocked.unwrap().len(), 1);
    assert_eq!(back.closed.unwrap().len(), 1);
    let next = since(&app, A, &back.version, now).await;
    assert!(next.blocked.is_none() && next.closed.is_none());
}

#[sqlx::test]
async fn a_closed_conversation_that_expires_leaves_the_phone(db: PgPool) {
    let now = Now::new();
    let (app, _) = ended(&db, false, true, now).await;
    let first = look(&app, B, None, now).await;
    assert_eq!(first.closed.unwrap().len(), 1);
    let last = now + minutes(7 * 24 * 60 - 1);
    let next = since(&app, B, &first.version, last).await;
    assert!(next.closed.is_none());
    // Whether or not the cleanup came by.
    let late = now + days(7) + minutes(1);
    let next = since(&app, B, &first.version, late).await;
    assert!(next.closed.unwrap().is_empty() && next.blocked.is_none());
    ok(sweep(&app, late).await);
    let after = since(&app, B, &next.version, late).await;
    assert!(after.closed.is_none());
}

#[sqlx::test]
async fn only_an_app_that_asks_gets_null_lists(db: PgPool) {
    let app = crate::router(App::test(db).await, false);
    register(&app, "a").await;
    let path = "/api/me/nearby";
    let (_, first) = call(&app, "a", "POST", path, json!({"place":null})).await;
    let again = json!({"place":null,"since":first["version"]});
    let (_, old) = call(&app, "a", "POST", path, again.clone()).await;
    assert_eq!((&old["blocked"], &old["closed"]), (&json!([]), &json!([])));
    let (_, new) = call_with(&app, "a", "POST", path, again, true).await;
    assert_eq!(
        (&new["blocked"], &new["closed"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(new["version"], first["version"]);
    // Without a version there is nothing to compare with.
    let (_, new) = call_with(&app, "a", "POST", path, json!({"place":null}), true).await;
    assert_eq!((&new["blocked"], &new["closed"]), (&json!([]), &json!([])));
}

// What the app does with an answer: see Net.merge. The two lists are kept under their name.
fn merge(mine: &mut HashMap<String, Value>, version: &mut String, answer: Around) {
    *version = answer.version;
    let kept = ["blocked", "closed"].map(|list| (list, mine.remove(list)));
    let sent = [
        answer.blocked.map(|l| json!(l)),
        answer.closed.map(|l| json!(l)),
    ];
    for chat in &answer.chats {
        mine.insert(chat.person.clone(), json!(chat));
    }
    if let Some(order) = answer.order {
        mine.retain(|person, _| order.contains(person));
        assert_eq!(mine.len(), order.len(), "a chat the phone never got");
    }
    for ((list, kept), sent) in kept.into_iter().zip(sent) {
        let now = sent.or(kept).expect("a list the phone never got");
        mine.insert(list.into(), now);
    }
}

#[sqlx::test]
async fn updates_survive_lost_answers_and_restarts(db: PgPool) {
    let now = Now::new();
    let songs = [("One", "A"), ("Two", "B"), ("Three", "C"), ("Four", "D")];
    let mut app = crowd(&db, &songs, now).await;
    let four = [4; 32];
    let (mut mine, mut version) = (HashMap::new(), String::new());
    let mut random = 7_u32;
    let mut next = |limit: u32| {
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (random >> 16) % limit
    };
    let (mut lost, mut partial) = (0, 0);
    for round in 0..400 {
        let other = [B, C, four][next(3) as usize];
        let handle = who(&app, A, other).await;
        match next(12) {
            0..=3 => drop(write(&app, other, A, &round.to_string(), now).await),
            4 | 5 => drop(write(&app, A, other, &round.to_string(), now).await),
            6 => {
                // The chat goes, and later another one starts from zero.
                code(app.block(&A, &handle, now).await);
                if round % 2 == 0 {
                    code(app.unblock(&A, &handle, now).await);
                }
            }
            7 => {
                let mut renamed = update("Two", "B");
                renamed.name = format!("Nome {round}");
                ok(app.store(&other, &renamed, now).await);
            }
            8 => drop(app.ignore(&A, &handle, now).await),
            9 if round % 3 == 0 => {
                app = App::new(db.clone(), (*app.keys).clone(), 10_000);
                for key in [A, B, C, four] {
                    ok(app.store(&key, &update("Back", "A"), now).await);
                    look(&app, key, here(), now).await;
                }
            }
            _ => {}
        }
        let answer = since(&app, A, &version, now).await;
        if next(3) == 0 {
            lost += 1;
            continue;
        }
        let whole = answer.order.as_ref().map(Vec::len);
        partial += i32::from(whole.is_some_and(|all| answer.chats.len() < all));
        merge(&mut mine, &mut version, answer);
        // From another server, whose memory knows nothing of this phone.
        let fresh = App::new(db.clone(), (*app.keys).clone(), 10_000);
        let all = look(&fresh, A, None, now).await;
        let lists = [
            ("blocked", json!(all.blocked)),
            ("closed", json!(all.closed)),
        ];
        let all: HashMap<_, _> = all
            .chats
            .iter()
            .map(|c| (c.person.clone(), json!(c)))
            .chain(lists.map(|(name, list)| (name.into(), list)))
            .collect();
        assert_eq!(mine, all, "round {round}");
    }
    assert!(lost > 30 && partial > 20, "{lost} {partial}");
}

#[sqlx::test]
async fn a_message_sent_again_is_written_once(db: PgPool) {
    let now = Now::new();
    let mut app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    app.db = pool(&db);
    let (b, a) = (who(&app, A, B).await, who(&app, B, A).await);
    let (first, second) = (random(), random());
    // The first note too, although a second one would be refused.
    for _ in 0..3 {
        ok(app.write(&A, &b, "Ciao", &first, now).await);
    }
    assert_eq!(code(app.write(&A, &b, "Ciao", &second, now).await), 409);
    // Everybody has their own codes.
    ok(app.write(&B, &a, "Eccomi", &first, now).await);
    let tasks: Vec<_> = (0..20)
        .map(|_| {
            let (app, b, second) = (app.twin(), b.clone(), second.clone());
            tokio::spawn(async move { code(app.write(&A, &b, "Bello", &second, now).await) })
        })
        .collect();
    for task in tasks {
        assert_eq!(task.await.unwrap(), 204);
    }
    // A new code is a new message, even with the same words.
    ok(app.write(&A, &b, "Bello", &random(), now).await);
    let chat = &chats(&app, B, now).await[0];
    let texts: Vec<_> = chat.messages.iter().map(|m| &*m.text).collect();
    assert_eq!(texts, ["Ciao", "Eccomi", "Bello", "Bello"]);
    assert_eq!(chat.total, 4);
}

#[sqlx::test]
async fn a_message_needs_a_valid_code(db: PgPool) {
    let app = crate::router(App::test(db).await, false);
    let b = handles(&app).await[&(0, 1)].as_str().unwrap().to_string();
    let path = format!("/api/people/{b}/note");
    for bad in [
        json!({"text":"Ciao"}),
        json!({"text":"Ciao","code":""}),
        json!({"text":"Ciao","code":"0".repeat(30)}),
        json!({"text":"Ciao","code":"G".repeat(32)}),
    ] {
        assert_eq!(call(&app, "a", "POST", &path, bad).await.0, 400);
    }
}

#[sqlx::test]
async fn the_page_and_its_list_need_the_demo(db: PgPool) {
    let app = App::test(db).await;
    for (demo, status) in [(false, 404), (true, 200)] {
        let router = crate::router(app.clone(), demo);
        for path in ["/", "/api/live", "/app.js", "/style.css"] {
            let answer = call(&router, "", "GET", path, Value::Null).await;
            assert_eq!(answer.0, status, "{path}");
        }
    }
}

#[sqlx::test]
async fn somebody_excluded_disappears_and_can_only_delete(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    assert_eq!(write(&app, A, B, "Ciao", now).await, 204);
    assert_eq!(write(&app, B, A, "Eccomi", now).await, 204);
    let (b, a) = (who(&app, A, B).await, who(&app, B, A).await);
    let person = id(&app, B).await;
    let before = look(&app, A, None, now).await;
    assert_eq!((before.people.len(), before.chats.len()), (1, 1));
    // As a command does: only the database, from another connection.
    let mut one = db.acquire().await.unwrap();
    assert_eq!(
        ok(profile::exclude(&mut one, person, true).await),
        Some(true)
    );
    assert_eq!(
        ok(profile::exclude(&mut one, person, true).await),
        Some(false)
    );
    assert_eq!(ok(profile::exclude(&mut one, 999, true).await), None);
    // At once, before the memory knows.
    let after = since(&app, A, &before.version, now).await;
    assert!(after.people.is_empty());
    assert_eq!(after.order, Some(vec![]));
    assert_eq!(write(&app, A, B, "Ci sei?", now).await, 404);
    ok(profile::drop_excluded(&app).await);
    assert!(!app.table.lock().unwrap().listeners.contains_key(&person));
    let profile = Profile {
        name: "Echo".into(),
        avatar: 1,
        adult: true,
    };
    for answer in [
        code(app.register(&B, &profile, now).await),
        code(app.store(&B, &update("Two", "B"), now).await),
        code(app.read(&B, now).await),
        code(app.around(&B, here(), None, now).await),
        code(app.write(&B, &a, "Ehi", &random(), now).await),
        code(app.ignore(&B, &a, now).await),
        code(app.block(&B, &a, now).await),
        code(app.unblock(&B, &a, now).await),
        code(app.report(&B, &a, Reason::Spam, now).await),
    ] {
        assert_eq!(answer, 403);
    }
    // Readmitted, everything is back.
    assert_eq!(
        ok(profile::exclude(&mut one, person, false).await),
        Some(true)
    );
    ok(app.store(&B, &update("Two", "B"), now).await);
    look(&app, B, here(), now).await;
    let back = since(&app, A, &after.version, now).await;
    assert_eq!((back.people.len(), back.chats.len()), (1, 1));
    assert_eq!(back.chats[0].person, b);
}

#[sqlx::test]
async fn an_exclusion_outlives_the_profile_with_only_the_hash(db: PgPool) {
    let now = Now::new();
    let app = crowd(&db, &[("One", "A"), ("Two", "B")], now).await;
    let person = id(&app, B).await;
    let mut one = db.acquire().await.unwrap();
    ok(profile::exclude(&mut one, person, true).await);
    ok(app.delete(&B).await);
    assert_eq!(code(app.delete(&B).await), 404);
    for (table, rows) in [
        ("accounts", 2),
        ("credentials", 2),
        ("profiles", 1),
        ("contacts", 0),
    ] {
        assert_eq!(count(&db, table).await, rows, "{table}");
    }
    assert_eq!(ok(profile::all_excluded(&mut one).await), [(person, false)]);
    let profile = Profile {
        name: "Nova".into(),
        avatar: 2,
        adult: true,
    };
    // The same credential, even years later.
    ok(sweep(&app, now + days(800)).await);
    assert_eq!(code(app.register(&B, &profile, now).await), 403);
    assert_eq!(count(&db, "profiles").await, 0);
    // Readmitted without a profile: nothing left to remember.
    ok(profile::exclude(&mut one, person, false).await);
    assert_eq!(count(&db, "accounts").await, 0);
    assert!(!dump(&db).await.contains(&hex(&B)));
    ok(app.register(&B, &profile, now).await);
}
