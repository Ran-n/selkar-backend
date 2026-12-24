/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:57.030453
+ Revised: 	2026/12/24 13:03:06.237787
*/

-- Accounts, their sessions, vendor profiles and what admins did. BCNF: every determinant is a key. A session has no
-- expiry column, because it would depend on last_used_at, which is not a key: it is computed.

CREATE TABLE account (
    id            bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- ASCII and lower case, so one address is one account however it is typed
    email         text        NOT NULL UNIQUE CHECK (email = lower(email) AND email !~ '[^!-~]'),
    display_name  text        NOT NULL CHECK (char_length(display_name) BETWEEN 1 AND 60),
    password_hash text        NOT NULL,
    kind          text        NOT NULL DEFAULT 'standard' CHECK (kind IN ('standard', 'priority')),
    is_admin      boolean     NOT NULL DEFAULT false,
    created_at    timestamptz NOT NULL
);

CREATE TABLE session (
    id           bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account_id   bigint      NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    token_hash   bytea       NOT NULL UNIQUE,
    created_at   timestamptz NOT NULL,
    last_used_at timestamptz NOT NULL
);

CREATE INDEX session_by_account ON session (account_id);
CREATE INDEX session_by_last_use ON session (last_used_at);

CREATE TABLE vendor (
    id          bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account_id  bigint      NOT NULL UNIQUE REFERENCES account (id) ON DELETE CASCADE,
    name        text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 80),
    description text        NOT NULL CHECK (char_length(description) <= 2000),
    status      text        NOT NULL DEFAULT 'pending'
                            CHECK (status IN ('pending', 'approved', 'rejected', 'suspended')),
    status_note text        NULL CHECK (char_length(status_note) BETWEEN 1 AND 500),
    created_at  timestamptz NOT NULL
);

-- "Ñandú" and "ñandú" are the same shop to a buyer; the collation knows every letter, whatever the database's own does
CREATE UNIQUE INDEX vendor_name ON vendor (lower(name COLLATE "und-x-icu"));
CREATE INDEX vendor_by_status ON vendor (status, id);

CREATE TABLE admin_action (
    id                bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- empty when it was done on the server itself. An account named here can't be deleted, so the record stays whole
    admin_account_id  bigint      NULL REFERENCES account (id) ON DELETE RESTRICT,
    action            text        NOT NULL,
    target_account_id bigint      NOT NULL REFERENCES account (id) ON DELETE RESTRICT,
    note              text        NULL,
    created_at        timestamptz NOT NULL
);

CREATE INDEX admin_action_by_target ON admin_action (target_account_id);
