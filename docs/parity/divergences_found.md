# Divergencias conocidas openttdrs ↔ OpenTTD

> **Artefacto regenerable** (`./scripts/regenerate_parity_reports.sh`). Narrativa de paridad: [PARIDAD.md](../PARIDAD.md).

Archivo generado por `parity_runner --divergence-report`.
Estas divergencias son conocidas y NO rompen CI; su corrección es parte de las fases de paridad.

Metadatos de generación:

- Regenerar: `./scripts/regenerate_parity_reports.sh`
- Tick: `OTTD_MILLISECONDS_PER_TICK=27` (~37.04 Hz); `REFERENCE_PROGRESS_STEP=112`
- Pin OpenTTD: [`openttd-reference-15.3.json`](openttd-reference-15.3.json) (tag **15.3**, `14ec60f24854`)
- openttdrs commit: `6bd9bad`

## Falta la penalización de velocidad del 25 % en curvas (`curve_speed_penalty`)

Estado: **no observada en esta traza**

Evidencia medida:

- tick 347: giro dir 1→7; velocidad 96→72 (OpenTTD esperaría ≤ 73)

- Referencia OpenTTD: `OpenTTD/src/roadveh_cmd.cpp:1481 (`v->cur_speed -= v->cur_speed >> 2`, AM_ORIGINAL; también :1353 y :1426)`
- Referencia Rust: `openttdrs/crates/openttdrs-core/src/vehicle.rs (`Vehicle::set_direction_with_curve_penalty`)`
- Fase 2: IMPLEMENTADA (Fase 2): `cur_speed -= cur_speed >> 2` al cambiar `direction` en bus/camión

## El camión se detiene en la carretera de acceso, no dentro de la bahía (`bay_stop_position`)

Estado: **no observada en esta traza**

Evidencia medida:

- la traza no contiene eventos de carga del camión

- Referencia OpenTTD: `OpenTTD/src/table/roadveh_movement.h:1087-1093 (`_road_stop_stop_frame`, frames 11-20) y OpenTTD/src/roadveh_cmd.cpp:1496-1502 (chequeo del frame de parada)`
- Referencia Rust: `openttdrs/crates/openttdrs-core/src/station.rs (`resolve_order_destination` → tesela de la bahía; `is_connected_bay_road_stop`)`
- Fase 2: IMPLEMENTADA (Fase 2): bus/camión entra a la tesela de la bahía y carga dentro; pendiente afinar el punto exacto de parada (`_road_stop_stop_frame`) en el render

## Carga/descarga instantánea (OpenTTD la hace gradual por tick) (`instant_loading`)

Estado: **no observada en esta traza**

Evidencia medida:

- la traza no contiene eventos de carga del camión

- Referencia OpenTTD: `OpenTTD/src/economy.cpp:1609 (`LoadUnloadVehicle`, transfiere por tick)`
- Referencia Rust: `openttdrs/crates/openttdrs-core/src/sim_step/cargo_transfer.rs (`load_unload_speed` + packets)`
- Fase 2: IMPLEMENTADA (Fase 2): transferencia gradual por tick según `load_unload_speed`; packets con origen/edad

## Tick de simulación alineado con OpenTTD (~37 Hz) (`tick_rate`)

Estado: **no observada en esta traza**

Evidencia medida:

- `SIM_TICKS_PER_SECOND` = 1000/27 (`timer_game_tick.h`); `REFERENCE_PROGRESS_STEP` = 112 (`GetAdvanceSpeed`)

- Referencia OpenTTD: `OpenTTD/src/timer/timer_game_tick.h:77 (`DAY_TICKS = 74`, ~27 ms/tick)`
- Referencia Rust: `openttdrs/crates/openttdrs-core/src/economy/time.rs (`SIM_TICKS_PER_SECOND`) y engine/physics.rs (`REFERENCE_PROGRESS_STEP`)`
- Fase 2: IMPLEMENTADO: sim a ~37 Hz y paso sub-tesela según `GetAdvanceSpeed`/`GetAdvanceDistance`.

