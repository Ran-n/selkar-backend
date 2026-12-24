<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:57.299075
+ Revised: 	2026/12/24 14:17:58.827835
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

## Emails are ASCII and lower case

One address is one account however it is typed, and no two addresses look the same. Mail domains with other letters
have an ASCII form.

## Passwords

Argon2id with OWASP's minimum, one at a time, because the server is small. An unknown email takes as long as a wrong
password and gets the same answer.

## Limits on tries count by email and address together

Counting wrong passwords by email alone would let a stranger lock anyone out; by address alone, many computers could
share the guessing. So ten wrong passwords stop that address for that email, and a much higher limit covers the email
from everywhere. A limit per address also covers new accounts, because hashing passwords is the most expensive thing the
server does. A try is counted before the password is checked, so tries sent together can't slip past. Counts are in memory.

The address is Cloudflare's `CF-Connecting-IP` header, so the server must only be reachable through the tunnel: anyone
who reaches it directly can write that header themselves.

## Session tokens

32 random bytes, of which only the BLAKE3 hash is stored. They are random, so they need no slow hash. The web keeps its
token in a cookie that scripts can't read. The cookie is sent again with every answer, because a browser counts its 30
days from when it was set and the server counts them from the last use.

## Preorders close when somebody looks

Before each read or change, one statement closes the open preorders whose deadline has passed, dated at the deadline. No
one can see or use a preorder that is open past its time, and nothing depends on a timer having run.

## The expected day can change until the units arrive

A delay after ordering is what buyers most want to know. The price and the deadline are settled once a preorder opens,
because people sign up on those terms.

## An approved shop stays approved when it is edited

Otherwise fixing a typo would hide it. An admin can suspend it.
