<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:56.535315
+ Revised: 	2026/12/25 17:55:33.429102
-->

# API

[README](../README.md) · **API** · [Development guide](development.md) · [Deployment](deployment.md) · [Design decisions](design-decisions.md)

Every route is under `/api/v1` and answers JSON. The files in `contract/` are the exact answers; the app tests against
copies of them.

## Errors

```json
{ "error": { "code": "not_found", "message": "There is nothing here." } }
```

`code` never changes and is for programs; `message` is for people reading a log. The app shows its own translated text.

| Status | Code | When |
| --- | --- | --- |
| 400 | `bad_request` | The body or the query isn't what the route expects |
| 401 | `signed_out` | No valid sign-in |
| 403 | `forbidden` | It is someone else's, or only for admins |
| 404 | `not_found` | The path or the thing doesn't exist, or isn't yours to see |
| 405 | `method_not_allowed` | The path exists, but not with that method |
| 413 | `too_large` | The body is over 16 KiB, or 1 MiB for the routes that change many sign-ups at once |
| 415 | `not_json` | The body isn't `application/json` |
| 429 | `too_many_attempts` | Too many sign-ins or sign-ups in 15 minutes |
| 503 | `unavailable` | The database doesn't answer, or too many passwords are being checked |

## Signing in

A request proves who it is from with `Authorization: Bearer <token>`, or on the web with the `__Host-selkar` cookie. A
sign-in ends 30 days after its last use, or a year on a phone that gets pushes. Every answer to a request with the cookie sends it again, so the browser keeps
it as long.

In 15 minutes, one address may give 10 wrong passwords for one email, and 60 wrong passwords and new accounts in all. One
email takes 200 wrong passwords from everywhere. After that the answer is 429 `too_many_attempts`.

## `GET /api/v1/health`

200 with [`contract/health.json`](../contract/health.json) while the server and its database work, else 503
`unavailable`.

## Accounts

An account: `{"id", "email", "display_name", "is_admin", "created_at"}`. Only the answers under `/api/v1/admin/` also have its
`kind`, `standard` or `priority`: nobody else is told, not even its owner.

| Route | Body | Answer |
| --- | --- | --- |
| `POST /api/v1/accounts` | `email`, `display_name` (1–60 characters), `password` (at least 12) | 201, the account. 409 `email_taken`. 422 `invalid_email`, `invalid_display_name`, `invalid_password`. 429 `too_many_attempts` |
| `POST /api/v1/sessions` | `email`, `password`, `keep` (`token`, the default, or `cookie`) | 201 `{"account", "token"}`; with `cookie` the token is only in the cookie. 401 `wrong_credentials`. 429 `too_many_attempts` |
| `DELETE /api/v1/sessions/current` | | 204, this sign-in ended |
| `DELETE /api/v1/sessions` | | 204, every sign-in of the account ended |
| `GET /api/v1/me` | | 200, the account |

## Vendors

An account applies with a shop, and an admin decides. Others see only approved shops, as `{"id", "name",
"description"}`. The owner and the admins also get `account`, `status`, `status_note` and `created_at`. `account` is a
number; with `?expand=account`, `GET /me/vendor` and the admins' list answer the whole account instead.

| Route | Body | Answer |
| --- | --- | --- |
| `POST /api/v1/vendors` | `name` (1–80 characters), `description` (at most 2000) | 201, `pending`. 409 `already_vendor`, `name_taken`. 422 `invalid_name`, `invalid_description` |
| `GET /api/v1/me/vendor` | | 200, your shop. 404 without one |
| `GET /api/v1/vendors/{id}` | | 200, an approved shop |
| `PATCH /api/v1/vendors/{id}` | `name`, `description`, either or both | 200. Editing a rejected shop applies again. 403 for others |

## Preorders

Only an approved vendor writes and moves preorders. Others see them from `open` on, and only while the
vendor is approved; a draft that was cancelled stays hidden. Someone with a live sign-up keeps seeing the preorder when
the vendor is suspended, so that they can leave it. A preorder has:

| Field | |
| --- | --- |
| `title`, `description` | 1–120 characters; at most 5000 |
| `unit_price_cents`, `currency` | For information only. Both or neither; `currency` is an ISO 4217 code, and the price is in its smallest unit |
| `total_quantity` | 1–1000000, or empty for as many as are asked for |
| `max_per_buyer` | 1–1000000, 1 by default. It can't go below what someone has asked for |
| `closes_at` | When sign-ups end, with its time zone; answered in UTC |
| `expected_on` | A day such as `2027-03-01`, or empty |
| `id`, `vendor`, `status`, `created_at`, `updated_at` | Set by the server. With `?expand=vendor`, `vendor` is the whole vendor |
| `requested_quantity`, `granted_quantity` | How many units buyers have asked for and been given |
| `can_sign_up` | Whether whoever asks could sign up now |
| `sharing`, `next_statuses` | Only for its vendor: how the units are shared out, or empty while they aren't, and where it can go from here |

```mermaid
stateDiagram-v2
    [*] --> draft
    draft --> open
    open --> closed: by the vendor, or at closes_at
    closed --> ordered
    ordered --> arrived
    arrived --> fulfilled
    fulfilled --> [*]
```

Every status before `fulfilled` can also become `cancelled`.

| Status | What can still change |
| --- | --- |
| `draft` | Everything |
| `open` | `title`, `description`, `expected_on`, `total_quantity`, `max_per_buyer` |
| `closed`, `ordered` | `expected_on`, `total_quantity` |

| Route | Body | Answer |
| --- | --- | --- |
| `GET /api/v1/preorders` | `status` (one, or several with commas between), `vendor`, `search` (in the title or the vendor's name), `can_sign_up=true` (only those you could sign up for), `after` (the last `id` seen), `limit` (1–100, 20 by default) and `expand` in the query | 200 `{"data": [...]}`, newest first |
| `POST /api/v1/preorders` | the fields above | 201, a `draft`. 403 `vendor_not_approved`. 422 `invalid_title`, `invalid_description`, `invalid_price`, `invalid_quantity`, `invalid_date` (years 2000–2199) |
| `GET /api/v1/preorders/{id}` | | 200. 404 when you may not see it |
| `PATCH /api/v1/preorders/{id}` | the fields to change; `null` empties one | 200. 403 for others. 409 `not_editable` |
| `POST /api/v1/preorders/{id}/status` | `status`, `note` (at most 500 characters, for the buyers) | 200. 403 for others. 409 `status_not_allowed`, naming the statuses that can follow; `deadline_passed`; `undecided` when ordering before the units are shared out |
| `GET /api/v1/preorders/{id}/history` | | 200 `{"data": [{"status", "note", "changed_at"}]}`, oldest first |

## Sign-ups

A sign-up: `{"id", "preorder", "requested_quantity", "granted_quantity", "status", "note", "created_at",
"updated_at"}`. `id` is a random number, and `granted_quantity` is empty until the units are shared out. A buyer has one live sign-up
per preorder.

| Status | |
| --- | --- |
| `requested` | The vendor hasn't decided |
| `granted`, `refused` | The buyer gets `granted_quantity` units, or none |
| `collected` | The buyer has them |
| `cancelled_by_buyer`, `declined_by_buyer`, `cancelled_by_vendor` | It is over; the buyer can sign up again if the preorder still allows it |

### For buyers

| Route | Body | Answer |
| --- | --- | --- |
| `GET /api/v1/preorders/{id}/reservation` | | 200, your live sign-up. 404 without one |
| `PUT /api/v1/preorders/{id}/reservation` | `quantity`, up to the preorder's `max_per_buyer` | 200, signed up or changed. 409 `sign_ups_closed`, `own_preorder`, `reservation_settled` once collected. 422 `invalid_quantity` |
| `DELETE /api/v1/preorders/{id}/reservation` | | 200, cancelled. Only while the preorder is `open`, else 409 `wrong_preorder_status` |
| `POST /api/v1/preorders/{id}/reservation/decline` | | 200, the grant declined. Only while it is `closed`, else 409 |
| `GET /api/v1/me/reservations` | `after`, `limit`, `expand=preorder` in the query | 200 `{"data": [...]}`, newest first |

### For the preorder's vendor

Others get 403.

| Route | Body | Answer |
| --- | --- | --- |
| `GET /api/v1/preorders/{id}/reservations` | `after`, `limit` in the query | 200 `{"data": [...]}`, by the buyer's name. Each has `buyer_name`, and no `created_at` or `updated_at` |
| `PUT /api/v1/preorders/{id}/sharing` | `{"limit"}`: a number from 1, or `null` | 204. 409 `wrong_preorder_status` before sign-ups close and once the units have arrived. 422 `invalid_quantity` |
| `POST /api/v1/preorders/{id}/reservations/bulk-status` | `reservations` (numbers), `status` (`collected` or `cancelled_by_vendor`), `note` | 204. 409 `reservation_settled`, `wrong_preorder_status` |

It applies to every sign-up named, or to none.

### Sharing out the units

The vendor chooses a way, and the server works out who gets how many. The way holds from then on: the shares are worked
out again when the vendor chooses another, when the total changes, when a buyer declines and when the vendor cancels a
sign-up, until the units arrive. They add up to the total at most.

- **`limit` empty**: everyone gets what they asked for, in the order they signed up, until the units run out.
- **`limit` a number**: everyone gets up to that many, one unit at a time in the same order, so that as many people as can
  be get one. What is left then goes to priority accounts, up to what they asked for.

**Priority accounts**, which only admins give and see, are served before the rest in both, and each has one unit before
any of them has two. So they gain first when there are more units, and lose last when there are fewer. They can also sign
up while the preorder is `closed` and nothing is shared out yet. What counts is the account's type when it signed up.

Vendors aren't told the order people signed up in: the list is by name, without times, and a sign-up's `id` is random.

## Notifications

What an account is told: `{"id", "kind", "preorder", "quantity", "created_at", "read_at"}`. `preorder` is a number, or empty for the
kinds about shops; `quantity` is the units the account gets now, only for `share_changed`; `read_at` is empty until it is read. An entry is written together with the change it tells about, so
there is never one without the other. A preorder's vendor isn't told what they did themselves.

| Kind | Who is told | When |
| --- | --- | --- |
| `granted`, `granted_partly`, `refused` | The buyer | The vendor shared out units: all they asked for, some, or none |
| `share_changed` | The buyer | They get another number of units than they were told: `quantity` |
| `sign_up_cancelled` | The buyer | The vendor cancelled their sign-up |
| `ordered`, `arrived` | Buyers with units | The preorder moved there |
| `preorder_cancelled` | Buyers with a live sign-up | The vendor cancelled it |
| `sign_ups_closed` | The vendor | The deadline passed |
| `declined` | The vendor | A buyer declined their units |
| `shop_approved`, `shop_rejected`, `shop_suspended` | The shop's owner | An admin decided |
| `new_application` | Every admin | A shop waits for a decision |

| Route | Body | Answer |
| --- | --- | --- |
| `GET /api/v1/me/notifications` | `after`, `limit`, `expand=preorder` in the query | 200 `{"data": [...]}`, newest first |
| `GET /api/v1/me/notifications/unread` | | 200 `{"count"}` |
| `POST /api/v1/me/notifications/read` | `{"ids": [...]}`, or `{"through": id}` for that one and every older one | 204 |
| `PUT /api/v1/me/push-device` | `token`, from Firebase | 204. This sign-in's pushes go to that phone, until it ends. 422 `invalid_token` |
| `GET`, `PUT /api/v1/me/push-opt-outs` | `kinds`, the ones not to push | 200 `{"kinds"}`. The list still has them |

A push carries only data: `notification` (the entry's number), `account` (whom it is for) and `kind`, and `preorder` and `title` when it is about one. The app writes the text.

## Admins

The first admin is made on the server, once they have signed up: `selkar-backend grant-admin <email>`. Every
change an admin makes is recorded in `admin_action`; looking isn't. An account in that record can't be deleted.

| Route | Body | Answer |
| --- | --- | --- |
| `GET /api/v1/admin/accounts?email=` | | 200, the account with exactly that email |
| `PATCH /api/v1/admin/accounts/{id}` | `kind` | 200, the account |
| `GET /api/v1/admin/vendors?status=` | `after` (the last `id` seen) and `limit` (1–100, 20 by default) in the query | 200 `{"data": [...]}`, oldest first |
| `POST /api/v1/admin/vendors/{id}/status` | `status`, `note` (at most 500 characters) | 200. 409 `status_not_allowed` |

`pending` can become `approved` or `rejected`; `approved` can become `suspended`; `rejected` and `suspended` can become
`approved`.
