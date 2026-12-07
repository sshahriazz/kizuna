-- Slice 7.5 follow-up: the sweep finds waiting messages whose time has
-- passed (docs/02 §9.31), so one whose job gave up doesn't stay
-- 'scheduled' for ever. Small: only waiting rows are in it.
CREATE INDEX scheduled_due
  ON messaging.scheduled_messages (send_at) WHERE status = 'scheduled';
