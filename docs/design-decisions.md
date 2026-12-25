<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:57.299075
+ Revised: 	2026/12/25 17:55:33.469875
-->

# Design decisions

[README](../README.md) · [API](api.md) · [Development guide](development.md) · [Deployment](deployment.md) · **Design decisions**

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

Before each read or change, the open preorders whose deadline has passed are closed, dated at the deadline. No one can
see or use a preorder that is open past its time, and nothing depends on a timer having run. The worker closes them too,
so the vendor hears of it when nobody looks.

## A notification is part of the change

It is written in the same transaction, so a change that fails tells nobody, and one that succeeds never forgets to. The
pushes wait in a table of their own: a phone that can't be reached never delays or undoes a change, and a restart loses
none.

## One worker, inside the server

A queue service would be one more thing to run for a few pushes a day. Two servers can run at once, as during an update:
each push is taken by one of them. The worker sleeps until the next deadline or retry, and PostgreSQL's `NOTIFY` wakes it
when a change brings something sooner. A failed push is tried again after longer and longer waits, and given up after a
few tries or when it is old news.

## The server can serve the web app

The page and its `/api` need one address, so that the sign-in cookie can be `SameSite=Strict`. A web server in front would
be one more thing to run on a small computer, for a folder of files; `SELKAR_SITE_DIR` names the folder instead. Every
answer from it says that the page loads and sends nothing elsewhere and can't be framed.

## A phone belongs to a sign-in

Signing out ends the phone's pushes without another request, and so does a sign-in that ran out. A push Firebase already
has can still arrive, for a day at most; it names its account, and the app shows only those of whoever is signed in.

A sign-in on a phone with pushes lasts a year instead of 30 days. Units can take many months to arrive, and whoever waits
for a push doesn't open the app meanwhile.

## Pushes carry no text

The app knows the person's language and the server doesn't.

## The expected day can change until the units arrive

A delay after ordering is what buyers most want to know. The price and the deadline are settled once a preorder opens,
because people sign up on those terms.

## Changes to one preorder queue up

Signing up, leaving, sharing out and moving a preorder all lock its row first. Two changes at once can't both use
the last unit, and nobody can sign up in the middle of one.

## The server works out who gets units

A vendor chooses between two ways, all that people asked for or a limit for each, and the shares follow from the way, the
total and the sign-ups (`shares` in `crates/model/reservations`). A vendor may get more units later, or fewer, so the total
can go either way until the units arrive, and the shares are worked out again each time. That can take units from someone
who had them; they are told their new number. Shares written by hand couldn't follow a change without asking the vendor
again about everyone.

Under a limit units are given one at a time, so that a limit of 2 with too few units still reaches as many people as can
be. Units that are left when everyone has theirs go to priority accounts alone; the rest stay with the vendor, who can
raise the limit.

## Only admins know who has priority

A priority account is served first, so it gains first and loses last. Neither its owner nor the vendors are told: the
type is only in the answers to admins. A preorder says whether whoever asks could sign up (`can_sign_up`), not why.

Vendors would see it from the order people signed up in, so they don't get that either. Their list is by name and has no
times, and answers call a sign-up by a random number: its own `id` counts up. The buyers' account numbers aren't there
for the same reason.

## A collected sign-up still counts

A buyer has one live sign-up per preorder, and a collected one is live: it is still their sign-up, and their list says so. Its units aren't shared out again.

## Vendors don't see emails

A vendor sees the display names of the people who sign up. An email would be personal data in many hands.

## An approved shop stays approved when it is edited

Otherwise fixing a typo would hide it. An admin can suspend it.
