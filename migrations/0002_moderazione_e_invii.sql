-- Kept on the account and not on the profile: deleting the profile does not undo it.
ALTER TABLE accounts ADD COLUMN excluded boolean NOT NULL DEFAULT false;
CREATE INDEX accounts_excluded ON accounts (id) WHERE excluded;

-- Chosen by the phone, a new one for every message: sending again the same one, after
-- an answer that got lost, writes nothing. Null for the messages from before.
ALTER TABLE messages ADD COLUMN code bytea;
CREATE UNIQUE INDEX messages_code ON messages (chat, author, code);
