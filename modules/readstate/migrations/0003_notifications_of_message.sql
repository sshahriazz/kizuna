-- Slice 7.1: a deleted message takes the inbox items it caused with it,
-- whoever they were for. This finds them by message alone (the existing
-- index leads with the person).
CREATE INDEX notifications_of_message ON readstate.notifications (message_id);
