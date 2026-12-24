<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:56.535315
+ Revised: 	2026/12/24 14:03:06.959202
-->

# API

[README](../README.md) · **API** · [Development guide](development.md) · [Design decisions](design-decisions.md)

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
| 413 | `too_large` | The body is over 16 KiB |
| 415 | `not_json` | The body isn't `application/json` |
| 429 | `too_many_attempts` | Too many sign-ins or sign-ups in 15 minutes |
| 503 | `unavailable` | The database doesn't answer, or too many passwords are being checked |

## Signing in

A request proves who it is from with `Authorization: Bearer <token>`, or on the web with the `__Host-selkar` cookie. A
sign-in ends 30 days after its last use. Every answer to a request with the cookie sends it again, so the browser keeps
it as long.

In 15 minutes, one address may give 10 wrong passwords for one email, and 60 wrong passwords and new accounts in all. One
email takes 200 wrong passwords from everywhere. After that the answer is 429 `too_many_attempts`.

## `GET /api/v1/health`

200 with [`contract/health.json`](../contract/health.json) while the server and its database work, else 503
`unavailable`.

## Accounts

An account: `{"id", "email", "display_name", "kind", "is_admin", "created_at"}`. `kind` is `standard` or `priority`. A
priority account always gets its units, however late it signs up.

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
