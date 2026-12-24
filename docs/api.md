<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:56.535315
+ Revised: 	2026/12/24 12:21:56.535315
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
| 404 | `not_found` | The path doesn't exist |
| 405 | `method_not_allowed` | The path exists, but not with that method |
| 503 | `unavailable` | The database doesn't answer |

## `GET /api/v1/health`

200 with [`contract/health.json`](../contract/health.json) while the server and its database work, else 503
`unavailable`.
