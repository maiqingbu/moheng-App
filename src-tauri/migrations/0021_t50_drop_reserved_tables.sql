-- T50 (2026-12-09): drop M0B §21.2 reserved tables that were never wired.
--
-- Owner-authorized exception to the "keep an unused table" policy in
-- Architecture §37: these 19 tables were created by the frozen M0B schema
-- (0002/0004) as forward-looking reservations, but the R1 runtime chose a
-- different carrier for every one of them (Artifact/canonical_heads,
-- contracts/*.schema.json, provider.rs constants, search_documents,
-- canon_events.story_time, the 0013 health_* projections, ...). They have had
-- zero reads and zero writes since. Frozen migrations 0001-0006 are not
-- modified; this additive migration is the only schema change.
--
-- `arcs` is intentionally NOT dropped: `chapters.arc_id` carries a frozen
-- foreign key to it, so the empty table stays as a structural placeholder.
-- The two governance catalogs (authority_registry / table_family_registry)
-- stay, but their rows for the dropped tables are removed so a registry entry
-- never points at a missing table.

DELETE FROM table_family_registry WHERE table_name IN (
  'artifact_schemas',
  'book_plan_index',
  'arc_plan_index',
  'chapter_plan_index',
  'canon_aliases',
  'obligation_dependencies',
  'foreshadow_windows',
  'character_arc_states',
  'reader_desire_events',
  'reader_desire_evidence',
  'narrative_taste_profile_index',
  'prompt_registry',
  'chapter_index',
  'entity_index',
  'volume_health_projection',
  'book_health_projection',
  'production_timeline_projection',
  'reader_desire_health_projection',
  'retention_policies'
);

DELETE FROM authority_registry WHERE authoritative_table IN (
  'artifact_schemas',
  'book_plan_index',
  'arc_plan_index',
  'chapter_plan_index',
  'canon_aliases',
  'obligation_dependencies',
  'foreshadow_windows',
  'character_arc_states',
  'reader_desire_events',
  'reader_desire_evidence',
  'narrative_taste_profile_index',
  'prompt_registry',
  'chapter_index',
  'entity_index',
  'volume_health_projection',
  'book_health_projection',
  'production_timeline_projection',
  'reader_desire_health_projection',
  'retention_policies'
);

DELETE FROM copy_policy_registry WHERE table_name IN (
  'artifact_schemas',
  'book_plan_index',
  'arc_plan_index',
  'chapter_plan_index',
  'canon_aliases',
  'obligation_dependencies',
  'foreshadow_windows',
  'character_arc_states',
  'reader_desire_events',
  'reader_desire_evidence',
  'narrative_taste_profile_index',
  'prompt_registry',
  'chapter_index',
  'entity_index',
  'volume_health_projection',
  'book_health_projection',
  'production_timeline_projection',
  'reader_desire_health_projection',
  'retention_policies'
);

DROP TABLE IF EXISTS artifact_schemas;
DROP TABLE IF EXISTS book_plan_index;
DROP TABLE IF EXISTS arc_plan_index;
DROP TABLE IF EXISTS chapter_plan_index;
DROP TABLE IF EXISTS canon_aliases;
DROP TABLE IF EXISTS obligation_dependencies;
DROP TABLE IF EXISTS foreshadow_windows;
DROP TABLE IF EXISTS character_arc_states;
DROP TABLE IF EXISTS reader_desire_events;
DROP TABLE IF EXISTS reader_desire_evidence;
DROP TABLE IF EXISTS narrative_taste_profile_index;
DROP TABLE IF EXISTS prompt_registry;
DROP TABLE IF EXISTS chapter_index;
DROP TABLE IF EXISTS entity_index;
DROP TABLE IF EXISTS volume_health_projection;
DROP TABLE IF EXISTS book_health_projection;
DROP TABLE IF EXISTS production_timeline_projection;
DROP TABLE IF EXISTS reader_desire_health_projection;
DROP TABLE IF EXISTS retention_policies;
