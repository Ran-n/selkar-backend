<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:57.801690
+ Revised: 	2026/12/24 14:36:04.813238
-->

# Development guide

[README](../README.md) · [API](api.md) · **Development guide** · [Design decisions](design-decisions.md)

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
| `LOG_LEVEL` | `info` | A `tracing` filter, such as `debug` or `selkar_backend=debug` |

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
│   ├── model/health            what "working" means
│   ├── api/shared              the state and the error answers every route uses
│   ├── api/accounts            signing up, in and out; the admins' account search
│   ├── api/vendors             shops, for owners and admins
│   ├── api/preorders           preorders, for vendors and for everyone
│   ├── api/reservations        sign-ups, for buyers and for the vendor
│   ├── api/health              GET /api/v1/health
│   ├── platform/passwords      Argon2id and random tokens
│   └── platform/database       PostgreSQL behind the model's traits
├── migrations/                 the schema, as numbered SQL
├── contract/                   the exact answer of each route, copied by the app
├── docs/
└── packaging/ci.sh             every check
```

`crates/app/selkar-backend/tests/it/boundaries.rs` fails when a crate depends the wrong way.
