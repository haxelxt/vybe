-- Which message the text was, to tell a new one from the one already reported. Not a
-- reference: the chat is deleted together with the block. Null without a message, and
-- for the reports from before.
ALTER TABLE reports ADD COLUMN chat bigint, ADD COLUMN number bigint;

-- Every report looks for the open ones on the same person and counts those of the day.
CREATE INDEX reports_open ON reports (reporter, person) WHERE closed_at IS NULL;
CREATE INDEX reports_reporter ON reports (reporter, created_at);
