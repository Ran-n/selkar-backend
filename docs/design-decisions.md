<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:57.299075
+ Revised: 	2026/12/24 12:21:57.299075
-->

# Design decisions

[README](../README.md) · [API](api.md) · [Development guide](development.md) · **Design decisions**

## Layers are crates

`app` depends on everything; `api` on `model` and `api/shared`; `platform` on `model`; `model` only on `model`. The
compiler and a test enforce it. The Rust Book suggests starting with modules and splitting later; this project starts
split, because boundaries that aren't enforced erode.

`platform/database` depends on `model`, not the other way round: it implements the model's traits, so no rule ever
sees SQL.

## PostgreSQL everywhere (2026-12-24)

Development and tests use PostgreSQL too, not SQLite. One set of queries, and what passes here works on the server.

## The app copies the contract

The two repositories share no crate. `contract/` holds each route's exact answer; the backend's tests compare against
it, and the app tests against a copy. A shared crate would tie the releases of both together.

## The web app shares the server's origin

The site passes `/api` on to this server. The sign-in cookie can then be `SameSite=Strict`, and no cross-origin rules
are needed.
