/*
 * Snapshot export for openttdrs parity (#110).
 * Applied onto OpenTTD @ docs/parity/openttd-reference-15.3.json (tag 15.3).
 */

#ifndef OPENTTDRS_SNAPSHOT_EXPORT_H
#define OPENTTDRS_SNAPSHOT_EXPORT_H

#include <cstdint>
#include <string>

/**
 * If OPENTTDRS_SNAPSHOT_OUT is set, write a JSON snapshot compatible with
 * openttdrs `snapshot_dumper` hard fields (see docs/parity/SNAPSHOT_SCHEMA.md).
 * @param source_path Path of the loaded save (for metadata only).
 * @return true on success or when the env var is unset; false on I/O error.
 */
bool OpenttdrsMaybeExportSnapshot(const std::string &source_path);

/**
 * If OPENTTDRS_WORLD_RAW_OUT is set, writes a `world-raw` v2 JSONL stream
 * with every live map byte after AfterLoadGame. This is the tile-level oracle
 * for SAV rendering parity (#305).
 * @param source_path Path of the loaded save (for metadata only).
 * @return true on success or when the env var is unset; false on I/O error.
 */
bool OpenttdrsMaybeExportWorldRaw(const std::string &source_path);

/**
 * Writes a `world-raw` JSONL snapshot after a named new-game generation boundary when
 * `OPENTTDRS_GENERATION_STAGE_DIR` names an existing output directory.
 *
 * The resulting file is `<directory>/<stage>.reference.raw.jsonl`. The helper is deliberately
 * inert unless the environment variable is set, so it does not perturb the
 * ordinary random-map oracle.
 */
void OpenttdrsMaybeCaptureGenerationStage(const char *stage);

/**
 * Registra un intento completo de `CreateNewIndustry` mientras está armado el
 * exportador por fases. Es inerte fuera de los fixtures de generación y no
 * modifica el stream de `Random()`.
 */
void OpenttdrsTraceIndustryCreationAttempt(
	uint16_t industry_type, uint32_t x, uint32_t y, uint32_t random_var8f,
	uint16_t initial_random_bits, uint32_t layout_index, bool succeeded);

/**
 * Saves an otherwise normal generation snapshot immediately before or after
 * `GenerateTrees()` when the matching `OPENTTDRS_TREE_*_SAVE_OUT` variable is
 * set. It also brackets `OPENTTDRS_TREE_TRACE_OUT` when that trace is enabled.
 * @param after Whether this is the snapshot after `GenerateTrees()`.
 */
void OpenttdrsMaybeCaptureTreeGenerationStage(bool after);

/**
 * Records a `PlaceTree` invocation admitted by the substrate filter while the
 * generation trace is armed. In tropical desert the selected type may still
 * be invalid and leave the tile unchanged; retaining that call is necessary
 * to align the deterministic RNG trace. It is a no-op unless
 * `OPENTTDRS_TREE_TRACE_OUT` was configured before `GenerateTrees()`.
 */
void OpenttdrsTraceTreePlacement(
	const char *origin, uint32_t x, uint32_t y, uint32_t random,
	uint32_t parent_x, uint32_t parent_y, bool has_parent);

/**
 * Arms an optional PBS JSONL exporter once the requested save completed loading.
 *
 * The exporter is enabled only when OPENTTDRS_PBS_TRACE_OUT is set. Its rows
 * are emitted by OpenttdrsMaybeExportPbsTraceTick() after each game tick.
 */
void OpenttdrsMaybeStartPbsTrace(const std::string &source_path);

/** Emits one post-tick PBS row and exits after the configured number of rows. */
void OpenttdrsMaybeExportPbsTraceTick();

/**
 * Arms an optional JSONL trace of the native daily industry scheduler after
 * the requested save has completed loading. It is inert unless
 * OPENTTDRS_INDUSTRY_TRACE_OUT is configured.
 */
void OpenttdrsMaybeStartIndustryTrace(const std::string &source_path);

/** Emits one sample immediately after the native daily industry timer. */
void OpenttdrsMaybeExportIndustryTraceDay(uint16_t change_loop);

/**
 * Records one branch selected by the daily scheduler. This must not draw a
 * random value; the caller has already executed the native `Chance16`.
 */
void OpenttdrsTraceIndustryDailyAction(
	uint16_t ordinal, uint8_t creation_percent, bool tries_foundation,
	uint32_t industry_id, bool has_industry);

/** Records the type/result when a foundation branch reached `PlaceIndustry`. */
void OpenttdrsTraceIndustryFoundationResult(uint16_t industry_type, bool succeeded);

/**
 * Arms an optional airport FTA JSONL exporter when OPENTTDRS_AIRPORT_FTA_TRACE_OUT is set.
 * Rows are emitted by OpenttdrsMaybeExportAirportFtaTraceTick() after each game tick.
 */
void OpenttdrsMaybeStartAirportFtaTrace(const std::string &source_path);

/** Emits one post-tick airport FTA row and exits after the configured number of rows. */
void OpenttdrsMaybeExportAirportFtaTraceTick();

#endif /* OPENTTDRS_SNAPSHOT_EXPORT_H */
