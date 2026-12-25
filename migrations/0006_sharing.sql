/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/25 17:44:04.743336
+ Revised: 	2026/12/25 17:55:33.593371
*/

-- How a preorder's units are shared out: a way that holds from then on, instead of a number for each sign-up. BCNF: both
-- columns depend on the preorder alone.

ALTER TABLE preorder
    ADD COLUMN is_shared_out boolean NOT NULL DEFAULT false,
    -- empty is as many as each person asked for
    ADD COLUMN share_limit   integer NULL CHECK (share_limit BETWEEN 1 AND 1000000),
    ADD CHECK (is_shared_out OR share_limit IS NULL);

-- what vendors shared out by hand stays until they choose a way, or something it follows from changes
UPDATE preorder SET is_shared_out = true
WHERE EXISTS (SELECT 1 FROM reservation WHERE preorder_id = preorder.id AND granted_quantity IS NOT NULL);

-- the units an account gets now, for the kind that says so
ALTER TABLE notification ADD COLUMN quantity integer NULL CHECK (quantity >= 0);

-- What answers call a sign-up: 48 random bits, because its id would tell vendors in which order people signed up. BCNF:
-- it is a key.
ALTER TABLE reservation ADD COLUMN number bigint NOT NULL UNIQUE
    DEFAULT ('x' || substr(replace(gen_random_uuid()::text, '-', ''), 1, 12))::bit(48)::bigint;

-- nothing goes over the total any more, and vendors aren't told who has priority; the server doesn't read these kinds
DELETE FROM notification WHERE kind IN ('over_stock', 'late_priority');
DELETE FROM push_opt_out WHERE kind IN ('over_stock', 'late_priority');
