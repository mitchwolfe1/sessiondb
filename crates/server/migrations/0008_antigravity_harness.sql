-- Extend catalog harness constraints for Antigravity while keeping 0001_catalog.sql immutable.
ALTER TABLE sessions DROP CONSTRAINT sessions_harness_check;
ALTER TABLE sessions ADD CONSTRAINT sessions_harness_check
    CHECK (harness IN ('codex','claude','pi','antigravity'));

ALTER TABLE sources DROP CONSTRAINT sources_harness_check;
ALTER TABLE sources ADD CONSTRAINT sources_harness_check
    CHECK (harness IN ('codex','claude','pi','antigravity'));
