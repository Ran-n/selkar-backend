/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:11.941325
+ Revised: 	2026/12/24 14:36:11.941325
*/

-- Sign-ups. BCNF: every determinant is a key. (preorder_id, buyer_account_id) is no key, because a buyer who left can sign
-- up again; had_priority is the account's type at the time, which its type now doesn't determine.

CREATE TABLE reservation (
    id                 bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    preorder_id        bigint      NOT NULL REFERENCES preorder (id) ON DELETE CASCADE,
    buyer_account_id   bigint      NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    requested_quantity integer     NOT NULL CHECK (requested_quantity > 0),
    -- empty until the vendor decides; it stays when the sign-up ends, to show what there was
    granted_quantity   integer     NULL CHECK (granted_quantity BETWEEN 0 AND requested_quantity),
    had_priority       boolean     NOT NULL,
    status             text        NOT NULL CHECK (status IN (
                           'requested', 'granted', 'refused', 'declined_by_buyer', 'cancelled_by_buyer',
                           'cancelled_by_vendor', 'collected'
                       )),
    note               text        NULL CHECK (char_length(note) BETWEEN 1 AND 500),
    created_at         timestamptz NOT NULL,
    updated_at         timestamptz NOT NULL,
    CHECK (status <> 'requested' OR granted_quantity IS NULL),
    CHECK (status <> 'refused' OR granted_quantity = 0),
    CHECK (status NOT IN ('granted', 'collected') OR granted_quantity > 0)
);

-- one at a time per buyer; a collected one counts, or a buyer could get more than the maximum
CREATE UNIQUE INDEX reservation_live ON reservation (preorder_id, buyer_account_id)
    WHERE status IN ('requested', 'granted', 'refused', 'collected');
CREATE INDEX reservation_by_preorder ON reservation (preorder_id, id);
CREATE INDEX reservation_by_buyer ON reservation (buyer_account_id, id);
