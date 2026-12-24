/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 15:27:15.923272
+ Revised: 	2026/12/24 15:27:15.923272
*/

-- What people are told, and pushes to phones. BCNF: every determinant is a key. A phone belongs to a session, whose
-- account the session already determines, so its pushes end with the sign-in.

CREATE TABLE notification (
    id          bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account_id  bigint      NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    kind        text        NOT NULL,
    preorder_id bigint      NULL REFERENCES preorder (id) ON DELETE CASCADE,
    created_at  timestamptz NOT NULL,
    read_at     timestamptz NULL
);

CREATE INDEX notification_by_account ON notification (account_id, id);
CREATE INDEX notification_unread ON notification (account_id) WHERE read_at IS NULL;

CREATE TABLE push_device (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id bigint NOT NULL UNIQUE REFERENCES session (id) ON DELETE CASCADE,
    token      text   NOT NULL UNIQUE CHECK (char_length(token) BETWEEN 1 AND 4096)
);

CREATE TABLE push_delivery (
    id              bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    notification_id bigint      NOT NULL REFERENCES notification (id) ON DELETE CASCADE,
    push_device_id  bigint      NOT NULL REFERENCES push_device (id) ON DELETE CASCADE,
    attempts        integer     NOT NULL DEFAULT 0,
    next_attempt_at timestamptz NOT NULL,
    sent_at         timestamptz NULL,
    UNIQUE (notification_id, push_device_id)
);

CREATE INDEX push_delivery_due ON push_delivery (next_attempt_at) WHERE sent_at IS NULL;
CREATE INDEX push_delivery_by_device ON push_delivery (push_device_id);

CREATE TABLE push_opt_out (
    account_id bigint NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    kind       text   NOT NULL,
    PRIMARY KEY (account_id, kind)
);
