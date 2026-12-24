/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:53.696706
+ Revised: 	2026/12/24 12:21:53.696706
*/

//! Starting and stopping: what goes wrong is told, and a stop ends the server.

use std::process::{Command, Output};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::routing::get;
use selkar_backend::config::Config;
use selkar_backend::server;
use sqlx::PgPool;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

#[sqlx::test(migrations = false)]
async fn serving_answers_on_a_socket_until_stopped(pool: PgPool) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let router = server::router(selkar_backend::state(pool.into()));
    let stop_asked = async move { stopped.await.unwrap() };
    let serving = tokio::spawn(server::serve(listener, router, stop_asked, server::GRACE));

    let mut socket = TcpStream::connect(address).await.unwrap();
    let request = b"GET /api/v1/health HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n";
    socket.write_all(request).await.unwrap();
    let mut answer = String::new();
    socket.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");

    stop.send(()).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(5), serving).await;
    ended.expect("the server stops").unwrap().unwrap();
}

#[tokio::test]
async fn serving_does_not_start_without_a_usable_database() {
    for (url, reason) in [
        ("nonsense", "database URL"),
        ("postgres://127.0.0.1:1/x", "migrations failed"),
    ] {
        let variable = |name: &str| (name == "SELKAR_DATABASE_URL").then(|| url.to_owned());
        let config = Config::read(variable).unwrap();
        let error = selkar_backend::run(config, std::future::pending()).await.unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[sqlx::test(migrations = false)]
async fn serving_migrates_first_and_ends_cleanly(pool: PgPool) {
    let options = pool.connect_options();
    let name = options.get_database().unwrap();
    let server = std::env::var("DATABASE_URL").unwrap();
    let url = format!("{}/{name}", server.rsplit_once('/').unwrap().0);
    let config = Config::read(|variable| match variable {
        "SELKAR_DATABASE_URL" => Some(url.clone()),
        "SELKAR_LISTEN" => Some("127.0.0.1:0".into()),
        _ => None,
    });
    selkar_backend::run(config.unwrap(), std::future::ready(()))
        .await
        .unwrap();
    let applied: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(applied >= 1);
}

fn program(arguments: &[&str], variables: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_selkar-backend"));
    command
        .args(arguments)
        .envs(variables.iter().copied())
        .output()
        .unwrap()
}

#[test]
fn the_program_tells_its_version() {
    let output = program(&["--version"], &[]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text.trim(), concat!("selkar-backend ", env!("CARGO_PKG_VERSION")));
}

#[test]
fn the_program_fails_with_the_reason() {
    let nowhere = ("SELKAR_DATABASE_URL", "postgres://127.0.0.1:1/x");
    let cases = [
        (vec![("SELKAR_LISTEN", "here")], "SELKAR_LISTEN"),
        (vec![("LOG_LEVEL", "a=b=c")], "LOG_LEVEL"),
        (vec![nowhere], "migrations failed"),
    ];
    for (variables, reason) in cases {
        let output = program(&[], &variables);
        assert!(!output.status.success());
        let told = String::from_utf8(output.stderr).unwrap();
        assert!(told.contains(reason), "{told}");
    }
}

#[tokio::test]
async fn serving_cuts_a_request_that_outlasts_the_grace_period() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let arrived = Arc::new(Notify::new());
    let told = arrived.clone();
    let stuck = move || async move {
        told.notify_one();
        std::future::pending::<()>().await;
    };
    let router = Router::new().route("/", get(stuck));
    let stop = async move { arrived.notified().await };
    let serving = tokio::spawn(server::serve(listener, router, stop, Duration::from_millis(50)));
    let mut socket = TcpStream::connect(address).await.unwrap();
    socket.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").await.unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(5), serving).await;
    ended.expect("the server stops").unwrap().unwrap();
}
