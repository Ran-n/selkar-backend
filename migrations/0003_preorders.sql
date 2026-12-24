/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:18:00.341339
+ Revised: 	2026/12/24 14:18:00.341339
*/

-- Preorders and their history. BCNF: every determinant is a key. How many units are asked for and granted is computed.

CREATE TABLE preorder (
    id               bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    vendor_id        bigint      NOT NULL REFERENCES vendor (id) ON DELETE CASCADE,
    title            text        NOT NULL CHECK (char_length(title) BETWEEN 1 AND 120),
    description      text        NOT NULL CHECK (char_length(description) <= 5000),
    unit_price_cents bigint      NULL CHECK (unit_price_cents >= 0),
    currency         text        NULL CHECK (currency ~ '^[A-Z]{3}$'),
    -- empty is as many as are asked for
    total_quantity   integer     NULL CHECK (total_quantity > 0),
    max_per_buyer    integer     NOT NULL CHECK (max_per_buyer > 0),
    closes_at        timestamptz NOT NULL,
    expected_on      date        NULL,
    status           text        NOT NULL DEFAULT 'draft' CHECK (
                         status IN ('draft', 'open', 'closed', 'ordered', 'arrived', 'fulfilled', 'cancelled')
                     ),
    created_at       timestamptz NOT NULL,
    updated_at       timestamptz NOT NULL,
    CHECK ((unit_price_cents IS NULL) = (currency IS NULL))
);

CREATE INDEX preorder_by_vendor ON preorder (vendor_id, id);
CREATE INDEX preorder_by_status ON preorder (status, id);
-- the ones that close by themselves
CREATE INDEX preorder_by_deadline ON preorder (closes_at) WHERE status = 'open';

CREATE TABLE preorder_status_change (
    id          bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    preorder_id bigint      NOT NULL REFERENCES preorder (id) ON DELETE CASCADE,
    status      text        NOT NULL CHECK (
                    status IN ('open', 'closed', 'ordered', 'arrived', 'fulfilled', 'cancelled')
                ),
    note        text        NULL CHECK (char_length(note) BETWEEN 1 AND 500),
    changed_at  timestamptz NOT NULL
);

CREATE INDEX preorder_status_change_by_preorder ON preorder_status_change (preorder_id, id);
