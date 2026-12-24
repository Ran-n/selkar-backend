<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:57.801690
+ Revised: 	2026/12/24 17:56:02.668002
-->

# Development guide

[README](../README.md) · [API](api.md) · **Development guide** · [Deployment](deployment.md) · [Design decisions](design-decisions.md)

## Get it

| Forge | HTTPS | SSH |
| --- | --- | --- |
| GitHub | `https://github.com/Ran-n/selkar-backend.git` | `git@github.com:Ran-n/selkar-backend.git` |
| GitLab | `https://gitlab.com/Ran-n/selkar-backend.git` | `git@gitlab.com:Ran-n/selkar-backend.git` |

## Settings

Environment variables, listed with examples in `.env.example`.

| Variable | Default | What it is |
| --- | --- | --- |
| `SELKAR_DATABASE_URL` | `postgres://localhost/selkar_dev` | The PostgreSQL database. The migrations run at start-up |
| `SELKAR_LISTEN` | `127.0.0.1:8000` | Address and port |
| `SELKAR_FIREBASE_CREDENTIALS` | | The path of a Firebase service account file. Without it nothing is pushed to phones |
| `SELKAR_SITE_DIR` | | The folder of the built web app, served beside the API. Without it only the API answers |
| `LOG_LEVEL` | `info` | A `tracing` filter, such as `debug` or `selkar_backend=debug` |

## Pushes to phones

They go through Firebase Cloud Messaging, which is free. In the [Firebase console](https://console.firebase.google.com),
make a project, then under **Project settings → Service accounts** press **Generate new private key**. Keep the file
outside the repository, readable only by the server, and give its path in `SELKAR_FIREBASE_CREDENTIALS`. Whoever has the
file can push to every phone.

Without it the server says so once at start-up, and everything else works.

## Test

The tests need a PostgreSQL server where databases may be created; each test makes its own and drops it. A throwaway
one:

```sh
initdb -D /tmp/selkar-pg -U postgres -A trust
pg_ctl -D /tmp/selkar-pg -o "-p 55432 -c listen_addresses=127.0.0.1" -l /tmp/selkar-pg.log start
export SELKAR_TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/postgres
bash packaging/ci.sh
pg_ctl -D /tmp/selkar-pg stop
```

`packaging/ci.sh` runs every check: format and Clippy, the tests with a line-coverage gate, and `cargo audit`. Run it
before every push to `main`. GitHub runs it for pull requests, or by hand with `gh workflow run ci.yml --ref <branch>`.

For `cargo test` alone, set `DATABASE_URL` to the same address: sqlx's test macro reads that name.

## Migrations

A migration that has been released never changes again, not even its header or a comment: sqlx keeps each file's checksum
and refuses to start when one differs. Correct a mistake with a new migration, and don't run `metadata -m` on old ones.

## Layout

```
selkar-backend/
├── crates/
│   ├── app/selkar-backend      settings, logging, wiring, serving
│   ├── model/accounts          accounts, passwords, sessions
│   ├── model/vendors           shops and their approval
│   ├── model/preorders         terms, statuses, and what can change when
│   ├── model/reservations      sign-ups, and how the units are shared out
│   ├── model/notifications     what people are told, and when a push is tried again
│   ├── model/health            what "working" means
│   ├── api/shared              the state and the error answers every route uses
│   ├── api/accounts            signing up, in and out; the admins' account search
│   ├── api/vendors             shops, for owners and admins
│   ├── api/preorders           preorders, for vendors and for everyone
│   ├── api/reservations        sign-ups, for buyers and for the vendor
│   ├── api/notifications       the list, the phone, and the kinds not to push
│   ├── api/health              GET /api/v1/health
│   ├── api/site                the built web app, on the same address
│   ├── platform/passwords      Argon2id and random tokens
│   ├── platform/push           Firebase Cloud Messaging
│   └── platform/database       PostgreSQL behind the model's traits
├── migrations/                 the schema, as numbered SQL
├── contract/                   the exact answer of each route, copied by the app
├── docs/
└── packaging/                  ci.sh, and what a server runs and is deployed with
```

`crates/app/selkar-backend/tests/it/boundaries.rs` fails when a crate depends the wrong way.
