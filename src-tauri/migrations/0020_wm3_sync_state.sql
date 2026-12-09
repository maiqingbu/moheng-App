-- WM-G4 (WORK_MEMORY_DESIGN §3.6): the committed set the work's memory was
-- last synced from. While the committed chapter count, newest chapter and
-- latest chapter update stay the same and every chapter has its source row,
-- a planning or writing open skips the full receipt comparison. Derived
-- data, rebuilt with the memory.
CREATE TABLE IF NOT EXISTS work_memory_sync_state (
  project_id TEXT NOT NULL,
  committed_count INTEGER NOT NULL,
  last_chapter_no INTEGER NOT NULL,
  watermark TEXT NOT NULL,
  synced_at TEXT NOT NULL,
  PRIMARY KEY (project_id),
  FOREIGN KEY (project_id) REFERENCES project_meta(project_id)
);

INSERT OR IGNORE INTO copy_policy_registry(table_name, copy_policy)
VALUES ('work_memory_sync_state', 'COPY_CLEAR');

-- The sync's cheap committed-set probe reads chapters by project and status
-- in chapter order.
CREATE INDEX IF NOT EXISTS idx_chapters_project_status_no
  ON chapters(project_id, status, chapter_no);
