-- The last messages of a conversation closed by a block or by the deletion of a profile,
-- only to attach them to a report. One row for each of the two, who may report the other
-- for seven days. It goes with the profile of the viewer, not with that of the person.
CREATE TABLE closed (
    viewer bigint NOT NULL REFERENCES profiles ON DELETE CASCADE,
    -- Not a reference: the chat is deleted when this is written.
    chat bigint NOT NULL,
    handle bytea NOT NULL,
    person bigint NOT NULL,
    closed_at timestamptz NOT NULL,
    -- The viewer saw their nickname. It is kept in any case, for the report.
    open boolean NOT NULL,
    -- No longer in the list of the viewer.
    reported boolean NOT NULL DEFAULT false,
    avatar smallint NOT NULL,
    name bytea NOT NULL,
    messages bytea NOT NULL,
    key integer NOT NULL REFERENCES keys,
    PRIMARY KEY (viewer, chat)
);
CREATE INDEX closed_closed_at ON closed (closed_at);
CREATE INDEX closed_key ON closed (key);

-- What both wrote, and who wrote what. Null without messages, and for the reports from
-- before: those only have the text.
ALTER TABLE reports ADD COLUMN messages bytea;
