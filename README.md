<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:46.055454
+ Revised: 	2026/12/24 17:55:59.351625
-->

# Selkar backend

The server behind Selkar, where vendors publish preorders, buyers sign up for them, and both follow each one until it
arrives. The app is in [selkar-frontend](https://github.com/Ran-n/selkar-frontend).

> [!NOTE]
> It works, but nothing is released yet.

## Run from source

You need [Rust](https://rustup.rs) and PostgreSQL 17 with a database for Selkar.

```sh
git clone https://github.com/Ran-n/selkar-backend.git
cd selkar-backend
SELKAR_DATABASE_URL=postgres://localhost/selkar_dev cargo run -p selkar-backend
```

It listens on `127.0.0.1:8000`; <http://127.0.0.1:8000/api/v1/health> answers `{"status":"ok"}`.

## Technical details

| Document | What's in it |
| --- | --- |
| [API](docs/api.md) | Every route, its answers and its errors |
| [Development guide](docs/development.md) | Settings, tests, layout |
| [Deployment](docs/deployment.md) | Releases, setting up a server, backups, public names |
| [Design decisions](docs/design-decisions.md) | Why it is built this way |
| [Changelog](CHANGELOG.md) | What changed |

## License

[PayBack License (PBL) v2.1](LICENSE): free for personal and non-commercial use; commercial use shares its revenue.
Contributions are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md) and [CONTRIBUTORS](CONTRIBUTORS).
