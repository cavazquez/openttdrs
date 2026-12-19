# Matriz de callbacks NewGRF (CBID) — OpenTTD 15.3

Actualizada: **2026-09-08** (base publicada `95e1091f`; corrección de posición
CB10/CB160 documentada en VEHICLE-VISUAL-EFFECT-085; órdenes de refit de estación,
clases de carga Action0, CTT y
callback de refit de vehículos; CTT de cargos custom en scopes
de estación/parada,
shape-check, foundations,
autoslope, color, rechazo temporal, cargos dinámicos, efectos especiales,
`PlantOnBuild`, rehidratación SAV legacy, historiales aceptados runtime,
reatachación de industrias al
catálogo NewGRF; triggers, PSA parent, aceptación exacta de carga de teselas y
`CargoTypesUnlimited` y el transporte runtime de hasta 33 cargos custom ya
publicados; IDs globales SAV `SLV≥55` y slots climáticos legacy `SLV<55`
también se distinguen al hidratar `INDY`/`STNN`/`VEHS`/`LGRP`).

Referencia: commit `14ec60f248547d4d062a1160f0fc26d742319888`,
`reference/openttd-15.3-oracle/src/newgrf_callbacks.h`.

Issues: [#228](https://github.com/cavazquez/openttdrs/issues/228) (MVP CB24/CB31),
[#266](https://github.com/cavazquez/openttdrs/issues/266) (call sites + storage no-veh + triggers).

Catálogos Action0/3/5: [`newgrf-action0-matrix.md`](newgrf-action0-matrix.md).

Estados:

- **soportado**: se ejecuta en un call site real; fallo → [`CALLBACK_FAILED`](../../crates/openttdrs-core/src/newgrf_sprites/model.rs) observable (no silencioso).
- **parcial runtime**: se ejecuta en el recorte de eventos, estado y/o scopes que se indica; el residual queda explícito en la misma fila.
- **almacenado**: `callback_mask` / props parseadas y guardadas; **no** se ejecuta el CB.
- **OOS**: residual documentado (goldens tick-a-tick vs OpenTTD, resto de CBIDs).

API común: `TrainSpriteGraphics::resolve_callback` / `resolve_callback_ctx`,
`resolve_vehicle_callback`, `writeback_*_persistent_registers`,
`apply_industry_location_callback`, `apply_house_construction_callback`,
`apply_object_slope_callback`/`apply_object_slope_callback_for_build`,
`resolve_cargo_profit_callback`,
`resolve_cargo_station_rating_callback`,
`apply_station_availability_callback_for_build`,
`apply_station_draw_tile_layout_callback`,
`apply_station_slope_callback_for_build`,
`trigger_newgrf_station_animation`, `step_newgrf_station_tiles`,
`apply_station_availability_callback`, `apply_road_stop_availability_callback`,
`apply_road_stop_availability_callback_with_context`,
`trigger_road_stop_animation`/`_at`, `advance_road_stop_animation`/`_at`,
`trigger_road_stop_randomisation`/`_at`,
`resolve_vehicle_load_amount_callback`, `resolve_vehicle_sound_callback`,
`resolve_vehicle_spawn_visual_effect_callback`,
`resolve_vehicle_refit_capacity_callback`,
`resolve_vehicle_custom_refit_callback`, `decode_vehicle_custom_refit_result`,
`resolve_vehicle_refit_cost_callback`, `decode_vehicle_refit_cost_result`,
`resolve_vehicle_length_callback`, `vehicle_unit_length`,
`resolve_vehicle_modify_property_callback`,
`trigger_vehicle_randomisation_chain`,
`decode_vehicle_articulated_part`, `resolve_vehicle_articulated_part_callback`,
`resolve_vehicle_visual_effect_callback`, `vehicle_visual_effect_kind`,
`resolve_industry_tile_animation_callback`,
`resolve_industry_tile_animation_callback_with_world`,
`trigger_newgrf_industry_animation_with_world_and_extra`,
`resolve_industry_tile_cargo_acceptance_callback_with_world`,
`apply_industry_tile_shape_callback_for_build`,
`advance_industry_tile_randomisation_from_visits_with_catalog_and_world`,
`resolve_industry_tile_random_trigger`
(`crates/openttdrs-core/src/newgrf_callback.rs`).

AirportTile animation uses `trigger_newgrf_airport_tile_animation`,
`trigger_newgrf_airport_animation_for_station` and
`step_newgrf_airport_tiles` (`crates/openttdrs-core/src/map/station_tile_anim.rs`).

## Por feature

Corrección de la fila `Industry tiles (09)` en este corte (`bd613e2a`, sobre
`67ef8101`): además de
los tres eventos ya descritos, `CargoDistributed` se dispara tras una
transferencia efectiva y `ConstructionStageChanged` se dispara al crear una
industria (con `var 18 |= 0x100`) y después de cada cambio de etapa. Ambos
call sites usan el contexto parent/PSA de la industria; la pasada visual CB26/
CB27 sigue separada. La aceptación exacta de carga de teselas también se evalúa
en runtime: CB2C selecciona los tres slots locales y CB2B sus cantidades, y la
tabla resultante alimenta la cobertura de estación y `unload_vehicles`. La API
legacy sin mundo mantiene su fallback explícito.

Precisión TileLayout base (2026-09-09): las referencias abreviadas de las
filas de estaciones, road stops, casas, objetos, industrias y AirportTile a
“sprites base” como fallback quedan acotadas. Los IDs base planos
`3924`/`3981`/`4000` (bare/grass/rough) se conservan y materializan sólo como
ground, con NFO `64×31` y ancla `-31,0`; agua `4061`, BUILD, los demás base,
paletas directas/custom y selectores dinámicos siguen usando fallback atómico.
Esto no completa el compositor global ni los contratos parent/child de #326.

| Feature | CBID (ejemplos) | Estado | Notas |
|---|---|---|---|
| Stations (`04`) | `0x24` `CBID_STATION_BUILD_TILE_LAYOUT` | **soportado** | Call site: construcción `apply_station_build_tile_layout_callback` |
| Stations | `0x13` `CBID_STATION_AVAILABILITY` | **parcial runtime** | Máscara Action0 `0x0B`, Action3→Action2 y call site query+execute de `PlaceRailStation` / `PlaceRailStationArea`; la ruta de compra ya construye el scope sin estación (`0x40`/`0x41`/`0x46`/`0x47`/`0x49=0x02110000`, `0x42=0`, `0x43=GetCompanyInfo`, `0x44=2`, badges `0x7A` y fecha `0xFA`) y usa la compañía/fecha reales del `GameState`. Para una estación existente, `apply_station_availability_callback_at_with_catalog_and_world` comparte el contexto map-aware del renderer (`0x40`–`0x4A`, `0x5F`, terreno, carga, vecinos `0x66`/`0x67`/`0x68`/`0x6A`/`0x6B`, badges, parent TownScope y `7C`); la API legacy sin catálogo conserva el fallback map-aware y writeback. Siguen faltando strings y scopes completos de `BaseStation`/aeropuerto; los sonidos de animación y fechas del text stack tienen cortes propios (#443/#444). |
| Stations | `0x14` `CBID_STATION_DRAW_TILE_LAYOUT` | **parcial runtime** | Bit `DrawTileLayout` de Action0 `0x0B`; el renderer lo ejecuta por tesela antes de elegir la vista Action1/3 y conserva el eje. Los layouts `TileSeq` completos se resuelven por Action3/2→Action1, reemplazan el suelo, emiten parents `M(...)` y children relativos después de la catenaria y comparten fingerprint de registros `7D`/`0x100`; en plano el ground conserva el pase `DrawGroundSprite` y en pendiente queda child de `FOUNDATION_LEVELED`, mientras BUILD entra al compositor global. Sprites base, paletas custom y layouts incompletos usan fallback vanilla atómico. Faltan scope/regs persistentes de `BaseStation`, layouts 16-bit/invalidación exacta y scopes de aeropuerto; los sonidos de callbacks de animación están cubiertos por #443. |
| Stations | Action2 var `0x7A` (badges) | **parcial runtime** | Action0 prop `0x1F` conserva la lista `ReadBadgeList` (índices WORD), la tabla local se resuelve contra `GlobalVar 0x18` y `badge_catalog`, y el contexto catalog-aware del renderer devuelve presencia (`0`/`1`) o `UINT_MAX` para una entrada no resoluble, igual que `GetBadgeVariableResult`. La API legacy sin spec/catálogo mantiene el sentinel y queda documentada como limitación de contexto; faltan los scopes completos de `BaseStation`. Los sonidos de animación de estación están cubiertos por #443. |
| Stations | Action2 parent `TownScopeResolver` | **parcial runtime** | Las rutas catalog-aware que reciben el mundo prefieren ahora la asociación nativa `BaseStation::town` conservada en `Station::town_id`; si falta o el ID no existe, seleccionan el pueblo más cercano con `(distancia Manhattan, town.id)`. Copian las variables de `TownScopeResolver` modeladas y cargan el PSA `7C` por GRFID. El renderer y los triggers/scheduler de animación con pools de mundo usan este contexto; APIs legacy sin pueblos mantienen parent vacío. Variables de TownScope no representadas y asociación nativa en estaciones nuevas siguen pendientes. |
| Stations | `0x149` `CBID_STATION_LAND_SLOPE_CHECK` | **parcial runtime** | Bit `SlopeCheck` de Action0 `0x0B`; Action3→Action2 por tesela en query+execute de `PlaceRailStation` / `PlaceRailStationArea`, antes de mutar. `param1` conserva slope+orientación; `param2` andenes/longitud/offsets. `FAILED`/`0x400` permite en GRF ≥8 y se aplica la inversión de bit 10 para GRF <8. Los resultados de rechazo conservan diagnóstico efímero: `0..0x3FF`/`0x40F` llegan al HUD como texto Action4/Action13 y `0x402..0x408` usan los mensajes estándar localizados; `0x401`/desconocidos mantienen fallback genérico. Faltan scope de estación/vecinos completos y el contexto lingüístico completo del text stack; parámetros, choice-lists simples y fechas deterministas tienen renderer explícito (#442/#444). |
| Stations | CB149: scope de compra | **implementado en preflight** | La ruta map-aware materializa `0x40`/`0x41`/`0x46`/`0x47`/`0x49=0x02110000`, `0x42=0`, `0x44=2`, `0x43=GetCompanyInfo` con la compañía/color reales, badges `0x7A` y fecha relativa `0xFA`. Query y execute comparten el contexto de `GameState`; la API legacy conserva fallback vanilla. Variables que requieren una estación creada (`0x45`, vecinos `0x68`/`0x6A`/`0x6B`) siguen fuera del preflight. Ver [CB149 purchase scope #441](newgrf-station-cb149-purchase-scope-441.md). |
| Stations | `0x140`–`0x142` anim | **parcial runtime** | Action0 `0x13`/`0x16`–`0x18`, frame `m7` por tesela y conjunto activo persistido en JSON. CB140 cubre `Built`/`TileLoop` por tesela, `NewCargo`/`CargoTaken` y `AcceptanceTick` (`TA_WHOLE`, cada 250 ticks escalonado por StationID), y `VehicleLoads`/`VehicleArrives`/`VehicleDeparts`/`PathReservation` de tren en la plataforma. `VehicleArrives` se emite al abrir el `BeginLoading` local; `VehicleDeparts` se emite antes de mover tras cierre de carga, descarga o espera de horario; `PathReservation` sólo se emite al pasar una tesela de estación de no reservada a reservada, como `HasStationReservation` upstream. `NewCargo` sale de transferencia, distribución industrial y producción de pueblo; `CargoTaken` sólo se emite al vaciar ese cargo de la estación, como upstream. `param2` usa ordinal en byte bajo y CTT Action0 GlobalVar `0x09` (o fallback de versión) en el alto. CB141/CB142 avanzan con `2^speed`, usan var `4A` también en la caché y hacen writeback `7C`; los bits 8..14 de CB140/CB141/CB142 se capturan como `(GRFID, local_id)` y llegan al catálogo de sonidos en las rutas con `GameState` (#443). El contexto de tesela materializa vars `0x44` (estado PBS `2/4/7`), `0x45` (continuación de vía en vecinos), `0x46` (posición centrada), `0x47` (spec centrado homogéneo) y `0x49` (plataforma respetando eje), las consultas vecinas `0x66`/`0x67`/`0x68`/`0x6A`/`0x6B` por parámetro con wrap y sentinels de identidad, además de carga `60`–`65`/`69` con CTT/versión. `0x61` devuelve cero hasta el primer intento de carga (`last_speed != 0`) y `0x63` sólo consulta períodos cuando existe cola de packets (`HasData`). `69` conserva y rota los cuatro flags de estado de `GoodsEntry`, y las reservas se sincronizan al bit `m6` nativo. La aceptación de `65` usa el catchment vivo para los cargos modelados cuando el caller aporta el pool de industrias, y conserva el fallback estático en APIs legacy. Faltan scopes completos de `BaseStation`, aeropuerto y el callback genérico ambiental. |
| Vehicles (`00`–`03`) | `0x12` `CBID_VEHICLE_LOAD_AMOUNT` | **parcial runtime** | `vehicle_load_unload_speed` ejecuta el callback para carga gradual con `param1=0`; un byte no nulo sustituye `EngineInfo::load_amount`, mientras `CALLBACK_FAILED`, cero, resultado fuera de rango, máscara ausente o GRF ausente conservan la propiedad base y escriben `7C` del vehículo |
| Vehicles (`00`–`03`) | `0x11` `CBID_VEHICLE_LENGTH` | **parcial runtime** | `vehicle_unit_length` ejecuta CB11 con `param1=param2=0` sólo para GRF < 8; convierte el acortamiento `0..7` a longitud `8−shorten`, conserva `CALLBACK_FAILED`/resultados inválidos y usa `shorten_factor` como fallback. Para GRF ≥ 8 la fuente correcta es la propiedad `0x21`/`0x23` mediante CB36, sin rescatar CB11 si falla. `ConsistChanged` vuelve a evaluar la longitud de cada unidad NewGRF y corrige cadenas importadas antes de sumar la geometría; faltan callbacks avanzados y las APIs legacy sin catálogo |
| Vehicles (`00`–`03`) | `0x15` `CBID_VEHICLE_REFIT_CAPACITY` | **parcial runtime** | `resolve_vehicle_current_refit_capacity` aplica CB15 sólo cuando el cargo actual difiere del cargo Action0 o hay un subtipo activo, salvo que `NoDefaultCargoMultiplier` fuerce la consulta también para el cargo por defecto; trata su resultado como capacidad final, sin volver a aplicar el multiplicador de CargoSpec. La decisión tiene prioridad sobre CB36 en `ConsistChanged`, autoreemplazo, piezas articuladas, refit manual y auto-refit de estación; el refresco recalcula también la suma visible de la cabeza del consist. `CALLBACK_FAILED` cae a Action0/CB36 y conserva cero como resultado válido. Faltan la selección completa de subtipos, la capacidad secundaria de aeronaves, el balanceo completo de consist y las APIs legacy sin catálogo |
| Vehicles (`00`–`03`) | Action0 flags de motor (`0x27`/`0x1C`/`0x17` + `0x30`/`0x27`/`0x21`) | **parcial runtime** | El parser y el catálogo conservan las máscaras nativas para trenes, carretera, barcos y aeronaves. `NoDefaultCargoMultiplier` alimenta CB15; `NoBreakdownSmoke` suprime sólo el FX de humo de avería en el puente de eventos del cliente, manteniendo el SFX. `SyncReliability` resuelve la cadena de variantes y `NeedsServicing` usa esa misma fuente al comparar intervalos porcentuales. `NoNews`, `NoPreview` y `JoinPreview` quedan preservados sin efecto hasta modelar el ciclo de disponibilidad/previews. |
| Vehicles (`00`–`03`) | `0x15E` `CBID_VEHICLE_REFIT_COST` | **parcial runtime** | Action0 conserva `refit_cost` (tren `0x1C`, road `0x1A`, barco `0x13`, aeronave `0x15`) como fallback. El callback recibe `CargoClass`/subtipo/CTT local en `param1`, devuelve factor signed de 14 bits y bit 14 de autorefit; el factor usa el índice de precio correcto y se duplica en trenes. Refit manual, órdenes de depósito, órdenes de estación manual/auto y cálculo de autoreplace cobran por unidad y rechazan fondos insuficientes de forma atómica. En la estación el call site exige el bit 14 como `HandleStationRefit(auto_refit=true)`; la selección filtra `next_hop`, conserva packets ya encaminados y balancea la capacidad efectiva por unidad del consist. Faltan las reservas nativas al vehículo, la carga parcial/retorno, el permiso aplicado a cadenas articuladas completas, GUI y APIs legacy sin catálogo |
| Vehicles (`00`–`03`) | Action0 cargo por defecto/CTT (`0x15`/`0x10`/`0x0C`, `0x2C`–`0x2D`, `0x24`–`0x25`, `0x1E`–`0x1F`, `0x1D`–`0x1E`) | **parcial runtime** | El parser conserva los índices locales y la aplicación los traduce por la CTT GlobalVar `0x09` y `CargoSpec`, incluidos cargos custom; `EngineDef` conserva default, inclusión y exclusión. La compra, sprites por carga, refit y autoreplace consultan esas listas, y la UI muestra nombres custom. Las clases `allowed`/`disallowed`/`required` se parsean para los cuatro features y filtran refit por `CargoSpecDef::classes`, con XOR de `refit_mask` y CTT como capa final. `CBID_VEHICLE_CUSTOM_REFIT` (`0x163`) ya recorre el universo de cargos con `param1=CargoClass`, `param2=CTT local`, y aplica 0/1/2/`CALLBACK_FAILED` en refit manual, órdenes y autoreplace. La frontera ejecutable incluye el slot 63 (`NUM_CARGO=64`); quedan GUI/variables ilimitadas, propiedades económicas y otros callbacks avanzados. |
| Vehicles (`00`–`03`) | `0x16` `CBID_VEHICLE_ARTIC_ENGINE` | **parcial runtime** | `decode_vehicle_articulated_part` implementa la codificación upstream de 8 bits (GRF < 8: `0xFF`/bit 7) y 15 bits (GRF ≥ 8: `0x7FFF`/bit 14); `resolve_vehicle_articulated_part_callback` ejecuta el callback con `index` en `param1`, hace writeback de `7C` y devuelve el id local más el espejo. La compra y el autoreemplazo de trenes, buses, camiones y tranvías materializan la cadena hasta el terminador, enlazan `prev_unit`/`next_unit`, conservan los vagones/unidades del jugador y resuelven el catálogo activo. El movimiento vial procesa sólo la cabeza, persiste su historial de teselas y sincroniza las unidades generadas (incluido el estado oculto de depósito y separaciones de varias teselas); cada unidad conserva el bit de espejo y el renderer consulta la vista invertida, las crea como children de la cabeza y el índice de tráfico no las cuenta como vehículos independientes. Action0 y Action3 de vehículos aceptan ahora `ExtendedByte` (IDs locales hasta 14 bits), y esos IDs se conservan en el catálogo y la resolución runtime. Los grupos Action3 con bit de wagon override conservan la cadena de motores anterior y se resuelven por cargo/default para cada unidad cuyo GRFID coincide. Los Action2 deterministas `0x82/0x86/0x8A` ya consultan `parent_vars`, los random `0x83` usan `parent_random_bits` y `0x84` resuelve offsets relativos en ambos sentidos, incluido el tramo especial que empieza en el primer vehículo contiguo con el mismo motor; el constructor del contexto de consist alimenta el padre inmediato, la cadena firmada y ese tramo. Variable `61` puede consultar var `62` con un segundo offset relativo del vehículo seleccionado y var `0x60` cuenta los IDs locales presentes desde esa unidad; las variables de badges `0x64`/`0x65`/`0x7A` se traducen mediante GlobalVar `0x18`, y `0x65` consulta el tipo de vía de la tesela; siguen pendientes los callbacks avanzados. |
| Vehicles (`00`–`03`) | `0x10` `CBID_VEHICLE_VISUAL_EFFECT` | **parcial runtime** | `resolve_vehicle_visual_effect_callback` ejecuta el callback con `param1=param2=0`, normaliza bits de tipo (vapor/diésel/chispa) y `VE_DISABLE_EFFECT`, conserva offset/bit de potencia en `VehicleVisualEffectSpec` y escribe `7C`. La propiedad Action0 (`train 0x22`, `road 0x21`, `ship 0x1C`) se conserva en el catálogo y actúa como fallback cuando el callback falla. La ruta estándar comparte la emisión vanilla para trenes, carretera, barcos y aeronaves cuando el modelo lo solicita, aplicando offset `0..15`, dirección invertida y filtros de velocidad/estado; `VE_DEFAULT` no ferroviario queda desactivado. Faltan sprites locales, consist visual completo y potencia de vagones. |
| Vehicles (`00`–`03`) | `0x160` `CBID_VEHICLE_SPAWN_VISUAL_EFFECT` | **parcial runtime** | Cuando CB10 selecciona un modelo avanzado, `resolve_vehicle_spawn_visual_effect_callback` ejecuta Action2 con RNG, hace writeback de `7C`, decodifica cantidad, `auto_center`, `auto_rotate` y los cuatro registros `0x100..0x103` como tipo + offsets signed X/Y/Z. El renderer compartido materializa los tipos vanilla `F1`/`F2`/`F3`/`FA` para trenes, carretera, barcos y aeronaves como efectos separados; el [ciclo `FA`](vehicle-animation-parity.md) usa los cinco sprites genéricos y `SmokeTick` nativos, rota X/Y según la dirección visual y aplica el centro de unidades cortas; un modelo reservado/desactivado o `CALLBACK_FAILED` no cae a humo vanilla y se suprimen depósitos/túneles/puentes/vehículos ocultos o detenidos. Faltan sprites locales de GRF, semántica completa de consist y la proyección exacta de offsets en todas las escalas. |
| Vehicles (`00`–`03`) | `0x31` `CBID_VEHICLE_START_STOP_CHECK` | **soportado** | Call site: `toggle_vehicle_running_checked`; deniega → `NewGrfCallbackDenied` |
| Vehicles (`00`–`03`) | `0x32` `CBID_VEHICLE_32DAY_CALLBACK` | **parcial runtime** | El barrido económico escalonado conserva `day_counter` y ejecuta el callback al inicio y cada 32 días por unidad; decodifica los bits de randomización/paleta y expone los bits desconocidos para diagnóstico. El trigger `Callback32` persiste, consume la máscara del grupo Action2 activo, conserva los 16 bits nativos de `random_bits` y reseedea los bits declarados de forma determinista. `trigger_vehicle_randomisation_chain` propaga `NewCargo`/`AnyNewCargo`, `Depot` y `Empty` por `prev_unit`/`next_unit` con la palabra base correcta. La simulación conecta `NewCargo` al primer lote cargado desde industria/estación, `Empty` al vaciado completo del consist y `Depot` al borde de entrada de trenes, barcos, carretera y aeronaves (hangar); la invalidación de paleta incrementa una generación visual que forma parte de la huella de caché. |
| Vehicles | `0x33` `CBID_VEHICLE_SOUND_EFFECT` | **parcial runtime** | Action0 conserva la máscara (bit `SoundEffect`) y el callback recibe `VehicleSoundEvent` en `param1`; los eventos de salida, marcha (`Running`/`Running16`/`Stopped16`), avería, túnel, pago de carga/descarga y despegue/aterrizaje traducen samples globales `0..72` o locales `73+id` a la cola del mixer. `CALLBACK_FAILED` mantiene el SFX vanilla o el `sound_effect` de Action0; id local inválido suprime el sonido como `INVALID_SOUND`. El efecto visual (humo/chispas) resuelve también el callback y los samples locales de vehículos conservan la posición espacial sin quedar sujetos a `sound.ambient`; los motores vanilla conocidos ya seleccionan su muestra específica. Faltan sólo los eventos ambientales y las tablas de sonido fuera del alcance de vehículos. |
| Vehicles (`00`–`03`) | `0x2D` `CBID_VEHICLE_COLOUR_MAPPING` | **parcial runtime** | El callback se consulta cuando Action0 declara la máscara `ColourRemap` (bit 6), conserva el `PaletteID` y el bit de colores de compañía sin mutar el vehículo, y la caché de sprites runtime aplica las paletas `775..790`, el rango 2CC (`SPR_2CCMAP_BASE + primary + secondary * 16`) y crash (`804`). Los mapas Action5 `0x0A` se cargan como tablas de 256 índices cuando están instalados; IDs no materializables permanecen raw. Sigue pendiente la invalidación global en consumidores fuera del renderer de vehículos y la cobertura de scopes/call sites restantes. |
| Vehicles (`00`–`03`) | `0x36` `CBID_VEHICLE_MODIFY_PROPERTY` | **parcial runtime** | `resolve_vehicle_modify_property_callback` ejecuta el resultado signed/unsigned de 15 bits y hace visible `CALLBACK_FAILED`. `vehicle_unit_length` consume las propiedades `0x21` (tren) y `0x23` (carretera) como acortamiento cuando falta CB11. La velocidad efectiva consulta ahora `0x09` (tren), `0x15` (carretera), `0x0B` (barco) y `0x0C` (aeronave) en el controlador de movimiento, pendientes, crucero, adelantamiento y rating de estación, con writeback de `7C`; la ruta de movimiento común y el controlador naval resuelven el motor desde el catálogo activo. En barcos, `Ship::UpdateCache` aplica la fracción de mar/canal después de `PROP_SHIP_SPEED`, igual que `OpenTTD`; la regresión `ship_cb36_speed_is_fractioned_after_callback` evita volver a la velocidad Action0 cuando CB36 es dinámico. La predicción ferroviaria de salida de tesela y la comprobación de señales/depot también resuelven `PROP_TRAIN_SPEED` (`0x09`) desde ese catálogo sobre una copia del vehículo, por lo que un callback reductivo afecta el tick especulativo sin duplicar writeback; `train_tile_prediction_uses_newgrf_speed_property` fija esa diferencia. Las operaciones de depósito y la importación SAV refrescan `ConsistChanged` con el catálogo activo después de acoplar, desacoplar, mover o vender unidades; `attach_newgrf_wagon_refreshes_callback_consist_cache` verifica que capacidad/velocidad/potencia de una cadena NewGRF no quede en la caché vanilla. `ReplaceChain` vuelve a evaluar capacidad CB36 y el multiplicador de cargo inmediatamente al autoreemplazar, incluidas traseras dual-head y unidades articuladas; `autoreplace_applies_newgrf_capacity_before_leaving_depot` fija que no se conserve la capacidad vieja durante el tick de depósito. La capacidad consulta `0x14`/`0x0F`/`0x0D`/`0x0F` (o `0x11` para correo aéreo) al comprar, articular, refitar, autoreemplazar y en cada fase `LoadUnloadStation`, refrescando la suma del consist y las unidades articuladas y conservando resultados válidos iguales a cero. Potencia (`0x0B`/`0x13`), peso (`0x16`/`0x14`) y esfuerzo tractor (`0x1F`/`0x18`) se convierten desde sus unidades nativas y participan del recálculo físico ferroviario y del tick vial con catálogo activo, incluida la comparación de velocidad del adelantamiento; los factores `0x17`/`0x11`/`0x0A`/`0x0B` de compra y `0x0D`/`0x09`/`0x0F`/`0x0E` de explotación se aplican al construir, vender, autoreemplazar, valorar activos y cobrar el coste anual. Las piezas articuladas viales no aportan motor. `CALLBACK_FAILED` conserva la propiedad Action0. Faltan APIs legacy sin catálogo, otras propiedades Action0 y la semántica completa de cadenas articuladas. |
| RailTypes (`06`) | Action3 `RailSpriteType::Depot` (`RTSG_DEPOT`, selector `8`) | **parcial runtime** | `apply_newgrf_rail_signals` conserva un grupo por `RailType`; el renderer consume el bloque relocatable desde `SPR_RAIL_DEPOT_SE_1` en el orden nativo `SE_1`, `SE_2`, `SW_1`, `SW_2`, `NE`, `NW`, resuelve Action2 con variables de tesela/fecha/random y conserva offsets NFO, profundidad y children de `FOUNDATION_LEVELED`. Una vista ausente cae sólo esa capa al sprite OpenGFX. |
| RailTypes (`06`) | Action3 `RailSpriteType::Ground` / `Overlay` / `GroundComplete` (`RTSG_GROUND`, `RTSG_OVERLAY`, `RTSG_GROUND_COMPLETE`; selectores `2`, `1`, `12`) | **parcial runtime** | `spawn_custom_rail_sprite` resuelve los grupos por `RailTrackOffset`, conserva la vista/recorte NFO y aplica `DrawGroundSprite`: en plano registra `ground` y usa la profundidad del pase de suelo; después de `DrawFoundation` registra `child` y materializa `ViewportSortableChild` del cimiento. El overlay PBS reutiliza la misma frontera y el offset vertical de `DrawTrackSprite`. Faltan layouts completos, paletas especiales y la matriz exhaustiva de pendientes/rotaciones. |
| RailTypes (`06`) | Action3 `RailSpriteType::Tunnel` / `TunnelPortal` (`RTSG_TUNNEL`, selector `3`; `RTSG_TUNNEL_PORTAL`, selector `10`) | **parcial runtime** | El parser conserva ambos grupos por `RailType`; en bocas con `UsesOverlay()` el renderer resuelve `RTSG_TUNNEL` por dirección y dibuja la superficie custom con ancla NFO como `DrawGroundSprite`, manteniendo PBS, catenaria y separadores, aunque el grupo de superficie es independiente del portal. La base de césped Action5 `0x17` (`SPR_RAILTYPE_TUNNEL_BASE`) se extrae por `LandscapeType` y slots normal/nieve, y la fachada `RTSG_TUNNEL_PORTAL` se resuelve por dirección con centro NFO como child sortable de esa base; una vista/asset ausente cae atómicamente a OpenGFX sólo para esa capa. Aún faltan pendientes/rotaciones y paletas especiales. |
| Vehicles | `0x16`, `0x19`, `0x1D`, `0x23`, `0x34`–`0x35`, … | **OOS** | Evaluador Action2 listo; sin call sites |
| Houses (`07`) | `0x17` `CBID_HOUSE_ALLOW_CONSTRUCTION` | **soportado** (#266) | Call site: crecimiento físico del pueblo (`try_build_town_house`), antes de reservar el footprint; respeta su máscara y booleano de 8 bits. El resolver recibe la tesela candidata y el `TownScopeResolver` parent real; los grupos Action2 parent escriben `\2psto` al PSA del pueblo por GRFID y el writer puede reemitir `CITY.psa_list`/`PSAC`. |
| Houses (`07`) | `0x150` `CBID_HOUSE_DRAW_FOUNDATIONS` | **parcial runtime** | El renderer evalúa el callback con el scope de casa (etapa, edad, random, pueblo y parámetros GRF) antes de `FOUNDATION_LEVELED`; `CALLBACK_FAILED` conserva la fundación y un resultado cero la suprime, como `ConvertBooleanCallback` upstream. La regresión `newgrf_house_draw_foundations_callback_can_suppress_default` cubre una casa inclinada custom sin parent vanilla. Falta el resto de callbacks de casa y layouts/rotaciones avanzados. |
| Houses (`07`) | Action2 `CBID_RANDOM_TRIGGER` (`TileLoop` / `TileLoopNorth`) | **parcial runtime** | Al expirar `processing_time`, `NewHouseTileLoop` conserva triggers pendientes en `MAP3`, resuelve grupos Action2 alcanzables, consume una palabra global por tesela con grupo Action3 y reseedea sólo `MAP1` bajo la máscara declarada. `TileLoopNorth` comparte el resultado norte en la huella multitile y el contexto hace writeback del PSA del pueblo. El CB1B posterior encola su sonido de animación como tesela ambiental. |
| Houses (`07`) | Action0 `0x1A`/`0x1B`; CB1A/CB1B/CB20 | **parcial runtime (CB1A/CB1B/CB20 + ANIT)** | El catálogo conserva `animation_frames`, estado no-loop/loop (`0xFF` si falta la propiedad) y velocidad limitada a `2..=16`, además de las máscaras nombradas de next-frame, TileLoop y velocidad. Al vencer `processing_time`, CB1B se evalúa tras Action2: la rama no sincronizada consume una palabra sólo al coincidir máscara/flag, y la sincronizada comparte una palabra alta por huella con una baja propia por callback; `0xFD`/`0xFE`/`0xFF`/frame actualizan `MAP7`/ANIT como `ChangeAnimationFrame`. La subsecuencia urbana de `ANIT` se persiste/importa en una cola común, conserva el orden relativo lift/NewGRF y acepta el alias JSON histórico. Durante cada pasada ANIT, CB20 se evalúa antes de la cadencia y limita a `0..=16`; al vencer `2^speed`, CB1A consume `Random()` sólo con `Callback1ARandomBits`, respeta `0xFE`/`0xFF` y el fallback loop/no-loop, y devuelve los cambios de frame a la lista dirty del cliente. CB1A y CB1B separan los bits `8..14` como ID local Action11/Action0, lo encolan con la tesela y el cliente aplica `sound.ambient`/atenuación; `CALLBACK_FAILED` e ID cero son silenciosos. El rollover y la llamada inaugural de obra se cubren por CB1C. |
| Houses (`07`) | `0x1C` `CBID_HOUSE_ANIMATION_TRIGGER_CONSTRUCTION_STAGE_CHANGED` | **parcial runtime (inicial + rollover)** | Al terminar una etapa durante `TileLoop_Town`, cada subtesela de la huella avanza y se invalida; si el bit de máscara CB1C está presente, toma entonces una palabra `Random()` nueva, resuelve el callback con `param2 = 0` y aplica `ChangeAnimationFrame` sobre `MAP7`/ANIT, devolviendo el frame al dirty list del cliente. Después de materializar `BuildTownHouse`, el tick de crecimiento recorre la huella en el mismo orden, toma una palabra global por subtesela declarada y resuelve `param2 = 1` antes de ANIT/dirty. Sus bits `8..14` se validan contra Action11/Action0 y se reproducen como sonido ambiental de tesela; las regresiones cubren frame, RNG, sonido y ambas subteselas. |
| Houses (`07`) | `0x21` `CBID_HOUSE_DESTRUCTION` | **parcial runtime** | Al expirar `processing_time`, después de la randomización/CB1B, el callback se resuelve sin extraer RNG. `CALLBACK_FAILED` o un byte bajo igual a cero conserva y rearma; un resultado no nulo puede venir de cualquier subtile, ubica la parte norte, valida la huella completa y la borra de forma atómica. Cada `DoClearSquare` quita ANIT inmediatamente con la compactación nativa, y la ciudad actualiza población, casas, radio e iglesia/estadio. Las regresiones cubren la llamada desde subtile, ANIT y el fallback fallido. |
| Houses | resto de callbacks `0x1E`–`0x20`, … | **almacenado** | `HouseSpecDef.callback_mask` |
| Houses | Action2 `TileLayoutSpriteGroup` (`TileSeq`) | **parcial runtime** | El catálogo conserva el grafo aunque la casa no tenga callbacks variables. El renderer resuelve la etapa/edad/terreno/random y frame `MAP7` de la tesela, y `0x42` consulta la zona del pueblo cuyo `TownID` está persistido en `MAP2` (con fallback al más cercano en mapas legacy); `0x44`, `0x60`/`0x61` calculan conteos por `HouseID` global y por pueblo desde una instantánea del mapa, y `0x62`/`0x63` consultan información/frame de teselas vecinas con wrap. Cuando el pueblo tiene una fila `CITY.psa_list`, el scope parent copia sus registros `7C` por GRFID para que `0x7C` lea el mismo PSA que OpenTTD. Sustituye `s1`/`s2` cuando el layout es completo y materializa ground, parents y children con cajas `M(...)`, incluyendo la superficie de una fundación nivelada; layouts incompletos, sprites base y paletas especiales mantienen fallback vanilla atómico. El writeback de `7C` está cubierto en CB17 de construcción; faltan el callback de dibujo/tesela, conteos por clase, aceptación de estaciones y layouts 16-bit completos.
| Industry tiles (`09`) | `0x25` trigger, `0x26` next frame, `0x27` speed | **parcial runtime** | `phase_tile_animation` separa el disparador de la pasada visual: `TileLoop` se ejecuta sólo para teselas visitadas, `IndustryTick` al intervalo de producción y `CargoReceived` después de procesar la entrega; CB25 recibe el ordinal correspondiente y la ruta con pools de mundo construye el scope completo de tesela/industria y escribe `\\2psto` parent en `Industry.newgrf_persistent_regs`. CB26/CB27 avanzan sólo teselas activas y respetan `animation_speed`/`animation_frames`. `CargoDistributed` se dispara después de una transferencia efectiva y `ConstructionStageChanged` al construir y cambiar de etapa; ambos usan el mismo contexto parent/PSA. La API legacy conserva el trigger IndustryTick para herramientas antiguas y no puede hacer writeback de una industria ausente |
| Industry tiles (`09`) | `0x2F` `CBID_INDTILE_SHAPE_CHECK` | **parcial runtime** | `prop 0x0E` activa el callback durante `place_industry_spec_def_layout_sandbox`, una vez por tesela del layout y antes de escribir el mapa; `param1=0` y `param2=(creation_type << 8) | layout_index`, con parent temporal que conserva huella, tipo, random y fundador. `CALLBACK_FAILED` cae a `prop 0x0D` (`slopes_refused`) mediante `IsSlopeRefused`; GRF <7 usa el booleano invertido y GRF ≥7 acepta sólo `0x400`. Las regresiones de máscaras, parser y semántica cubren el contrato. Faltan otros tipos de creación, mensajes de error y el call site de generación automática. |
| Industry tiles (`09`) | `0x30` `CBID_INDTILE_DRAW_FOUNDATIONS` | **parcial runtime** | El renderer evalúa el callback con el scope de tesela/industria padre (etapa, random, terreno, pueblo, posición y parámetros GRF) antes de `FOUNDATION_LEVELED`; `CALLBACK_FAILED` conserva la fundación y cero la suprime, igual que `DrawNewIndustryTile` upstream. La regresión `newgrf_industry_draw_foundations_callback_can_suppress_default` cubre una tesela inclinada custom sin cimiento vanilla. Faltan callbacks de sonido, autoslope y scopes avanzados. |
| Industry tiles (`09`) | `0x3C` `CBID_INDTILE_AUTOSLOPE` | **parcial runtime** | `IndustryTileSpecDef` conserva la máscara `IndustryTileCallbackMask::Autoslope`; `raise_land`, `lower_land` y `level_land` ejecutan ahora el callback sólo cuando la pendiente vieja/nueva no es empinada y el máximo absoluto se conserva, siguiendo `TerraformTile_Industry`. `CALLBACK_FAILED` o cero permiten el autoslope; cualquier resultado no nulo deja que la limpieza normal rechace la tesela. El contexto usa la industria viva, asocia por `m2`/huella y escribe de vuelta el PSA `7C`; las regresiones cubren semántica y rechazo. La generación automática aún no invoca este call site. |
| Industry tiles | Action2 vars `0x40`–`0x44`, `0x60`–`0x62`, `0x7A` | **parcial runtime** | El renderer, shape-check, autoslope y los callbacks de animación construyen el scope por tesela con `m3` como random (incluidos triggers), etapa de obra, terreno, zona del pueblo más cercano, posición relativa, frame completo `m3hi`, información/frame/id de teselas vecinas y presencia de badges mediante GlobalVar `0x18`; el scope parent comparte stock/producción/historial de la `Industry` y sus registros PSA. El mismo contexto alimenta vistas planas y layouts `TileSeq`, con caché por fingerprint que ordena los PSA `7C` self/parent e incluye todos los parámetros `7F` del GRF. `0x62` conserva los sentinelas `0xFFFF`/`0xFFFE` y traduce el local del mismo GRF. Faltan el resto de variables específicas del tile, callbacks de sonido y el call site de generación automática. |
| Industry tiles (`09`) | `0x2B` `CBID_INDTILE_CARGO_ACCEPTANCE`; `0x2C` `CBID_INDTILE_ACCEPT_CARGO` | **parcial runtime** | `IndustryTileSpecDef` conserva ambas máscaras y `AcceptsAllCargo`. CB2C se ejecuta primero y desempaqueta tres cargos locales de 5 bits; CB2B desempaqueta tres cantidades de 4 bits. El contexto incluye tesela, industria padre, CTT y PSA con writeback. La cobertura exacta por tesela llega a `station_coverage_at_with_newgrf_and_cargo_catalog` y la descarga real pasa el catálogo `CargoSpec`; labels custom del tile/parent se resuelven aunque falten slots hidratados en un SAV. `CALLBACK_FAILED`/máscara ausente conserva el fallback estático; APIs legacy sin catálogo y scopes restantes siguen pendientes. |
| Industries (`0A`) | `0x28` `CBID_INDUSTRY_LOCATION` | **parcial runtime** (#266) | Call site: `place_industry_spec_def_layout_sandbox` (la variante histórica usa layout 0); respeta el bit `Location`, valida y materializa el layout elegido, carga Action3→Action2, pasa `IACT_USERCREATION` (`param2=2`) y expone el scope de construcción con `0x7A` (badges), `0x80`/`0x81` (TileIndex), `0x82` (pueblo), `0x86` (layout cero-based), `0x87` (terreno), `0x88` (zona), `0x89`/`0x8D` (distancia), `0x8A` (altura), `0x8B` (distancia a agua) y `0x8F` (random). La instancia conserva `selected_layout` uno-based, `random`, fundador, fecha/tipo de construcción, año de última producción y flags para el scope padre y `INDY`; se permiten sólo `FAILED`/`0x400`. Siguen pendientes otros tipos de creación, strings de error GRF y la semántica de callbacks de GameScript |
| Industries | `0x29` `CBID_INDUSTRY_PRODUCTION_CHANGE`; `0x35` `CBID_INDUSTRY_MONTHLYPROD_CHANGE`; `0x14A` `CBID_INDUSTRY_DECIDE_COLOUR`; `0x15F` `CBID_INDUSTRY_PROD_CHANGE_BUILD` | **parcial runtime** | CB29 se ejecuta en el cambio diario de una industria NewGRF y CB35 después de actualizar las estadísticas mensuales; se decodifican `no-op`, halve/double, divide/multiply, increment/decrement, cierre, cambio estándar y set de `prod_level` vía registro `0x100`. CB15F fija el nivel inicial al fundar si el resultado está en `PRODLEVEL_MINIMUM..MAXIMUM`. CB14A se ejecuta al fundar, acepta sólo un resultado con bits 4..14 en cero y aplica el nibble de color; `CALLBACK_FAILED`/resultados inválidos conservan el color sorteado. Los Action2 `IndustryProductionSpriteGroup` v0/v1/v2 se parsean, se conservan y se resuelven a través de Action3→Action2 (incluidos grupos random/variational). Textos y la escala `ProdMultiHandling` siguen pendientes. |
| Industries | `0x3D` `CBID_INDUSTRY_REFUSE_CARGO` | **parcial runtime** | El callback se ejecuta para cada entrada de una procesadora NewGRF después de comprobar que el lote requerido está disponible y antes de retirarlo de las estaciones. `param1=0` y `param2` recibe el índice de cargo local traducido por el label CTT; un resultado no nulo acepta y cero rechaza (OpenTTD invierte `ConvertBooleanCallback`); `CALLBACK_FAILED`, runtime ausente o cargo no traducible conserva la aceptación. La ruta normal de descarga ya materializa `DeliverGoodsToIndustry`: ordena por `DistanceMax`, excluye la industria de origen, recorre destinos hasta agotar la carga o `u16::MAX`, y registra `last_accepted`/`was_cargo_delivered`; los destinos se disparan después de `load_vehicles`, con producción vanilla, CB1 de llegada o diferimiento CB2 exclusivo. La negativa deja intacto el stock de estación y no dispara CB1/CB2 ni `CargoReceived`. Los historiales aceptados y producidos por salida y el monitor runtime `AddCargoDelivery` se actualizan y se reemiten para cargos representables; faltan `exclusive_supplier`/neutral stations, bindings de GameScript, aceptación exacta de estaciones y cargos custom. |
| Industries | `0x14B` `CBID_INDUSTRY_INPUT_CARGO_TYPES`; `0x14C` `CBID_INDUSTRY_OUTPUT_CARGO_TYPES` | **parcial runtime** | Al fundar una industria con runtime Action2, los callbacks se consultan por slot (`param1`, `param2=0`) y reemplazan las listas estáticas de entradas/salidas. `CALLBACK_FAILED`, `0xFF`, valores fuera de 8 bits, cargos no declarados o duplicados terminan la secuencia. En el modo legacy no-unlimited, un `INVALID_CARGO` conserva un hueco `None` en el slot nativo y la consulta continúa, igual que `industry_cmd.cpp`; `newgrf_input_cargo_slots`/`newgrf_output_cargo_slots` mantienen la posición y el procesamiento económico compacta sólo los cargos válidos, preservando el índice estático para tasas y multiplicadores. `prop 0x1A` ya se parsea como `IndustryBehaviour`: con `CargoTypesUnlimited` se recorren hasta 16 entradas/salidas y un cargo inválido termina la secuencia sin crear hueco; las salidas desde el tercer slot se conservan en `newgrf_extra_output_cargos`/`newgrf_extra_produced_cargo` para transporte y SAV. Sin runtime se mantiene el fallback estático. Al reabrir un SAV, las listas efectivas, tasas, multiplicadores y stocks se reatachan al `IndustrySpecDef` activo sin volver a ejecutar callbacks de fundación. La economía procesa todas las salidas declaradas; siguen pendientes cargos custom no representables y rehidratación completa cuando falta su catálogo. |
| Industries | `0x3B` `CBID_INDUSTRY_SPECIAL_EFFECT` | **parcial runtime** | El ciclo nativo de 256 ticks evalúa `PlantFields` (`param2=0`) y `CutTrees` (`param2=1`) con `Random()` en `param1`, escribe de vuelta `7C` y convierte el resultado booleano; `CALLBACK_FAILED` conserva el fallback OpenTTD. PlantFields reutiliza la geometría/RNG de `PlantFarmField` y CutTrees recorre la espiral 40×40, exige la huella terminada, corta el primer árbol adulto y añade 45 unidades al primer output. Las industrias vanilla Farm/FarmTropic/LumberMill respetan los flags equivalentes. `PlantOnBuild` ejecuta 50 intentos en la colocación manual vanilla y NewGRF. Al cargar SAV `<SLV_32`, el afterload limpia los campos huérfanos con `MakeClear(CLEAR_GRASS, 3)`, replanta 50 intentos por industria y marca el remapeo una sola vez; si la definición custom aún no está catalogada, el trabajo queda diferido hasta aplicar la pila NewGRF. Siguen faltando la reatachación económica completa de tipos custom ausentes, escalas/sonidos y goldens tick-a-tick. |
| Industries | `0x01` `CBID_INDUSTRY_PRODUCTION_CARGO_ARRIVAL`; `0x02` `CBID_INDUSTRY_PRODUCTION_256_TICKS` | **parcial runtime** | Los grupos v0/v1/v2 se ejecutan al procesar entradas de estación y en el ciclo de producción; consumen las colas de cargos aceptados, agregan todas las salidas declaradas y transportan salidas adicionales v2 a estaciones. Se respeta `again` con límite de 65536 iteraciones y los valores indirectos `7D` de v1/v2. Faltan el scope completo de industria, `ProdMultiHandling`/escala de cargo, traducción exacta de cargos custom, mensajes y storage SAV nativo de las colas. |
| Industries (cambio de nivel) | `0x29` `CBID_INDUSTRY_PRODUCTION_CHANGE`; `0x35` `CBID_INDUSTRY_MONTHLYPROD_CHANGE`; `0x15F` `CBID_INDUSTRY_PROD_CHANGE_BUILD` | **parcial runtime** | CB29 se ejecuta en el cambio diario de una industria NewGRF y CB35 después de actualizar las estadísticas mensuales; se decodifican `no-op`, halve/double, divide/multiply, increment/decrement, cierre, cambio estándar y set de `prod_level` vía registro `0x100`. CB15F fija el nivel inicial al fundar si el resultado está en `PRODLEVEL_MINIMUM..MAXIMUM`. `CALLBACK_FAILED` conserva no-op y no cae silenciosamente al algoritmo vanilla. Los registros `7C` se escriben en la entidad y su referencia `INDY.psa`/fila `PSAC` se persiste; faltan scopes completos, mensajes y callbacks de tesela. |
| Industries | Scope `0x40`–`0xB4` y callbacks restantes | **parcial runtime** | El scope padre de las teselas expone esperas, distancia al agua, layout seleccionado/posición/dimensiones, cargos/salida, producción mensual, nivel, color aleatorio, contador y random persistente; los valores WORD conservan sus bits altos (`0x8A`/`0x8C`, `0x94`…`0xA5`, `0xAA`). También expone fundador (`0x45`/`0xA7`), fecha absoluta (`0x46`), flags (`0x47`), último año de producción (`0xA9`), entrega (`0xAC`), fecha relativa (`0xB0`), tipo de construcción (`0xB3`) y la última aceptación global (`0xB4`); las variables de cargo `0x6E` devuelven la fecha absoluta del slot. Los callbacks de producción/cambio de nivel conservan registros `7C` en la entidad y el contexto de tesela lee el storage del padre; `INDY.psa`, `STNN.normal.airport.psa`, `CITY.psa_list` y el pool `PSAC` ya se importan, se hidratan sus referencias y se reemiten con índices/256 registros. `INDY.accepted[].history`, `accepted[].accumulated_waiting`, `INDY.produced[].history` y `valid_history` se hidratan, actualizan en entrega/transferencia/barrido/rollover y se reemiten para cargos representables. Siguen pendientes el writeback de callbacks de tesela, la asociación runtime completa GRFID/feature, callbacks PSA de pueblo/casa/objeto y la granularidad completa del scope. `INVALID_OWNER` y cero quedan como fallbacks de saves antiguos. Siguen fuera del modelo los cargos custom no representables; `IndustrySpecDef.callback_mask` conserva callbacks aún no conectados. |
| Industries | `0x22`, `0x37`–`0x3A`, `0x14D`+, … | **almacenado** | `IndustrySpecDef.callback_mask` |
| Airport tiles (`11`) / Airports (`0D`) | Action2 vars `0x41`/`0x42`/`0x43`/`0x44`/`0x60`–`0x62`/`0x7A` + `0x150`/`0x152`–`0x154` | **parcial runtime** / **almacenado** / **OOS** | El renderer resuelve por tesela la posición relativa, terreno, frame, layout padre, random y vecinos con caché por fingerprint; un `TileLayoutSpriteGroup` completo ya conserva el grafo estático tras Action0, sustituye el ground fallback y emite sus entradas BUILD como parents `TILE_SEQ_LINE`/children de pantalla. En plano, el ground materializado conserva `DrawGroundSprite`; en pendiente, CB150 sólo lo vincula a `FOUNDATION_LEVELED`, y el BUILD sigue siendo parent independiente como `AirportDrawTileLayout`/`DrawNewGRFTileSeq`. Action1/3 plano conserva fallback vanilla. Action0 conserva frames/status/speed/triggers y las listas de badges traducidas por GlobalVar `0x18`; `0x42` consulta la zona del pueblo más cercano y `0x7A` devuelve presencia o `UINT_MAX` para un índice local fuera de tabla. En scope padre, `0x7A` usa la misma tabla local del GRF del tile y la lista del `AirportSpec` construido; renderer, CB150 y scheduler llevan ese catálogo, y la caché incorpora sus parámetros parent (#503). También expone `F0` (facilities), `FA` (fecha relativa `WORD`) y `7C`; `\\2psto` parent de CB152/153/154 se persiste ahora en el PSA de aeropuerto y la primera escritura cero no materializa PSAC (#504/#505). Falta la delegación StationScope completa. `CB0x152` se ejecuta para `Built`/`TileLoop`/`NewCargo`/`CargoTaken`/`AcceptanceTick`, recibe el cargo local en `var18` usando la CTT del GRF, `CB0x153` selecciona el próximo frame y `CB0x154` regula la cadencia `2^speed`, con `AnimatedTileList` persistida en JSON y secuencia vanilla como fallback. `AirplaneTouchdown` se conecta al cruce de fases de aterrizaje (y al nodo FTA cuando existe). Siguen pendientes foundations de compositor (`0x150` Action5/rotación de cimiento), rotaciones runtime, paletas base/custom y sonidos (#260) |
| Canals (`05`) | `0x147` sprite offset | **almacenado** | `CanalSpecDef.callback_mask` |
| RoadStops (`14`) | Action2 var `0x7A` | **parcial runtime** | Action0 prop `0x16` conserva índices locales de `ReadBadgeList`; GlobalVar `0x18` traduce la tabla por GRF y los contextos map-aware y de compra devuelven presencia (`1`), ausencia (`0`) o `UINT_MAX` para cada parámetro. Las propiedades bridgeable `0x13`/`0x14` se consumen antes de la lista para no perder ni la metadata ni los badges. |
| RoadStops (`14`) | Action2 parent `TownScopeResolver` | **parcial runtime** | La ruta map-aware prefiere ahora `Station::town_id` (la asociación nativa `BaseStation::town` importada desde SAV) para `0x45`/`0x46`, el parent `TownScopeResolver` y el PSA `7C`; si falta o no existe, usa el pueblo más cercano con el desempate Manhattan/ID determinista. Las APIs legacy sin pool de pueblos conservan parent vacío y los campos/variables todavía no representados siguen pendientes. |

| RoadStops (`14`) | Action0 prop `0x15` | **parcial runtime** | El parser conserva `build_cost_multiplier` y `clear_cost_multiplier` (default nativo `16`), el catálogo los aplica y `PlaceBusStop`/`PlaceTruckStop` usan `GetPrice` con las categorías bus/truck y shift `-4`; la limpieza de una parada custom usa las categorías `PR_CLEAR_STATION_BUS/TRUCK`. El fallback sin spec mantiene el precio vanilla del port. |
| RoadStops (`14`) | Action0 props `0x13`/`0x14` | **parcial runtime** | El parser consume el `ExtendedByte` y conserva hasta seis layouts en `RoadStopSpecDef.bridgeable_info`: `0x13` fija la altura mínima y `0x14` la máscara de pilares no permitidos, con defaults cero del catálogo JSON. Los bytes que exceden los seis layouts se consumen para mantener alineada la siguiente propiedad (`0x15`/`0x16`), y el catálogo/aplicación y JSON los preservan. `PlaceRoadBridge` ya llama al chequeo por tesela y rechaza `min_height=0` o un tablero por debajo de `GetTileMaxZ + min_height`; el compositor mundial de puentes cruza `disallowed_pillars` con la tabla vanilla o custom de `BridgeSpec` (según `has_custom_pillar_flags`) por tipo, pieza y eje, conserva el fallback vanilla y omite el bloque cuando hay intersección. La persistencia y el consumidor visual de la tabla propia están cubiertos por #418/#419; los goldens de captura siguen pendientes. |
| RoadStops (`14`) | `0x13` `CBID_STATION_AVAILABILITY` | **parcial runtime** | Máscara Action0 `0x11`, Action2/3 y call site query+execute de `PlaceBusStop`/`PlaceTruckStop`. El scope de compra sin estación/tesela ya materializa `0x40` (vista), `0x41` (tipo), `0x42=0`, `0x43/0x44` (road/tram traducidos), `0x45=TownEdge<<16`, `0x46=0`, `0x47=GetCompanyInfo` con IA/librea de la compañía activa, `0x49=0`, `0x50=1<<4`, `0xF0=0` (facilities sin entidad) y `0xFA` como fecha relativa saturada a WORD; la ruta de construcción pasa pool y fecha absoluta del calendario antes de mutar el mapa. `CALLBACK_FAILED` o booleano 8-bit no nulo permite. Vecinos, terreno real y variables de carga sólo existen después de colocar la parada y siguen en las rutas de render/animación. |
| RoadStops | `0x140`–`0x142` animación + Action2 random | **parcial runtime** | Action0 `0x0D`/`0x0E`/`0x0F`/`0x10`; CB140 cubre `Built`/`TileLoop`, `NewCargo`/`CargoTaken`, `VehicleLoads`/`VehicleArrives`/`VehicleDeparts` vial y `AcceptanceTick`; CB141/CB142 conservan frame/activo y `7C` por parada. Cada tesela custom creada o recuperada desde JSON tiene spec/frame/activo/random propios, preservados al unir paradas; eventos de vehículo usan la tesela exacta y los de carga/aceptación recorren el stop completo. La ruta Action2 conserva la máscara `0x0D`, CTT/versión, bits de estación (16) + tesela (8), triggers pendientes y grupos random `any`/`all` alcanzables; ejecuta NewCargo, CargoTaken, carga, llegada y salida antes de CB140. El render y el scheduler resuelven Action3/Action2 por tesela con random/triggers, vista/tipo/terreno, road/tram (incluidos tipos externos del catálogo), frame, fecha de construcción `0xFA` en escala relativa, `param[]`, las vars de carga `60`–`65`/`69`, las vars de mundo `45` (zona/distancia a pueblo), `46` (distancia cuadrática) y `47` (propietario/AI/colores), y los offsets `66` (frame misma estación), `67` (land), `68` (info), `6A` (GRFID) y `6B` (id local): nibbles firmados, wrap de mapa y caché por `(var,param)` evitan congelar una variante vecina. `param2` lleva el ordinal del trigger y, para carga, el id CTT (o fallback histórico) en el byte alto. La randomización del scheduler recibe los pools de town/company/industries cuando corre desde `sim_step`; las APIs históricas sin catálogo conservan fallback vanilla, mientras que la ruta explícita `...with_catalog_and_road_types` y el renderer usan tipos externos. `69` conserva y rota los cuatro flags de `GoodsEntry`, mientras `65` usa el catchment vivo con pools de mundo y conserva el fallback estático en APIs legacy. La importación `.sav` ya decodifica `roadstopspeclist`/`roadstoptiledata`, conserva `(GRFID, localidx)`, frame y random por tesela y reata la spec cuando el catálogo NewGRF está disponible; los GRF no instalados siguen siendo no resolubles. |
| RoadStops / Stations | Action2 `TileLayoutSpriteGroup` (`TileSeq`) | **parcial runtime** | Se parsean `type`, ground, origen/extents, children, referencias custom Action1 y los índices de registros. Action3/2 se resuelve por vista, random y variables de la tesela. El renderer materializa layouts de road stops, waypoints y estaciones rail con suelo propio, cajas parent `M(...)`, children relativos y caché por fingerprint, incluyendo pendientes niveladas; el procesador aplica `DODRAW`, offsets de sprite, offsets de cajas/children, `var10` y draw mode `0x100`. Sprites base y paletas custom siguen en fallback vanilla atómico; callbacks avanzados y paletas fuera de la rampa de compañía continúan pendientes. |
| Objects | Action2 `TileLayoutSpriteGroup` (`TileSeq`) | **parcial runtime** | El catálogo conserva el grafo cuando el objeto publica layouts aunque no tenga callbacks variables. El renderer resuelve la tesela del footprint, materializa suelo y secuencia de parents/children con cajas `M(...)`; en plano el ground conserva `DrawGroundSprite`, mientras BUILD entra al compositor global. Consulta `0x42` (fecha), `0x45` (zona/distancia Manhattan) y `0x46` (distancia euclídea al cuadrado), y expone `0x47` (color) y `0x48` (vista) desde la instancia `OBJS`; `0x60`/`0x61`/`0x62`/`0x63` consultan id, random, información y frame de teselas vecinas del mismo footprint, y `0x64` devuelve cantidad/distancia de instancias por tipo. La asociación objeto↔pueblo usa `Object::town` importado o el pueblo más cercano como fallback; cuando existe `CITY.psa_list`, el scope parent copia los registros `7C` del pueblo por GRFID. Los offsets solicitados se cachean por fingerprint de registros. Sprites base, paletas custom y layouts incompletos usan fallback vanilla atómico. La metadata Action0 de animación (`flags` `0x10`, frames/status `0x11`, velocidad `0x12` y triggers `0x13`) se conserva en `ObjectSpecDef` y JSON; el scheduler siembra `AnimatedTileList` por huella, ejecuta CB158/CB15A con el scope real del objeto, respeta la cadencia `2^speed`, looping/non-looping, random bits deterministas y actualiza `m3hi` por tesela sin reiniciar un `0xFF`. CB159 ya se conecta a `Built`, `TileLoop` y `TileLoopNorth`, aplicando `0xFD`/`0xFE`/`0xFF`/frame y `param2` ordinal por huella. CB15B aplica el color de 8 bits al construir y conserva el fallback para resultados inválidos. CB15D se ejecuta durante terraform sobre cada tesela de la huella, con el scope Object/Town real: `CALLBACK_FAILED`/cero permiten autoslope y un resultado booleano no nulo rechaza de forma atómica; pendientes los scopes avanzados, el writeback `7C` propio, conteos por clase/catchment, strings de error y layouts 16-bit completos. |
| Industry tiles | Action2 `TileLayoutSpriteGroup` (`TileSeq`) | **parcial runtime** | El catálogo conserva layouts aunque la tesela no tenga callbacks variables. El renderer resuelve Action2 con etapa, random y parámetros GRF, reemplaza el suelo/agua cuando el layout es completo, y en plano entrega su ground a `DrawGroundSprite`; con foundation queda child, mientras BUILD emite parents/children con cajas `M(...)` sobre la superficie que decide `CB0x30`. Cada pieza se cachea por fingerprint y color de compañía. Sprites base, paletas especiales y layouts incompletos mantienen fallback vanilla atómico; faltan scopes avanzados, callbacks de sonido, generación automática y variantes de animación/layout por etapa. |
| Objects (`0F`) | `0x157` `CBID_OBJECT_LAND_SLOPE_CHECK` | **parcial runtime** | Máscara Action0 `0x15` WORD, Action3→Action2 y call site query+execute de `BuildObject` por tesela. `param1=slope`, `param2=dy<<4\|dx`; el resultado aplica la inversión de bit 10 para GRF <8. Durante construcción el resolver recibe el pueblo más cercano como parent, carga sus registros `7C` por GRFID y persiste `\\2psto` en una copia de `Town` durante el preflight; el execute la conserva sólo después de comprobar fondos. El objeto conserva además town/build date/color/view y las variables de alcance `0x40`–`0x48`, `0x60`–`0x64` durante el render. CB158/CB15A y CB159 ya se ejecutan durante `AnimateTile_Object`/`TileLoop_Object` con velocidad, frame, looping, triggers `Built`/`TileLoop`/`TileLoopNorth`, `param2` ordinal y fallback observables; CB15B decide el color inicial de la instancia con el scope parent. CB15D se evalúa en `raise_land`, `lower_land` y `level_land` después del preflight geométrico: sólo una pendiente vieja/nueva no empinada y con el mismo `TileMaxZ` puede pasar al callback; `CALLBACK_FAILED` o cero autorizan y cualquier otro resultado conserva el estado sin mutarlo. Faltan writeback `7C` propio de tesela/instancia, scopes/vecinos completos, string de error GRF y el fallback de pendiente completo de OpenTTD. |
| Objects (`0F`) | CB157: diagnóstico de ubicación | **implementado en construcción** | `BuildObject` conserva `CALLBACK_FAILED`/`0x400`, inversión de bit 10 para GRF<8, textos locales `0xD000+resultado`, `0x40F` con `regs100[0]` y códigos genéricos. El diagnóstico efímero llega al HUD sin reejecutar el callback; `LocalString`/`GrfString` usan el catálogo expandido y los códigos estándar `0x402..0x408` tienen feedback localizado. Ver [CB157 errors #440](newgrf-object-cb157-errors-440.md). |
| Cargoes (`0B`) | `0x39` `CBID_CARGO_PROFIT_CALC`; `0x145` `CBID_CARGO_STATION_RATING_CALC` | **parcial runtime** | Máscara Action0 `0x1A`, Action3→Action2: CB39 paga cada packet en `unload_vehicles` (`param1=0`, distancia/cantidad/tránsito, multiplicador signed-15); CB145 sustituye el target durante `update_station_ratings` (`param1` tipo histórico de vehículo; `param2` días/espera/velocidad, resultado signed-15). Faltan scopes avanzados y demás CBs. |
| Cargoes (resto) / Types | varios | **OOS** | Sin ejecución de CB en este corte |
| Generic | `0x01` `CBID_RANDOM_TRIGGER` | **parcial runtime** | IndustryTile y Houses tienen call sites; otros features siguen OOS. |

Nota de precisión aeroportuaria (2026-09-07): el picker ya conserva el índice
Action0 exacto e id global al construir, valida sólo las teselas declaradas y
usa offsets directos al persistir/re-hidratar `STNN`. No equivale a rotación
runtime del compositor; el oráculo, regresiones y límites están en
[newgrf-airport-layout-rotation-326.md](newgrf-airport-layout-rotation-326.md).

## Storage

| Tipo | Ciclo de vida | Estado |
|---|---|---|
| Temporal (`7D` / `\2sto`) | Solo durante la evaluación Action2 | Descartado al terminar el ctx |
| Persistente (`7C` / `\2psto`) | Vehículo: `Vehicle.newgrf_persistent_regs` | Writeback tras CB; round-trip JSON save |
| Persistente estación | `Station.newgrf_persistent_regs` | **parcial runtime**: API stateful + JSON round-trip; CB13 map-aware de una estación existente (`apply_station_availability_callback_at_with_catalog_and_world`) escribe `7C` después de evaluar el contexto real, con vecinos/badges/parent cuando recibe catálogo y pools; la API legacy conserva sentinels y CB13 de construcción no puede hacer writeback porque OpenTTD lo evalúa sin estación/tesela |
| Persistente industria | `Industry.newgrf_persistent_regs` | Writeback tras CB de producción, CB25/26/27 y `ResolveRerandomisation` de tesela para `TileLoop`, `IndustryTick` y `CargoReceived` cuando el scheduler recibe pools de mundo; CB25 se dispara en sus eventos reales y CB26/CB27 quedan en la pasada visual de frames activos; reseed parent agregado una vez por footprint; round-trip SAV/JSON, con `INDY.psa`/`PSAC` conservados |
| Persistente pueblo (scope parent de casas/objetos) | `Town.newgrf_persistent_regs` | **parcial**: lectura `7C` por GRFID en Action2, `CITY`/`PSAC` y round-trip SAV/JSON; CB17 y la re-randomización `TileLoop`/`TileLoopNorth` de casas, más CB157 de objetos durante construcción, hacen writeback parent por GRFID (con preflight aislado); callbacks de teselas de industria y su re-randomización (`TileLoop`, `IndustryTick`, `CargoReceived`) ya escriben el parent `Industry`, mientras scopes de otras entidades siguen pendientes |
| Persistente casa/objeto | — | **OOS** como entidad propia; consumen el PSA del pueblo asociado cuando existe |

## Triggers / random

| Pieza | Estado |
|---|---|
| Industry tile `m3` random bits + `m6` triggers (reseed) | **Parcial runtime**: la ruta con catálogo conserva `m3`/triggers por tesela y deja vanilla en no-op; `TileLoop`, `IndustryTick` y `CargoReceived` hidratan/escriben el PSA parent de la industria alrededor de `ResolveRerandomisation`; el fallback histórico sin catálogo sigue disponible para herramientas legacy |
| `ResolveRerandomisation` / Action2 random sprite groups por trigger | **Parcial runtime** (#266): IndustryTile conserva su writeback parent y reseed por footprint en `TileLoop`/`IndustryTick`/`CargoReceived`; Houses resuelven `TileLoop`/`TileLoopNorth`, escriben el PSA de Town y comparten el random norte de la huella. Layouts/variables no random y callbacks de sonido/slope/autoslope siguen pendientes |
| Vehicle/station random Action2 (`0x80`/`0x83`/`0x84`) en resolve de sprites | **Parcial** (eval con `random_bits` de 16 bits; reseed gameplay vía `trigger_vehicle_randomisation_chain`; vehículos consumen `Callback32`, `NewCargo` y `Empty`, y conservan triggers pendientes) |
| RoadStops Action0 `0x0D` + Action2 random | **parcial runtime**: CTT/versión, eventos `NewCargo`/`CargoTaken`/llegada/salida/carga vial, `any`/`all`, reseed de bits base/tesela, JSON y selección visual Action2 dinámica con el contexto persistente. El renderer y los CB140–142 resuelven vars de mundo `45`/`46`/`47`, vars de carga `60`–`65`/`69` y `66`/`67`/`68`/`6A`/`6B` por offset; la randomización del scheduler también usa esos scopes y recibe los pools del mundo en `sim_step`. Spec/frame/activo/random son independientes por tesela en stops compuestos creados, JSON o importados desde `.sav` (`roadstopspeclist` + `roadstoptiledata`). El cliente reproduce los samples `NewGRF` de la cola global y los callbacks de sonido de vehículo cubren salida, marcha, avería, túnel, efecto visual, pago carga/descarga y despegue/aterrizaje; quedan las APIs legacy sin catálogo y GRF ausentes.
| `CBID_RANDOM_TRIGGER` genérico | **Parcial runtime**: IndustryTile y Houses ya ejecutan sus contextos parent en los triggers conectados; otros features siguen OOS |

## Call sites soportados (checklist)

1. Stations CB24 — layout al construir.
2. Vehicles CB31 — start/stop check (+ writeback persistent regs).
3. Vehicles CB11 — longitud efectiva al comprar/refrescar unidades (+ fallback `shorten_factor`).
4. Vehicles CB15 — capacidad de refit en `RefitVehicle` (+ writeback persistent regs).
5. Vehicles CB10 — efecto visual al emitir humo/chispas; el renderer usa el catálogo activo y respeta tipo/desactivación del callback (+ writeback persistent regs).
6. Industries CB28 — location al colocar NewGRF (`place_industry_spec_def_sandbox`),
   con `IACT_USERCREATION`, badges, TileIndex/layout, terreno, pueblo,
   distancias, altura, agua y random; permanecen scopes nativos y errores GRF.
7. Houses CB17 — allow construction durante crecimiento físico (GRF Action0/2/3 cargado + call site).
8. Stations CB13 — availability en query+execute de construcción; sin storage en el scope nulo de OpenTTD.
9. Industry tiles CB25/CB26/CB27 — trigger por evento (`TileLoop`, `IndustryTick`,
   `CargoReceived`) y next-frame/velocidad en la pasada visual de activos
   (FAILED observable).
10. Industry tile trigger → Action2 random group (`resolve_industry_tile_random_trigger`).
11. RoadStops CB13 — disponibilidad al previsualizar y ejecutar `PlaceBusStop`/`PlaceTruckStop`.
12. RoadStops CB140/CB141/CB142 — `Built`/`TileLoop`, carga/retirada de carga, carga/llegada/salida vial y `AcceptanceTick`; scheduler con velocidad/frame, writeback `7C`, CTT en `param2` y JSON round-trip. Cada tesela custom conserva spec/frame/activo/random, incluso tras `JoinStation`; los eventos exactos y de área completa siguen el alcance de `RoadStopTileData`. Action0 `0x0D` + Action2 random reacciona a NewCargo, CargoTaken, carga, llegada y salida con grupos `any`/`all`, bits base/tesela y triggers persistentes. Referencia: `newgrf_roadstop.cpp` / `newgrf_animation_base.h`.
13. Vehicles CB32 — barrido económico escalonado, `day_counter` persistente, palabra de randomización de 16 bits, bits de paleta y trigger `Callback32` con reseed del grupo Action2 activo; `trigger_vehicle_randomisation_chain` cubre la propagación de `NewCargo`/`AnyNewCargo`, `Depot` y `Empty`. Los call sites de carga, vaciado y entrada a depósito de los cuatro tipos ya están conectados; la invalidación de paleta queda representada en la huella de Action2 que consume el renderer.
14. Vehicles CB36 — resolver signed/unsigned, aplicar acortamiento `0x21`/`0x23`, consultar velocidad por clase y capacidad al crear/refitar/articular y durante `LoadUnloadStation`, resolver potencia/peso/TE para los recálculos ferroviario y vial con catálogo, y aplicar factores de compra/explotación en economía, activos y autoreplace; quedan APIs legacy sin catálogo, otras propiedades Action0 y scopes avanzados.
15. Objects CB157 — parcial por tesela de `BuildObject`, desde Action0 `0x15` y Action3→Action2 cargados; query y execute rechazan antes de mutar y aplican la inversión de bit 10 para GRF <8. CB158/CB15A avanzan `m3hi` por tesela desde la lista activa persistida, con cadencia, looping y callbacks observables; CB159 consume `Built`, `TileLoop` y `TileLoopNorth` con `param2` ordinal y resultados `0xFD`/`0xFE`/`0xFF`/frame; CB15B aplica el color inicial válido al construir y deja el fallback ante `CALLBACK_FAILED`/resultado fuera de rango; CB15D se invoca desde el terraform de una huella existente y usa la semántica booleana upstream (FAILED/cero permiten, no-cero rechaza atómicamente), con guardas de pendiente y `TileMaxZ`. Faltan scopes/vecinos, strings de error y fallback completo.
16. Cargoes CB39 — cálculo de pago por packet durante `unload_vehicles`, desde Action0 `0x1A` y Action3→Action2 cargados; `CALLBACK_FAILED` conserva la fórmula base.
17. Cargoes CB145 — target de rating durante el barrido `update_station_ratings`, desde Action0 `0x1A` y Action3→Action2 cargados; `CALLBACK_FAILED` conserva el algoritmo estándar.
18. Stations CB149 — parcial por tesela al construir, desde Action0 `0x0B` y Action3→Action2 cargados; query y execute rechazan antes de mutar, aplican la inversión de bit 10 para GRF <8, conservan el texto de resultados `0..0x3FF`/`0x40F` para el feedback y materializan `0x67[param]` desde la tesela real (offsets firmados, eje Y, wrap, altura/clima/agua). Siguen pendientes scopes/vecinos adicionales y el contexto lingüístico completo; parámetros y choice-lists simples se pueden renderizar con `NewGrfTextContext` (#442).
19. Stations CB14 — layout de tesela al dibujar, desde Action0 `0x0B` y Action3→Action2 cargados; el renderer el aplica antes de elegir la vista NewGRF.
20. Stations CB140/CB141/CB142 — `Built`/`TileLoop`, `NewCargo`/`CargoTaken` y `AcceptanceTick` de área completa (250 ticks escalonada por StationID), y `VehicleLoads`/`VehicleArrives`/`VehicleDeparts`/`PathReservation` ferroviarios por plataforma; scheduler persistido por tesela, velocidad/frame, CTT de cargo en `param2` y var Action2 `4A`.
21. Industries CB29/CB35 — cambios diario/mensual de `prod_level` con decodificación de acciones estándar y callback `0x15F` — nivel inicial al fundar.
22. Industries Action2 `IndustryProductionSpriteGroup` — parseo y resolución Action3→Action2 de versiones v0/v1/v2, incluidos grupos random/variational.
23. Industries CB1/CB2 — consumo iterativo de entradas/salidas y `again` para cargos vanilla representables. CB14B/CB14C conserva ahora los huecos `INVALID_CARGO` del modo legacy y el índice de origen usado por multiplicadores; siguen faltando scopes/escala, cargos custom y persistencia SAV nativa.
24. Industries CB3B — efectos especiales periódicos de campos/árboles y `PlantOnBuild` manual/NewGRF; call sites, fallback y afterload SAV `<SLV_32` implementados. La reatachación económica de tipos custom ausentes, escalas/sonidos y goldens siguen pendientes.

## Residual explícito (no bloquea cierre MVP #266)

Actualización #329-VEHICLE-AIRPORT-005 (2026-09-02): el controlador de la FTA
de aeropuertos recibe ahora el catálogo activo desde
`tick_aircraft_phase_with_catalog`; `finish_takeoff` consulta
`PROP_AIRCRAFT_SPEED` (`0x0C`) mediante CB36 antes de volver a crucero y
reinicia `subspeed`. La API legacy conserva el fallback vanilla pasando un
catálogo vacío. La regresión `finish_takeoff_uses_active_catalog_speed_callback`
cubre la transición de salida desde pista. El resto de propiedades/call sites
de vehículos y los scopes avanzados siguen en estado parcial.

Actualización #329-VEHICLE-ROAD-SLOPE-006 (2026-09-02): el cierre del tick de
carretera propaga el catálogo activo a `sync_road_slope_speed`; la bajada de
`RoadZPosAffectSpeed` consulta `PROP_ROAD_SPEED` (`0x15`) mediante CB36 antes
de aplicar el empuje, manteniendo el límite dinámico del motor. La variante
legacy sigue pasando un catálogo vacío y usa el fallback vanilla. La regresión
`slope_sync_uses_active_catalog_speed_callback` fija el techo NewGRF durante
la corrección de pendiente. El resto de propiedades/call sites viales y los
scopes avanzados siguen parciales.

Actualización #329-VEHICLE-AIRCRAFT-SUBTYPE-007 (2026-09-02): la clasificación
de helicópteros en la FTA y en `AirplaneTouchdown` usa ahora
`EngineDef::is_helicopter` del catálogo activo, con fallback para los IDs
vanilla. Un aeropuerto mixto ya conserva headings heli para motores Action0 con
IDs propios y evita emitir touchdown de ala fija. La regresión
`fta_approach_uses_active_catalog_helicopter_flag` cubre esa entrada; el resto
del runtime de aeronaves y los scopes avanzados permanece parcial.

Actualización #329-VEHICLE-SAV-AIRCRAFT-008 (2026-09-02): el escritor `VEHS`
consulta el catálogo activo para clasificar aeronaves y emite la cadena
helicóptero+sombra+rotor cuando `EngineDef::is_helicopter` procede de Action0 o
NewGRF. La regresión `vehs_uses_newgrf_catalog_for_aircraft_subtype` cubre un
ID local fuera de la tabla vanilla. La serialización aún reconstruye un
encabezado mínimo para cambios estructurales, variables o anidados; los
cambios escalares fijos compatibles se fusionan sobre el cuerpo importado.
Ese residual sigue abierto.

Actualización #329-VEHICLE-SAV-VEHS-009 (2026-09-02): `VEHS` importa también
el cuerpo crudo y una huella de las filas semánticas. Si la huella no cambia,
el ciclo SAV reemite el chunk original byte a byte y mantiene columnas futuras;
una mutación semántica invalida ese cuerpo para evitar exportar posiciones o
velocidades obsoletas. La regresión
`imported_vehs_body_is_reused_until_vehicle_semantics_change` cubre la
reutilización y el fallback canónico. La fusión común conserva ahora columnas
desconocidas cuando sólo cambia un escalar fijo y no cambian filas ni índices;
mutaciones variables/anidadas o estructurales siguen pendientes.

Actualización #329-VEHICLE-SAV-ORDL-010 (2026-09-02): `ORDL` comparte ahora
el snapshot semántico de vehículos. Cuando no cambia ninguna fila, el
exportador reemite la lista de órdenes original y conserva sus columnas
futuras; una mutación de orden o de topología activa el encoder canónico.
La regresión `imported_vehs_body_is_reused_until_vehicle_semantics_change`
cubre la pareja `ORDL`/`VEHS`. La fusión común cubre ahora escalares fijos
compatibles; mutaciones de strings/listas/structs o cambios de filas e índices
siguen pendientes.

Actualización #329-VEHICLE-SAV-TABLES-011 (2026-09-02): `STNN`, `CITY` e
`INDY` también guardan el cuerpo original y su huella semántica. Los ciclos
SAV sin cambios de estaciones, ciudades o industrias conservan columnas
futuras; cualquier diferencia de filas activa la serialización canónica para
evitar datos obsoletos. Los escalares fijos compatibles se fusionan ahora sin
perder columnas futuras; mutaciones variables/anidadas y los demás pools
nativos siguen pendientes.

La tabla de variables relativas conserva el parámetro `ExtendedByte` completo
(WORD, hasta 14 bits) para `61 → 0x60`; los IDs locales superiores a `0xFF` no
se aliasan con el motor vanilla de id cero.

Las listas de badges de vehículos (`0x33`/`0x2A`/`0x26`/`0x24`) y de tipos de
vía (`0x1E`) se traducen por GlobalVar `0x18`. Las variables `0x64`/`0x65`/`0x7A`
ya están disponibles en el contexto Action2: `0x65` selecciona los badges del
RailType/RoadType de la tesela actual y conserva los offsets relativos (`61`).

Actualización #329-VEHICLE-SAV-META-012 (2026-09-02): `PATS`, `ECMY` y `CAPY`
reutilizan ahora sus cuerpos originales cuando las filas conocidas no cambian.
Esto preserva ajustes, contadores económicos y referencias/pagos de carga de
versiones nuevas durante un round-trip; una mutación semántica invalida sólo
ese chunk y activa el writer canónico salvo que sea un escalar fijo compatible,
que se fusiona in-place. Las mutaciones variables/anidadas y los otros pools
SAV todavía requieren trabajo diferencial.

Actualización #329-VEHICLE-SAV-FLEET-014 (2026-09-02): `GRPS` y `ERNW` usan
ahora una huella densa de filas semánticas para reemitir sus cuerpos originales
sin cambios. Se conservan así columnas futuras, huecos de pool y enlaces de
reglas; una mutación de grupo o autorrenovación activa el writer actual y
recalcula las referencias. Los escalares fijos compatibles se fusionan ahora;
mutaciones variables/anidadas y los pools restantes siguen abiertos.

Actualización #329-VEHICLE-SAV-LINKGRAPH-015 (2026-09-02): `LGRP` usa ahora
una huella de registros reconstruidos para conservar headers y columnas
futuras sin cambios; `LGRJ`/`LGRS` siguen reutilizando sus cuerpos runtime
opacos hasta que se registra una arista nueva. La mutación semántica activa el
writer actual y mantiene el grafo válido; los escalares fijos compatibles
pueden fusionarse sin perder columnas futuras, pero jobs/cargodist completos
aún no se ejecutan en Rust.

Actualización #329-VEHICLE-SAV-NGRF-016 (2026-09-02): `NGRF` reemite su cuerpo
original mientras las filas del stack activo no cambian, conservando digest,
paleta y columnas futuras; un cambio de orden, GRFID, versión o parámetro usa
el encoder semántico. El runtime aún necesita resolver archivos no instalados y
fusionar mutaciones variables/anidadas después de cambios parciales.

Actualización #329-VEHICLE-SAV-DATE-017 (2026-09-02): `DATE` reutiliza ahora el
cuerpo original cuando sus cuatro valores conocidos (fecha, tick y dos
palabras RNG) coinciden. Cambiar cualquiera de ellos fuerza la serialización
canónica, manteniendo el reloj válido sin copiar estado obsoleto.

Actualización #329-VEHICLE-SAV-CAPA-018 (2026-09-02): `CAPA` compara ahora la
huella densa de paquetes físicos y reemite el cuerpo original sin cambios,
conservando columnas futuras. Cualquier mutación de paquetes o referencias
activa la serialización canónica y mantiene los enlaces `STNN`/`VEHS` válidos;
las mutaciones variables/anidadas siguen pendientes.

Actualización #329-VEHICLE-SAV-PLYR-013 (2026-09-02): `PLYR` conserva ahora su
cuerpo original cuando las filas semánticas de compañías coinciden. El
exportador mantiene así columnas nuevas de ajustes, economía, libreas y
retrato durante un round-trip sin cambios, y cae al writer canónico si cambia
una compañía o una referencia de autorrenovación. Los escalares fijos
compatibles se fusionan ahora; mutaciones variables/anidadas y headers
estructurales tras una mutación siguen pendientes.

Actualización #329-TOWN-CITY-027 (2026-09-02): el importador `CITY` conserva
ahora la metadata nativa que antes se descartaba (`townnamegrfid`,
`townnametype`, `townnameparts`, flags, ratings, `have_ratings`, unwanted,
metas de crecimiento, exclusividad, layout, estatuas, `valid_history` y texto
de GameScript). `TownScopeResolver` usa los flags importados y expone también
`0x40` (pueblo grande), `0x92`/`0x93` (flags), y `0xAE` (`have_ratings`) con
fallbacks explícitos para saves antiguos. La prueba sintética reproduce la
forma `CITY` de OpenTTD y verifica los escalares y listas decodificados. El
writer canónico pasó a reemitir esta metadata y las listas/structs modelados en
la actualización 029; el passthrough sin mutaciones conserva el cuerpo
original. Persisten las columnas desconocidas, el writeback de PSA y los
consumidores de crecimiento/economía, por lo que #328/#329 permanecen abiertos.

Actualización #329-TOWN-CITY-028 (2026-09-02): `CITY.supplied` y
`CITY.received` ya se decodifican en estructuras tipadas (`cargo` + historial
mensual de producción/transporte y los cuatro contadores old/new max/act por
efecto). Esto evita que el parser descarte los historiales nativos presentes
en SAV reales; una regresión cubre cargos con y sin historial y más de un slot
recibido. El writer canónico los reemite con el formato nativo; antes no se
conectaban esos contadores al cálculo de crecimiento/economía y la
interoperabilidad de ciudades continúa siendo parcial.

Actualización #329-TOWN-CITY-029 (2026-09-02): el writer canónico de `CITY`
reemite ahora la metadata nativa modelada (generador de nombres, flags,
ratings, `have_ratings`, unwanted, metas, contadores, exclusividad, layout,
estatuas, `valid_history` y texto), las listas `supplied`/`received` y
`psa_list`. Las arrays fijas se escriben con los tamaños que exige OpenTTD
(`MAX_COMPANIES` y `NUM_TAE`, con `TAE_NONE` en el slot 0), y una regresión
valida el round-trip de escalares e historiales; un fixture generado se acepta
con OpenTTD 15.3. La caché `cache.population` continúa fuera del writer porque
OpenTTD la reconstruye desde las teselas. Desde #426 el merge SAV también puede
reencuadrar scalars y listas escalares dentro de un struct de cantidad estable,
conservando subcampos desconocidos del cuerpo importado; una mutación de
topología o una lista que crece con schema anidado distinto mantiene el
fallback al header canónico. El writeback de PSA y los consumidores de cargos
custom siguen pendientes.

Actualización #329-TOWN-CITY-030 (2026-09-02, commit `b7429397`): `CITY.received.old_act/new_act`
se hidrata ahora en las ventanas runtime que consulta `UpdateTownGrowth`, y
el rollover mensual mantiene sincronizados los arrays semánticos y el vector
nativo. La producción de casas registra `CITY.supplied` por cargo y actualiza
sus muestras `THIS_MONTH`; los scopes parent de pueblo leen producción,
transporte y porcentaje (`0xBA`–`0xCB`) desde ese historial. La cobertura sigue
limitada a cargos representados y no resuelve todavía mutaciones de PSA ni
columnas anidadas desconocidas.

Actualización #329-TOWN-SCOPE-026 (2026-09-02): casas y objetos materializan
ahora el scope parent de `TownScopeResolver` con las variables conservadas por
el modelo (`0x41`, posición `0x80`/`0x81`, población `0x82`/`0x83`, crecimiento,
radios, ratings, estatuas, cantidad de casas, historial de pasajeros/correo,
entregas de comida/agua y meses de financiación), además de seleccionar `7C`
por GRFID desde `CITY.psa_list`. Los flags/cache de cargos no representados,
writeback de town PSA de callbacks de tesela y scopes completos de estación/aeropuerto siguen
pendientes.

Actualización #329-TOWN-PSA-031 (2026-09-03, commit `bd3ea9c1`): CB17 de
construcción evalúa el `TownScopeResolver` parent real antes de reservar el
footprint. El operador `\2psto` de un grupo Action2 parent escribe ahora el
PSA del pueblo por GRFID y una regresión verifica que no contamine el storage
propio de la casa; el writer puede asignar/reemitir la fila `PSAC` y su
referencia `CITY.psa_list`. El writeback de callbacks de teselas, además de los
callbacks de pueblo restantes, sigue pendiente.

Actualización #329-OBJECT-PSA-032 (2026-09-03, commit `9303cf65`): CB157 de
construcción recibe el pueblo más cercano como `TownScopeResolver` parent y
persiste `\\2psto` por GRFID. Query/preview evalúan sobre copias de pueblos y
el execute sólo conserva la copia después de comprobar fondos; la regresión
cubre writeback, aislamiento por GRFID y rechazo sin fondos. El writeback de
callbacks de teselas y los demás callbacks/scope de objetos siguen pendientes.

Actualización #329-INDTILE-PSA-033 (2026-09-03, commit `47afecd7`): los
callbacks de animación `CB25`/`CB26`/`CB27` de `IndustryTile` ya reciben el
contexto completo de tesela y `IndustryTileResolverObject` parent en la ruta
normal de simulación. `\\2psto` se hidrata desde la industria viva y vuelve a
`Industry.newgrf_persistent_regs` tras cada evaluación; el scheduler conserva
la asociación por `m2`/footprint y la API legacy queda explícitamente sin
writeback. `CBID_RANDOM_TRIGGER` y los callbacks de foundations, sonido,
slope/autoslope siguen pendientes; #329 no se cierra.

Actualización #329-INDTILE-RANDOM-034 (2026-09-03, commit `601e7685`): la
re-randomización `Action2` de `IndustryTile` ya se ejecuta con el parent
`Industry` vivo en la ruta `TileLoop`. El scheduler hidrata el PSA antes de
`ResolveRerandomisation`, persiste `\\2psto` después de evaluar el grupo y
mantiene la asociación por `m2`/footprint incluso cuando varias teselas
comparten una industria. La API histórica sin catálogo/world continúa como
fallback explícito. Siguen pendientes los triggers `IndustryTick` y
`CargoReceived`, además de foundations/sonido/slope/autoslope; #329 no se
cierra por este subconjunto.

Actualización #329-INDTILE-TRIGGERS-035 (2026-09-03, commit `916247a2`): los
call sites económicos de `CargoReceived` y `IndustryTick` dejaron de usar el
fallback vanilla. Cada trigger recorre la huella viva de la industria, hidrata
el PSA parent antes de `ResolveRerandomisation`, conserva los triggers no
consumidos y persiste `\\2psto`; las máscaras `0x83` se agregan y reseedean una
sola vez en `Industry.newgrf_random` después de evaluar toda la huella. La
regresión cubre ambos triggers, el writeback PSA y una huella de dos teselas.
Siguen pendientes foundations/sonido/slope/autoslope, historiales mutables y
cargos custom; #329 continúa abierto.

Actualización #329-INDTILE-SLOPE-036 (2026-09-03, commit `9e01c1a9`): el
parser de `IndustryTiles` conserva `prop 0x0D` (`slopes_refused`) y los bits
de máscara upstream para shape-check (`0x2F`), foundations (`0x30`) y
autoslope (`0x3C`). La colocación NewGRF ejecuta `CBID_INDTILE_SHAPE_CHECK`
por tesela con `IACT_*`/layout en `param2`, parent temporal de industria y la
inversión de booleano anterior a GRF v7; ante `CALLBACK_FAILED` aplica
`IsSlopeRefused` con la pendiente complementaria. `CBID_INDTILE_DRAW_FOUNDATIONS`
ya usa el ID correcto `0x30` en el renderer. El call site de terraformación
para autoslope, generación automática y los callbacks de sonido siguen
pendientes; #329 no se cierra.

Actualización #329-INDTILE-AUTOSLOPE-037 (2026-09-03, commit `fe70a433`): el
callback `CBID_INDTILE_AUTOSLOPE` (`0x3C`) ya participa en el preflight de
`raise_land`, `lower_land` y `level_land`. Se replica la guarda de
`TerraformTile_Industry`: sólo se consulta para teselas vieja/nueva no
empinadas cuyo máximo absoluto permanece igual; `CALLBACK_FAILED` o cero
permiten conservar la industria y cualquier valor no nulo deja continuar la
limpieza genérica. El contexto Action2 usa la instancia viva de `Industry`,
asocia por `m2`/huella y persiste los registros `7C`; las regresiones cubren la
semántica opt-out, el scope parent y la conservación de una industria al subir
una esquina. La generación automática y callbacks de sonido siguen pendientes;
`#329` continúa abierto.

Actualización #329-INDUSTRY-COLOUR-038 (2026-09-03, commit `63d37f04`): el
callback `CBID_INDUSTRY_DECIDE_COLOUR` (`0x14A`) ya se ejecuta después de
inicializar la industria NewGRF y antes de publicarla en `IndustryPool`.
OpenTTD sólo acepta el nibble bajo cuando los bits 4..14 del resultado son
cero; `CALLBACK_FAILED` o un valor inválido conservan el color sorteado. La
evaluación usa el random/variables del parent ya inicializado y persiste sus
registros `7C`; las regresiones cubren resultados válidos, inválidos y la ruta
de colocación. Efectos especiales, cargos dinámicos y generación automática
siguen pendientes; `#329` continúa abierto.

Actualización #329-INDUSTRY-REFUSE-039 (2026-09-03, commit `65682a42`):
`CBID_INDUSTRY_REFUSE_CARGO` (`0x3D`) ya consulta el runtime de cada entrada
de una procesadora NewGRF antes de consumir el lote de estación. El índice
local se obtiene desde la traducción CTT del catálogo; un resultado no nulo
acepta, cero rechaza y `CALLBACK_FAILED` conserva el fallback. La regresión
comprueba `param2`, la inversión booleana y que una negativa deje intacto el
stock y no produzca. La ruta actual sigue acoplada al ciclo de procesamiento:
la entrega directa a la entidad `Industry` y su temporización/monitor de
`DeliverGoodsToIndustry` aún deben modelarse, junto con efectos especiales,
cargos dinámicos, sonido y generación automática; `#329` permanece abierto.

Actualización #329-INDUSTRY-CARGO-TYPES-040 (2026-09-03, commit `389109c1`):
`CBID_INDUSTRY_INPUT_CARGO_TYPES` (`0x14B`) y
`CBID_INDUSTRY_OUTPUT_CARGO_TYPES` (`0x14C`) ya se ejecutan durante la
fundación NewGRF cuando el GRF declara sus máscaras. Cada slot recibe su
`param1`, la tabla CTT valida el índice local y la instancia reemplaza sus
listas estáticas; `0xFF`/`CALLBACK_FAILED` terminan la lista, y el runtime
ausente conserva el fallback estático. Las regresiones cubren los tres slots
de entrada, multiplicadores por índice y la salida vacía. La cobertura sigue
limitada a 3 entradas/2 salidas: `CargoTypesUnlimited`, cargos custom, listas
persistidas en SAV y el procesamiento de efectos/temporización todavía no
están modelados; `#329` permanece abierto.

Actualización #329-INDUSTRY-CARGO-TYPES-041 (2026-09-03, commit `36662249`):
`prop 0x1A` de `Industries` ya se conserva como `IndustrySpecDef.behaviour` y
expone el bit `CargoTypesUnlimited` (`1 << 18`). Los callbacks `0x14B`/`0x14C`
consultan ahora hasta `INDUSTRY_NUM_INPUTS`/`INDUSTRY_NUM_OUTPUTS` (16 slots)
cuando ese bit está activo; las salidas a partir de la tercera quedan en
`newgrf_extra_output_cargos`, y su stock se transporta/exporta mediante el
buffer adicional. Se agregaron regresiones de parseo Action0 y de cuatro
entradas/salidas dinámicas. Esto no cierra el issue: el procesamiento normal
multi-output (rates/matriz por cada salida), slots vacíos legacy, cargos custom
y rehidratación runtime desde SAV siguen pendientes.

Actualización #329-INDUSTRY-CARGO-TYPES-042 (2026-09-03, commit `0fddd2f4`):
la economía ya calcula las tasas de producción y la matriz de multiplicadores
para todas las salidas declaradas. Las procesadoras consumen y depositan cada
slot (incluidos los extras en `newgrf_extra_produced_cargo`), la comprobación
de capacidad considera todos los stocks y `INDY` exporta la tasa/espera de los
slots desde el tercero. La regresión de cuatro entradas y cuatro salidas
verifica 32 unidades por salida en un ciclo. Permanecen pendientes el
historial por salida, GUI/variables de slots ilimitados, cargos custom y
rehidratación runtime completa desde SAV; `#329` continúa abierto.

Actualización #329-INDUSTRY-SPECIAL-EFFECT-043 (2026-09-03, commit `6e3ad37a`):
`CBID_INDUSTRY_SPECIAL_EFFECT` (`0x3B`) ya se evalúa en el ciclo nativo de
256 ticks para `PlantFields` (`param2=0`) y `CutTrees` (`param2=1`), pasando
`Random()` en `param1` y escribiendo de vuelta los registros `7C`. Un resultado
válido usa `ConvertBooleanCallback`; `CALLBACK_FAILED` conserva el fallback
(`Chance16(1,8)` para campos y periodo de 512 ticks para árboles). Los campos
reutilizan `PlantFarmField`; los árboles recorren la espiral 40×40, exigen la
huella terminada, eliminan el primer árbol adulto y agregan 45 unidades al
primer cargo. Esto no cierra #329: faltan `PlantOnBuild`, escalas/sonidos y
goldens integrales.

Actualización #329-INDUSTRY-PLANT-ON-BUILD-044 (2026-09-03, commit `628d1fb9`):
la colocación manual vanilla de `Farm`/`FarmTropic` y la ruta de fundación
NewGRF que declara `IndustryBehaviour::PlantOnBuild` ejecutan los 50 intentos
de `PlantRandomFarmField` después de materializar la industria. Coordenadas,
geometría, cercas, límites climáticos y consumo del RNG global comparten la
implementación de generación/efecto periódico; los campos quedan ligados al
`IndustryID` en MAP2. Falta reproducir el hook de afterload para partidas SAV,
además de escalas/sonidos y goldens tick-a-tick.

Actualización #329-INDUSTRY-PLANT-ON-BUILD-045 (2026-09-03, commit `56aa7858`):
el importador SAV conserva temporalmente la identidad, posición, tipo y tamaño
de las industrias de versiones `< SLV_32`. El afterload se consume una sola vez:
limpia todos los campos legacy como `MakeClear(CLEAR_GRASS, 3)`, ejecuta los 50
intentos de `PlantRandomFarmField` para cada industria con `PlantOnBuild`, vuelve
a asociar los campos al `IndustryID`, marca las teselas para remap y preserva el
RNG global. Las definiciones custom se resuelven al aplicar el catálogo NewGRF;
sin ese catálogo se usa sólo el fallback vanilla y la reatachación económica
completa queda pendiente. Esto no cierra #329: siguen faltando slots vacíos
legacy, cargos custom, historiales/GUI, escalas/sonidos y goldens integrales.

Actualización #329-INDUSTRY-CARGO-TYPES-046 (2026-09-03, commit `9f2ecc31`):
la ruta CB14B/CB14C replica el caso legacy que OpenTTD conserva en
`Industry::accepted`/`Industry::produced`: un `INVALID_CARGO` no aborta ni
desplaza los slots posteriores. El parser deja de filtrar `0xFF`, el catálogo
mantiene etiquetas alineadas y la instancia expone
`newgrf_input_cargo_slots`/`newgrf_output_cargo_slots` con `None` para cada
hueco. El procesamiento usa sólo los cargos válidos y conserva el
`source_index` para tasas y multiplicadores; `CargoTypesUnlimited` mantiene la
semántica estricta de terminar ante un cargo inválido. Una regresión con hueco
en el slot 0 y COAL en el slot 1 verifica la lista visible y el multiplicador
128 del slot original. Esto no cierra #329: cargos custom, rehidratación
runtime SAV, historiales/GUI, escalas/sonidos y goldens siguen pendientes.

Actualización #329-INDUSTRY-SAV-047 (2026-09-03, commit `eaa3473d`):
al aplicar el catálogo NewGRF después de importar un SAV, las filas `INDY` se
vuelven a asociar a su `IndustrySpecDef` mediante `IndustryType` y overrides.
La pasada no ejecuta callbacks de fundación: usa las listas serializadas
`accepted`/`produced`, conserva huecos `INVALID_CARGO`, recompone cargos,
tasas, multiplicadores por índice estático y reubica stocks/fechas de espera.
La regresión cubre una industria custom con hueco en la primera salida y
verifica `newgrf_type_id`, slots, stock, espera aceptada y multiplicador. Si el
GRF o un cargo custom no está instalado se conserva el fallback y la fila
opaca para un intento posterior; #329 sigue abierto por esa ausencia,
`DeliverGoodsToIndustry`, historiales/GUI, escalas/sonidos y goldens.

Actualización #329-INDUSTRY-DELIVERY-048 (2026-09-03, commit `12e6c751`):
la descarga normal materializa `DeliverGoodsToIndustry` antes de contabilizar
la entrega. Las industrias cubiertas se ordenan por `DistanceMax`, se excluye
la huella de origen y se respeta el límite `uint16` de `accepted[].waiting`;
`CBID_INDUSTRY_REFUSE_CARGO` decide cada lote y se actualizan fecha/flag de
aceptación. La producción se difiere hasta después de `load_vehicles`, con
CB1 de llegada, CB2 exclusivo diferido y matriz vanilla sin callback; la
regresión cubre exclusión, fecha, diferimiento y producción. Monitor,
exclusividad/neutral stations, aceptación exacta de estaciones, historiales de
salida y cargos custom siguen pendientes; `#329` continúa abierto.

Actualización #329-INDUSTRY-HISTORY-049 (2026-09-03, commit `a4dba228`):
`INDY.accepted[].history` ya se conecta al runtime. La entrega incrementa el
mes actual y `last_accepted`; el barrido diario acumula waiting y el rollover
calcula el promedio, rota 61 registros nativos y actualiza `valid_history`.
Importación y exportación hidratan/reemiten historial, acumulador y máscara;
las regresiones cubren entrega, rollover, SAV y chunk `INDY`. Los historiales
de producción por salida, monitor/exclusividad y cargos custom permanecen
parciales; `#329` continúa abierto.

Corrección vigente del scope de industrias: en `26a915db`,
`INDY.accepted[].history`, `accepted[].accumulated_waiting`,
`INDY.produced[].history` y `valid_history` ya alimentan el runtime para
cargos representables y vuelven al chunk `INDY` al exportar. Las menciones
anteriores que los describen como sólo conservados en round-trip son
históricas; permanecen parciales los cargos custom y los callbacks que todavía
no tienen call site.

Actualización #329-INDUSTRY-PRODUCED-HISTORY-050 (2026-09-03, commit
`26a915db`): `INDY.produced[].history` se hidrata y se actualiza por salida
durante la transferencia a estaciones o la carga directa. El rollover gira la
ventana nativa completa de 61 registros y el writer reemite los contadores
runtime; la regresión cubre transferencia, rollover e inspección del chunk.
Quedan parciales cargos custom y callbacks sin call site; `#329` sigue abierto.

Actualización #329-INDUSTRY-CARGO-MONITOR-051 (2026-09-03, commit
`036fda1f`): el runtime implementa `_cargo_pickups` y `_cargo_deliveries`
con el layout de bits de `CargoMonitorID`, activación explícita, contadores
saturantes de 32 bits y reset al consultar. La descarga registra porciones
aceptadas por industria y por el pueblo de la estación, y la recogida se
acredita sólo en la entrega final; `GameState` expone las consultas y limpieza.
La API Squirrel/GameScript equivalente, `exclusive_supplier`/neutral stations
y cargos custom aún requieren trabajo.

Actualización #329-INDUSTRY-EXCLUSIVE-SUPPLIER-052 (2026-09-03, commit
`470499ea`): `DeliverGoodsToIndustry` compara `exclusive_supplier` con
`Station::owner` y `station.serve_neutral_industries=false` restringe las
industrias con `neutral_station` a su estación asociada. `STNN.base.owner`,
`INDY.neutral_station` y `INDY.exclusive_supplier` se hidratan y se reemiten
con las referencias nativas; la configuración se conserva en `PATS`, con el
fallback histórico anterior a `SLV_SERVE_NEUTRAL_INDUSTRIES`. Las regresiones
cubren selección de estación, exclusión por compañía y round-trip. El binding
Squirrel/GameScript del monitor, cargos custom, scopes restantes y callbacks
sin call site permanecen parciales.

Actualización #329-SCRIPT-CARGO-MONITOR-053 (2026-09-03, commit
`8be6bbc6`): la fachada `ScriptCargoMonitor` publica los cinco métodos de la
API (`GetTown/IndustryDeliveryAmount`, `GetTown/IndustryPickupAmount` y
`StopAllMonitoring`). Las cuatro consultas devuelven `-1` para una compañía,
cargo o entidad fuera de rango y no activan una clave inválida; los monitores
válidos mantienen reset, saturación y estado efímero nativos. El binding VM
Squirrel/GameScript todavía no existe, ni se modelan cargos custom y scopes
restantes.

Actualización #329-INDUSTRY-SAV-054 (2026-09-03, commit `eb6bd78d`): el writer
de `INDY` reemite las filas `accepted` y `produced` cuyo `cargo_slot` no puede
resolverse con el catálogo vanilla del clima. Se conservan de forma opaca el
slot, waiting/stock, rate, fecha, acumulador y todos los historiales, incluso
cuando el GRF no está instalado; al volver a aparecer el catálogo la pasada de
rehidratación puede asociar la fila sin haber perdido datos. Esto resuelve la
interoperabilidad de round-trip, no la simulación del cargo custom: stocks,
entrega, producción y callbacks siguen fuera del modelo hasta disponer de una
representación dinámica.

Actualización #329-INDTILE-ANIMATION-055 (2026-09-03, commit `c88518c4`):
`IndustryAnimationTrigger` modela `ConstructionStageChanged`, `TileLoop`,
`IndustryTick`, `CargoReceived` y `CargoDistributed`. El scheduler real ya
dispara CB25 sólo para `TileLoop` (visitas), `IndustryTick` (intervalo de
producción) y `CargoReceived` (entrega confirmada); la pasada visual separada
avanza CB26/CB27 únicamente en teselas activas. La regresión evita que un tick
visual active CB25. `CargoDistributed`, `ConstructionStageChanged`, sonido y
los scopes restantes siguen parciales.

Actualización #329-INDTILE-ANIMATION-056 (2026-09-03, commit `aa289076`):
`CargoDistributed` ya tiene call site después de una transferencia efectiva a
estaciones; sólo se dispara cuando `TransportIndustryGoods` devuelve unidades
movidas y conserva el contexto parent de la huella. La regresión comprueba que
la máscara `CargoDistributed` no responde a `IndustryTick`. `ConstructionStageChanged`,
sonido y scopes restantes siguen parciales.

Actualización #329-INDTILE-ANIMATION-057 (2026-09-03, commit `ca2939a7`):
`ConstructionStageChanged` ya tiene call sites en la construcción inicial y en
los cambios de etapa observados por `TileLoop`. La primera llamada conserva el
flag upstream `var 18 |= 0x100`; las transiciones posteriores usan el ordinal
sin extensión. Ambos caminos hidratan el parent/PSA de la industria y tienen
regresión del callback. Quedan sonido, scopes restantes, cargos custom y la
generación automática fuera de este call site.

Actualización #329-INDTILE-CARGO-ACCEPTANCE-058 (2026-09-03, commit `67ef8101`):
las máscaras `0x2B`/`0x2C` de `IndustryTileSpecDef` ya tienen evaluación runtime.
CB2C selecciona tres slots locales de cargo de 5 bits y CB2B sus cantidades de
4 bits, usando el contexto completo de tesela e industria padre, CTT y writeback
de PSA. La tabla exacta alimenta `station_coverage_at_with_newgrf` y el call site
normal de `unload_vehicles`; un resultado cero no cae al proxy genérico de
`Goods`. `CALLBACK_FAILED`, máscara ausente y las APIs legacy mantienen el
fallback estático. La regresión cubre slots/cantidades y aceptación efectiva;
los cargos custom no resolubles, la reatachación económica y callbacks restantes
siguen pendientes, por lo que #329 continúa abierto.

Actualización #329-CUSTOM-CARGO-RUNTIME-059 (2026-09-04, commit `bd613e2a`):
`CargoSpec` conserva el `local_id` del GRF y asigna un ID global estable
(`31..62`) para que producción, aceptación y carga resuelvan
`CargoType::Custom`. Hasta 32 slots atraviesan stocks, packets, cobertura,
pagos, ratings, cargodist, refit y autoreplace cuando el catálogo está instalado.
El SAV nativo todavía no rehidrata esos slots, los cargos `63+` quedan opacos y
la CTT/GUI completa y los callbacks sin call site siguen parciales; una fila sin
`CargoSpec` se conserva para round-trip pero no se ejecuta.

Actualización #329-SAV-GLOBAL-CARGO-060 (2026-09-04, commit `566ce56a`):
la hidratación nativa aplica `SLV_55`: `STNN.goods`, `INDY.accepted/produced`,
`VEHS.common.cargo_type` y `LGRP.cargo` leen slots climáticos en saves legacy
y IDs globales en saves modernos. Los IDs globales `31..62` reactivan
`CargoType::Custom` para stocks, packets, historiales y vehículos aunque el
catálogo no esté instalado; `63+` permanece opaco. El writer convierte saves
legacy al formato moderno de 64 IDs. La semántica de peso, CTT, textos y
callbacks económicos todavía requiere `CargoSpec` y mantiene esta matriz
parcial para cargos sin definición NewGRF.

Actualización #329-SCRIPT-CARGO-MONITOR-061 (2026-09-04, commit `6266171f`):
las cuatro consultas de `ScriptCargoMonitor` aceptan `CargoType::Custom` cuando
el catálogo activo contiene su `CargoSpec`, y rechazan con `-1` los IDs custom
sin spec, como `ScriptCargo::IsValidCargo` de OpenTTD. El monitor conserva el
layout `CargoMonitorID` global de seis bits y registra entregas/recogidas custom
con activación, reset y saturación nativos. La fachada Squirrel/GameScript y
los callbacks económicos dependientes del catálogo siguen parciales.

Actualización #329-CARGO-WEIGHT-062 (2026-09-04, commit `fd573da5`):
la física vial recibe el catálogo de `CargoSpec` y aplica `prop 0x0F` a la masa
cargada antes de calcular potencia efectiva, esfuerzo tractor y aceleración.
Esto cubre cargos custom con peso explícito en buses, camiones y tranvías; el
fallback vanilla permanece para APIs sin catálogo. La masa de consist
ferroviario, el multiplicador `freight_trains` y las propiedades de GUI/CTT aún
no están cerrados.

- Resto de CBs houses / airports / industries / objects (incluidos los huecos que aún no tienen call site), cargo (excepto CB39/CB145). Stations aún requieren scopes completos de `BaseStation`/aeropuerto y el callback genérico ambiental; CB140–142 ya propagan los sonidos propios de tesela al catálogo (#443), y el renderer y el contexto map-aware de CB13 ya resuelven también las consultas vecinas `66`/`67`/`68`/`6A`/`6B` con catálogo. El callback de sonido de vehículo ya cubre salida (incluido `sound_effect` de Action0), marcha, avería, túnel, efecto visual, carga/descarga y despegue/aterrizaje. RoadStops resuelve `45`/`46`/`47`, `60`–`65`/`69` y `66`/`67`/`68`/`6A`/`6B` al renderizar, en CB140–142 y en la randomización con pools de mundo. La importación `.sav` conserva el mapeo nativo `(GRFID, localidx)` y el estado de cada tesela; la API legacy sin catálogo mantiene fallback vanilla y un GRF ausente no puede reatajarse a una vista ejecutable.
- Scopes parent determinista/random, offsets relativos básicos, el tramo especial del primer vehículo contiguo con el mismo motor, la consulta `61→62` con segundo offset, el conteo `61→60` y los badges de vehículo/vía `0x64`/`0x65`/`0x7A` ya están cubiertos mediante GlobalVar `0x18`; los scopes parent de casa y objeto ya reciben el PSA del pueblo por GRFID cuando `CITY.psa_list` los asocia. Siguen pendientes los scopes parent completos de estación/industria y variables de casa/objeto que no sean ese storage.
- Storage persistente de industria/aeropuerto/pueblo: `INDY.psa`, `STNN.normal.airport.psa`, `CITY.psa_list` y `PSAC` se importan, hidratan sus referencias y exportan para los registros `7C` conocidos; casas y objetos leen el PSA del pueblo desde su scope parent y CB17/CB157 de construcción ya hacen writeback por GRFID. Los callbacks CB25/26/27 y la re-randomización de `IndustryTile` también escriben el PSA de la industria en `TileLoop`, `IndustryTick` y `CargoReceived`; siguen pendientes la invalidación tras mutaciones y los callbacks PSA de pueblo restantes. CB140–142 y el CB13 map-aware de estación preservan `7C` junto con las variables de tesela y vecindad modeladas, y los sonidos de animación se encolan por `(GRFID, local_id)` (#443); todavía faltan áreas completas de `BaseStation` y el callback genérico ambiental. CB14 aún no aporta el layout 16-bit exacto; CB149 ya materializa el scope de terreno `0x67` durante la construcción, pero aún no aporta el resto de scopes/vecinos ni strings GRF.
- Goldens tick-a-tick vs OpenTTD 15.3 para todos los features.
- CB31 de vehículos ya conserva el motivo textual: GRF v7/v8 clasifican
  `0..0x3FF` como `0xD000 + resultado`, `0x40F` como `regs100[0]` y los
  valores desconocidos como `GenericDenied`; la API booleana de comandos aún
  expone `NewGrfCallbackDenied`, por lo que localización, expansión de
  controles y serialización del mensaje siguen pendientes. Evidencia:
  [newgrf-vehicle-start-stop-431.md](newgrf-vehicle-start-stop-431.md).
- Action4/Action13 decodifica controles NFO básicos antes de indexar el
  catálogo (`0x01`, saltos, referencias `0x81`, glifos y controles
  extendidos); parámetros y choice-lists simples se materializan mediante un
  contexto explícito, mientras fecha, plural/gender/case y el text stack
  activo completo siguen parciales. Evidencia:
  [newgrf-text-control-codes-432.md](newgrf-text-control-codes-432.md).

Actualización #329-CARGO-TRAIN-WEIGHT-063 (2026-09-04, commit `b32b87f4`):
`ConsistChanged` suma `CargoSpec::weight` por unidad cargada y actualiza
`cached_weight_t` y `cached_max_te_n` para la cabeza del tren después de
`LoadUnloadStation`. El catálogo activo se propaga tanto a motores vanilla como
a vagones NewGRF y cargos custom; la física ferroviaria usa esa masa en
aceleración y esfuerzo tractor. El refresh se hace después de cargar para no
alterar el lookahead de señales; `freight_trains`, CTT completa y otros
settings/propiedades económicos permanecen parciales.

Actualización #329-CARGO-FREIGHT-SETTING-064 (2026-09-04, commit `15c8bfcf`):
el setting `vehicle.freight_trains` se persiste en `GameState`/JSON y en
`PATS` como `UINT8`, con rango `1..=255`, default 1 y frontera de compatibilidad
`SLV_39`. El peso ferroviario aplica el multiplicador sólo cuando la
`CargoSpec` activa marca `is_freight`; las cargas no freight conservan su peso
normal. Todos los call sites de reconstrucción de consist y el refresh posterior
a carga/descarga reciben el valor persistido. La toolbar expone presets, pero la
edición arbitraria tipo slider, la CTT completa y los demás settings económicos
aún no tienen paridad.

Actualización #329-CARGO-FREIGHT-UI-065 (2026-09-04, commit `5e0938ff`):
`SetFreightTrains` valida y aplica el setting en runtime, reconstruyendo todos
los consist ferroviarios sin modificar el mapa. Ajustes muestra y cicla los
presets `1/2/4/8/16/32/64/128/255`, sincronizados con `GameState`; quedan
pendientes el control avanzado de valores arbitrarios y la UI del resto de
settings.

Actualización #329-CARGO-CTT-066 (2026-09-04, commit `b25a2362`):
`local_cargo_id_with_catalog`/`cargo_from_local_id_with_catalog` invierten la
CTT usando el label real del `CargoSpec`, incluidos cargos custom. Las vars de
carga `60`–`65`/`69` de estaciones y paradas viales recorren esos cargos cuando
el contexto de mundo lleva el catálogo activo; las APIs legacy siguen usando
el fallback sin catálogo. Los callbacks de animación, `AirportTiles`,
industria y variables ilimitadas todavía necesitan la misma propagación, por
lo que #329 continúa abierto.

Actualización #329-CARGO-CTT-067 (2026-09-04, commit `7782568d`): las rutas
runtime de CB140–142 para estaciones ferroviarias y waypoints reciben el
catálogo `CargoSpec` activo. `NewCargo`/`CargoTaken` codifican `param2` mediante
la CTT del GRF, y el contexto Action2 de cada tesela publica las variables
`60`–`69` con ese mismo catálogo; construcción, carga de vehículos, eventos de
economía y `TileLoop` usan las variantes catálogo-aware. La regresión `TOFU`
comprueba el índice CTT local 6 en toda la plataforma. AirportTiles, industria
y GUI/variables ilimitadas permanecen pendientes.

Actualización #329-CARGO-CTT-068 (2026-09-04, commit `9606544b`): los
callbacks `CB152` de `AirportTile` que se disparan sobre una estación reciben
el catálogo global de `CargoSpec`; `NewCargo` y `CargoTaken` invierten labels
custom mediante la CTT para `param2`, y la construcción/descarga usa esa ruta
catalogue-aware. `CB153`/`CB154` conservan el mismo contexto de spec y la
regresión `TOFU` confirma el índice local 6. Industria y GUI/variables
ilimitadas todavía no reciben el catálogo en todos sus call sites.

Actualización #329-CARGO-CTT-069 (2026-09-04, commit `b80b8362`): `CB3D`
(`IndustryRefuseCargo`) traduce labels custom usando el catálogo activo de
`CargoSpec`. Los call sites de descarga de estaciones y de procesamiento de
insumos pasan ese catálogo, por lo que una instancia SAV sin slots hidratados
también recibe el índice CTT correcto en `param2`; la regresión `TOFU` fija el
valor 6. CB1/CB2, callbacks de tipos dinámicos y aceptación de `IndustryTile`
mantienen el residual catalogue-aware pendiente.

Actualización #329-CARGO-CTT-070 (2026-09-04, commit `391b35d9`): las rutas
runtime de producción industrial CB1/CB2 (`IndustryProductionSpriteGroup`) y de
tipos dinámicos CB14B/CB14C reciben el catálogo activo de `CargoSpec`. Labels
custom como `TOFU` se resuelven en slots, multiplicadores y grupos de producción
aunque una instancia SAV no tuviera slots hidratados; los wrappers legacy
mantienen el fallback histórico. La aceptación de `IndustryTile` y la GUI/
variables ilimitadas siguen pendientes, por lo que #329 continúa abierto.

Actualización #329-CARGO-CTT-071 (2026-09-04, commit `e67b1171`): la ruta
runtime de aceptación exacta de `IndustryTile` (`CB2B`/`CB2C`) propaga el
catálogo `CargoSpec` desde la cobertura de estación hasta el callback. Los
labels custom del tile y de la industria parent se resuelven sin depender de
`newgrf_input_cargo_slots` hidratados; la regresión `TOFU` evita el alias
vanilla `Mail`. Los wrappers legacy conservan el fallback sin catálogo y #329
permanece abierto por GUI/variables ilimitadas, sonidos y scopes restantes.

Actualización #329-CARGO-CTT-072 (2026-09-04, commit `85db7852`): las variables
de scope parent de `IndustryTile` (`0x40`–`0x47`, `0x69`–`0x71`, `0x88`–`0x90` y
sus historiales) resuelven labels custom contra el catálogo `CargoSpec` activo,
incluso si una instancia SAV no tiene hidratados sus slots. Renderer,
shape-check, autoslope y construcción pasan el catálogo explícito; la regresión
`TOFU` verifica stock, waiting y cargos producidos/aceptados sin alias a `Mail`.
Los wrappers legacy mantienen el fallback sin catálogo. Animación,
randomización, GUI/variables ilimitadas, sonidos y scopes restantes continúan
pendientes; #329 permanece abierto.

Actualización #329-CARGO-CTT-073 (2026-09-04, commit `e1f698d3`): los callbacks
de animación `IndustryTile` (`CB25`/`CB26`/`CB27`) y el avance de frames reciben
el catálogo `CargoSpec` activo en los eventos de simulación y construcción. El
resolver descubre las variables Action2 parent usadas por cada grafo, incluidas
`0x69`–`0x71`, y conserva la CTT de cargos custom con slots SAV vacíos. La
regresión `TOFU` comprueba stock=23 al resolver CB26; wrappers legacy mantienen
el fallback sin catálogo. Randomización, sonidos, GUI/variables ilimitadas y
scopes restantes siguen pendientes; #329 continúa abierto.

Actualización #329-CARGO-CTT-074 (2026-09-04, commit `a6f561b6`):
`ResolveRerandomisation` de `IndustryTile` y `CBID_RANDOM_TRIGGER` reciben el
catálogo `CargoSpec` activo en la generación de mapas y en los eventos
`TileLoop`, `IndustryTick` y carga. El scope parent se prepara con las
variables realmente usadas por Action2, incluidas `0x69`–`0x71`, por lo que un
label custom se resuelve aunque el SAV no haya hidratado sus slots. La
regresión `TOFU` cubre el reseed parent catálogo-aware y el fallback legacy sin
catálogo; GUI/variables ilimitadas, sonidos y scopes restantes siguen abiertos.

Actualización #329-VEHICLE-CARGO-SLOT-077 (2026-09-04, commit `a2a0ce35`): el
modelo de cargos alinea `CargoType` con `NUM_CARGO = 64` de OpenTTD y ejecuta el
último slot custom, ID global 63, en `CargoStock`, `CargoTimeSincePickup`,
`StationGoods`, packets y las filas modernas de `STNN`. El importador conserva
el ID 63 en `SLV_55` aunque el catálogo no esté instalado y el writer sigue
emitiendo las 64 entradas nativas. El JSON propio sube a v27 y sus
deserializadores aceptan el array legacy de 32 slots. No se crean IDs `64+`;
GUI/variables ilimitadas, sonidos y scopes económicos continúan parciales, por
lo que #329 permanece abierto.

Actualización #329-VEHICLE-CUSTOM-REFIT-078 (2026-09-04, commit `61e0c53b`):
`CBID_VEHICLE_CUSTOM_REFIT` (`0x163`) se ejecuta para cada cargo del catálogo
al construir la máscara efectiva de refit. `param1` es la máscara `CargoClass`
de `CargoSpecDef` (o la tabla vanilla) y `param2` es el slot local de la CTT,
con fallback de clima para GRF v1..6 y `bitnum` desde v7. Se aplican los
retornos upstream: `CALLBACK_FAILED`/`0` no cambia, `1` incluye y `2` excluye;
un valor desconocido queda como no-op. Refit manual, órdenes de depósito,
refits pendientes y `ReplaceChain`/autoreplace comparten la ruta
catalogue-aware. Quedan parciales GUI/variables ilimitadas, scopes económicos,
otros callbacks avanzados y APIs legacy sin catálogo; #329 continúa abierto.

Actualización #329-VEHICLE-REFIT-COST-079 (2026-09-04, commit `4a80e6d3`):
Action0 conserva `refit_cost` para los cuatro tipos de vehículo. El call site
de `CBID_VEHICLE_REFIT_COST` (`0x15E`) empaqueta `CargoClass`, subtipo y CTT
local; el retorno se interpreta como factor signed de 14 bits y permiso de
autorefit en el bit 14, con fallback a Action0 ante `CALLBACK_FAILED`. El
precio se calcula con la tabla por tipo y el doble de factor ferroviario, y se
aplica en refit manual, órdenes de depósito y autoreplace con comprobación
atómica de fondos. La cobertura de cadenas articuladas completas, GUI y APIs
legacy sin catálogo sigue pendiente; #329 permanece abierto.

Actualización #329-VEHICLE-REFIT-COST-080 (2026-09-04, commit `acbc3675`):
`autoreplace_cost` aplica el cálculo CB15E a cada unidad que `ReplaceChain`
reemplaza (reglas por grupo/motor y trasera dual-head), en lugar de limitarlo a
la cabeza. Las piezas articuladas NewGRF creadas por CB16 se omiten del cálculo
porque se eliminan y vuelven a crear durante la reconstrucción. La regresión
de consist de dos unidades cubre la suma por unidad; auto-refit de estación,
GUI y APIs legacy sin catálogo permanecen parciales.

Actualización #329-VEHICLE-STATION-REFIT-081 (2026-09-04, commit `92e8aee2`):
`VehicleOrder::Station` añade `refit_cargo` y `auto_refit` con defaults
compatibles para JSON antiguo. El codec de órdenes usa `CARGO_AUTO_REFIT`
(`0xFD`) y `CARGO_NO_REFIT` (`0xFF`), y conserva cargos globales `31..63` en
la ruta moderna. `load_vehicles` invoca el equivalente de
`HandleStationRefit(auto_refit=true)` antes de comprobar capacidad o stock; el
modo auto elige el cargo aceptado con mayor stock en esa estación. Cada unidad
vacía y refit-able se evalúa con CB15E/bit 14, CB36 y coste atómico;
`refit_capacity` permanece materializado para no perder el tipo antes de crear
packets. No se declara equivalencia total: faltan la reserva/balanceo de
consist de OpenTTD, siguiente estación, articulados heterogéneos y UI.

Actualización #329-VEHICLE-VISUAL-EFFECT-082 (2026-09-04, commit `b1df2500`):
`CBID_VEHICLE_SPAWN_VISUAL_EFFECT` (`0x160`) ya se ejecuta al seleccionar el
modelo avanzado de `CBID_VEHICLE_VISUAL_EFFECT` (`0x10`). El resultado conserva
el contador y los flags de centrado/rotación; los registros `0x100..0x103` se
decodifican con tipo y offsets signed X/Y/Z, y el writeback de `7C` queda
disponible para la siguiente evaluación. El renderer compartido dibuja los
efectos vanilla `F1`/`F2`/`F3`/`FA` para trenes, carretera, barcos y aeronaves,
rota los offsets según dirección visual, aplica `auto_center` para unidades
cortas y suprime depósitos/túneles/puentes/vehículos ocultos o detenidos. Los
valores reservados/desactivados no invocan CB160 y un callback fallido no
produce humo vanilla por accidente. La cobertura no cierra #329: faltan
sprites y sonidos locales, semántica completa de consist, proyección exacta
de offsets/scales y scopes completos.

Actualización #329-VEHICLE-VISUAL-EFFECT-083 (2026-09-04, commit `5682ef1c`):
CB10 sin el bit avanzado ya se materializa para carretera, barcos y aeronaves
cuando el GRF selecciona vapor, diésel o chispa. El call site reutiliza las
reglas de emisión de `ShowVisualEffect`, aplica el offset `0..15`, corrige la
longitud de trenes y respeta la inversión visual; los vehículos no ferroviarios
con `VE_DEFAULT` siguen sin efecto. La matriz mantiene el estado parcial por
sprites/sonidos locales, composición de consist y viewport.

Actualización histórica #329-VEHICLE-VISUAL-EFFECT-084 (commit `25d026a7`):
CB10 y CB160 convierten sus offsets `x/y/z` desde coordenadas de mundo mediante
la proyección isométrica común. `z` desplaza la altura visual y no el tercer
componente sortable de Bevy, manteniendo estable el orden por tesela en todos
los zooms. La matriz sigue parcial por sprites/sonidos locales, composición de
consist y sorter/viewport.

### #329-VEHICLE-VISUAL-EFFECT-085 — Posición y continuidad de efectos

Estado: cerrado como sub-issue [#344](https://github.com/cavazquez/openttdrs/issues/344)
(2026-09-04). Reemplaza
las afirmaciones de posición exacta de 082–084: se detectó una escala doble
respecto de `road_vehicle_tile_anchor`, el bit `auto_center` invertido para
trenes cortos y la pérdida del offset estándar en `animate_train_smoke`.

El renderer usa ahora la misma escala que el vehículo, conserva el offset
CB10 durante toda la animación y elimina el retroceso artificial de 28 unidades
de progreso. CB160 centra carretera cuando el bit 13 está activo y corrige
trenes cortos cuando está desactivado; la rotación vuelve a `int8_t` antes de
sumar el centro, como en OpenTTD.

`scripts/vehicle_effect_position_oracle.py` extrae y ejecuta sin modificar
`SpawnAdvancedVisualEffect` de OpenTTD 15.3, pin
`14ec60f248547d4d062a1160f0fc26d742319888`. Su fixture versionada contiene
640 casos (tipos, direcciones, longitudes, inversión, flags y offsets extremos).
La regresión del cliente compara esas posiciones con las seis proyecciones
ortográficas; otra ejecuta los sistemas ECS de emisión y animación para
comprobar que la posición inicial se conserve al subir/cambiar de frame.

Validación: 640/640 casos nativos y 3.840/3.840 proyecciones, 12 pruebas
focalizadas, 2.046 pruebas unitarias core y 1.071 cliente (2 ignoradas), suites
de integración core, Clippy estricto, formato y checker documental correctos.
El cliente real abrió Kale en Wayland y se inspeccionaron capturas 1280×720
centradas en `(189,126)` a 1×, 0,50×, 0,25× y 0,125×: mapa visible en las
cuatro. Las capturas pausadas son diagnóstico de arranque/zoom, no prueba de
la animación ni de igualdad de framebuffer. Xvfb falló al crear la superficie
Vulkan (sin modos de presentación); Wayland completó las cuatro capturas.
Los logs remotos también revelaron fallos previos de rustdoc y lockfile fuzz;
se repararon en #333, que se cerró el 2026-09-05 después de CI, Parity docs,
Fuzz replay y Platform check verdes.

Límite vigente: siguen pendientes el RNG/cadencia por vehículo, filtros y
semántica completa de consist, altura de aeronaves y sorter/raster global.
El upstream de referencia sólo materializa los tipos `F1/F2/F3/FA`: sus tipos
locales de efecto no se ejecutan tampoco en OpenTTD 15.3 y no constituyen un
criterio de paridad pendiente. #326 y #329 permanecen abiertos.

### #329-STATION-GENERAL-065 — Variables generales modeladas

Actualizado: 2026-09-06. El contexto de estación expone `0x48` (máscara de
cargos vanilla aceptados), `0x82` (50), `0x86` (0 reservado) y `0xF0`
(facilities derivadas de `StopKind`) tanto en la ruta map-aware como en la API
legacy. Las regresiones cubren rail, bus, truck, dock, airport y waypoint; los
IDs custom fuera de los 32 bits nativos no se aliasan. `0x84` (StringID) y
`0xFA` (fecha relativa) ya se cubren en #400; el estado de aeropuerto, el
historial de vehículos y los scopes completos de `BaseStation` continúan en
#329.

### #329-STATION-AIRPORT-VARS-066 — Variables de aeropuerto modeladas

Actualizado: 2026-09-06. `StationScopeResolver` expone `0xF1` (tipo compacto
TTDPatch `0..3`, con Action0 `0x0D` preservado para NewGRF), `0xF6` (palabra
baja de los bloques FTA) y `0xF7` (bits 8..15 de esa palabra) en los contextos
legacy y map-aware. Las regresiones cubren aeropuerto vanilla, tipo NewGRF,
bloques no nulos y ambas rutas. El historial `0x8A` ya se conserva en
`Station`, se actualiza al prestar servicio y se expone en las rutas legacy y
map-aware, incluyendo el bit de waypoint. Los estados `0xF2`/`0xF3` de
paradas road se cubren en #399; las cadenas de nombre/fecha se cubren en #400.
Los scopes completos de `BaseStation`/aeropuerto continúan pendientes en #329.

### #329-STATION-FACILITIES-067 — Bitset F0 de waypoints y RoadStops

Actualizado: 2026-09-06. La máscara `0xF0` comparte ahora la codificación de
`StationFacilities`: `RailWaypoint=0x81` y `RoadWaypoint=0x86` además de las
facilidades simples. El contexto map-aware de `RoadStop` también expone `F0`
para bus, truck y waypoint. No se crea una facilidad para un contexto sin
estación; el resto de estados/historiales sigue pendiente en #329.

### #329-STATION-HAD-VEHICLE-396 — Historial `0x8A`

Actualizado: 2026-09-06. `Station.had_vehicle_of_type` conserva los bits
`TRAIN=0x02`, `BUS=0x04`, `TRUCK=0x08`, `AIRCRAFT=0x10` y `SHIP=0x20`; se
actualiza cuando una unidad presta servicio de carga o descarga y los
waypoints exponen `WAYPOINT=0x40`. `station_action2` y la API legacy devuelven
el mismo valor en `0x8A`, y el bitset forma parte del round-trip JSON propio.
La lectura/escritura equivalente de `STNN.normal.had_vehicle_of_type` se
cubre en #397; el estado nativo de `RoadStop` se documenta y valida por
separado en #399. `last_vehicle_type`, `0xF2`/`0xF3` y `0x84`/`0xFA` quedan
documentados en los cortes SAV/road stop/Station siguientes.

### #329-STATION-HAD-VEHICLE-SAV-397 — Round-trip SAV de `0x8A`

Actualizado: 2026-09-06. El puente SAV lee `STNN.normal.had_vehicle_of_type`
en filas modernas y legacy, hidrata `Station.had_vehicle_of_type` y vuelve a
emitir el byte al escribir `STNN`; los campos ausentes conservan cero. La
regresión cubre parser y writer con bitsets no nulos sin ampliar el contrato
del índice de órdenes. `last_vehicle_type` y `0xF2`/`0xF3` se cubren en #398 y
#399; los scopes restantes continúan pendientes en #329.

### #329-STATION-LAST-VEHICLE-SAV-398 — Round-trip SAV de `last_vehicle_type`

Actualizado: 2026-09-06. El puente SAV lee `STNN.normal.last_vehicle_type`
en filas modernas y legacy, hidrata `Station.last_vehicle_type` y vuelve a
emitir el código nativo (`VEH_INVALID`, train, road, ship o aircraft) al
escribir `STNN`. Bus, camión y tranvía comparten `VEH_ROAD` en el formato
nativo y se normalizan al tipo road compatible del modelo. Los estados
`0xF2`/`0xF3` se cubren en #399; `0x84`/`0xFA` se cubren en #400; los scopes
restantes continúan pendientes.

### #329-ROADSTOP-STATUS-399 — Variables `0xF2`/`0xF3`

Actualizado: 2026-09-06. `Station.road_stop_status` conserva el byte base de
`RoadStop::status` y `StationScope` devuelve el valor sólo para el tipo nativo
correspondiente: `0xF2` para truck y `0xF3` para bus. La simulación reconstruye
las banderas `Bay0Free`, `Bay1Free`, `BaseEntry` y `EntryBusy` desde la
geometría y los vehículos primarios en los límites de tick; las paradas
drive-through reciben `BaseEntry`, mientras las bahías ocupadas limpian la
bandera libre y marcan `EntryBusy`. El campo tiene default compatible con JSON
anterior y no amplía el formato SAV, porque OpenTTD deriva este estado del pool
`RoadStop` al cargar. Regresiones cubren ambos resolvers, bahías, ocupación,
drive-through y aislamiento por `StopKind`. Los pools/colas físicos separados
y el resto de scopes de `BaseStation` permanecen pendientes en #329.

### #329-STATION-STRING-DATE-400 — Variables `0x84`/`0xFA`

Actualizado: 2026-09-06. `Station` conserva `BaseStation::string_id` y la
fecha absoluta de construcción con defaults compatibles con JSON anterior.
`StationScope` devuelve `0x84` y `0xFA` en las rutas legacy y map-aware; la
fecha se convierte a días desde `DAYS_TILL_ORIGINAL_BASE_YEAR` y se satura al
WORD nativo. `STNN.base` lee y escribe ambos campos en filas modernas y
legacy, la importación SAV los hidrata y los comandos de construcción asignan
la fecha actual del calendario. El rename usa la plantilla fallback nativa
cuando no queda un nombre generado. La resolución de textos por idioma,
parámetros town/company y los scopes restantes de `BaseStation` continúan
pendientes en #329.

### #329-STATION-CB13-MAP-AWARE-413 — vecinos, catálogo y parent en disponibilidad

Actualizado: 2026-09-06. La API pública
`apply_station_availability_callback_at_with_catalog_and_world` evalúa CB13 de
una estación colocada con el catálogo de `StationSpec` y
`StationAction2WorldContext`. Para el tile vigente reutiliza el resolver del
renderer: vecinos `0x66`/`0x67`/`0x68`/`0x6A`/`0x6B`, badges `0x7A`, cargos y el
parent TownScope con PSA `7C` por GRFID quedan disponibles antes de resolver el
Action2. La estación se vuelve a mutar sólo después de la evaluación, por lo
que `7C` continúa escribiéndose en la entidad correcta. Si el tile es obsoleto
se conserva el contexto legacy sin borrar el PSA. La regresión separa dos
estaciones rail para verificar el valor empaquetado de `0x68` y un segundo
callback que persiste `7C`. El wrapper anterior sigue siendo compatible para
callers sin catálogo; strings, sonidos, scopes completos de `BaseStation` y la
asociación nativa estación→pueblo siguen pendientes en #329.

### #329-STATION-DEPRECATED-CARGO-401 — Variables legacy `0x8C`–`0xEC`

Actualizado: 2026-09-06. Los resolvers legacy y map-aware materializan las
doce ranuras nativas con las ocho subvariables de OpenTTD: total, nibble de
espera y aceptación, días, rating, primera estación, períodos de tránsito,
velocidad y edad. El total se limita a 4095 sólo para el nibble; los sentinels
`0xFFFFFFFF`, `0xFF00` y `StationID::Invalid()` se conservan donde el modelo
no tiene una medición válida. El primer ID sólo se devuelve para packets cuyo
origen es la propia estación y cuyo pool ID fue importado. Cargos custom/CTT,
textos y los scopes restantes de `BaseStation` continúan fuera de este corte
en #329; los sonidos de CB140–CB142 ya están cubiertos por #443.

### #329-STATION-BADGES-402 — StationScope `0x7A`

Actualizado: 2026-09-06. Action0 Stations prop `0x1F` conserva la lista
`ReadBadgeList` (índices WORD), `apply_newgrf_stations` traduce esos índices
con la Badge Translation Table `GlobalVar 0x18` y `badge_catalog`, y
`StationSpecDef` mantiene asociaciones y traducción local para runtime. Los
contextos catalog-aware del renderer publican `0x7A(parameter)` como `1` si
el badge está asociado, `0` si existe pero no está asociado y `UINT_MAX` si el
índice es desconocido, igual que `GetBadgeVariableResult`. La API legacy que
sólo recibe `Station` no tiene spec ni tabla del GRF y conserva el fallback sin
badge; `action2_eval_ctx_from_station_with_spec` cubre el callback legacy que
sí conserva la spec. Los scopes completos de `BaseStation` y strings siguen
pendientes en #329; los sonidos de animación se resuelven por #443.

### #329-COMPANY-INFO-403 — StationScope `0x43` y RoadStopScope `0x47`

Actualizado: 2026-09-06. La codificación de `GetCompanyInfo` se centraliza:
id base del propietario, bit `0x10000` para compañías IA y colores primario y
secundario de la librea por defecto en los nibbles altos. El contexto
catalog-aware de estación recibe el pool de compañías y deja de repetir
incondicionalmente un único color; `RoadStop` usa la misma función para su
variable `0x47`. Las APIs legacy sin pool conservan el fallback de propietario
y color recibido, sin inventar una compañía. Las regresiones cubren libreas
con canales distintos, IA, compañía ausente y ambos scopes; los scopes
completos de `BaseStation` y la resolución de textos/sonidos siguen pendientes
en #329.

### #329-STATION-AVAILABILITY-PURCHASE-404 — Scope de compra CB13

Actualizado: 2026-09-06. La variante catalogue/context-aware del callback de
disponibilidad de estación ya materializa el resolver sin `Station` ni tesela:
sentinelas `0x02110000` de plataformas/posición, `0x42=0`, `0x43` mediante
`GetCompanyInfo`, `0x44=2`, badges `0x7A` y fecha relativa `0xFA`. El preflight
real de `PlaceRailStation`/`PlaceRailStationArea` aporta compañía activa, pool
de compañías y calendario antes de mutar el mapa; la API histórica conserva un
fallback determinista. Como no existe todavía una estación, los registros
`7C` de este resolver son temporales y no se persisten. Vecinos, strings,
sonidos y scopes completos de `BaseStation`/aeropuerto siguen pendientes.

### #329-STATION-CARGO-GUARDS-405 — Variables `0x61` y `0x63`

Actualizado: 2026-09-06. El contexto común de carga respeta ahora las dos
guardas de `GoodsEntry` de OpenTTD: `0x61` sólo devuelve `time_since_pickup`
después de que un vehículo haya intentado cargar (`last_speed != 0`), y `0x63`
devuelve períodos de tránsito sólo cuando existe data/cola de packets. Sin
esas condiciones ambos valores son cero aunque haya un contador de espera o
una estación recién creada. `0x64` y la familia deprecated `0x8C..0xEC` no se
alteran porque tienen contratos independientes. Los scopes completos,
strings, sonidos y cargos no representables siguen pendientes en #329.

### #329-ROADSTOP-BADGES-410 — RoadStopScope `0x7A`

Actualizado: 2026-09-06. Action0 RoadStops prop `0x16` ya conserva la lista
`ReadBadgeList` nativa (índices WORD), consumiendo previamente las propiedades
bridgeable `0x13`/`0x14` sin perder su metadata cuando aparecen antes. La
aplicación traduce los índices con la Badge Translation Table GlobalVar `0x18`
del GRF y mantiene `associated_badges` junto con la tabla local de runtime;
las asociaciones auxiliares `0xFD` por etiqueta siguen siendo compatibles.
Los scopes map-aware y de compra publican `0x7A(parameter)` como `1` para un
badge asociado, `0` para uno conocido pero ausente y `UINT_MAX` para un índice
local desconocido, igual que `GetBadgeVariableResult` de OpenTTD. Las
regresiones cubren parseo Action0, aplicación del catálogo, parada colocada y
previsualización sin entidad. El resto de scopes de `BaseStation`, strings y
sonidos sigue pendiente en #329.

### #329-ROADSTOP-TOWN-PARENT-411 — parent `TownScopeResolver`

Actualizado: 2026-09-06. `RoadStopScopeResolver::GetScope(VSG_SCOPE_PARENT)`
ya se materializa en la ruta map-aware: el pueblo más cercano se selecciona
con `(distancia Manhattan, town.id)`, se copian las variables de pueblo que el
modelo conserva y se cargan los registros `7C` del PSA por el GRFID de la
parada. Esto permite que los Action2 de road stop lean población, flags,
radios, ratings, historial y storage persistente del pueblo padre. Las APIs
legacy sin `RoadStopWorldContext` mantienen el parent vacío y un mundo sin
pueblos no inventa una entidad. La asociación nativa parada→pueblo y las
variables de `TownScope` que aún no tienen representación continúan pendientes
en #329.

### #329-STATION-TOWN-PARENT-412 — parent `TownScopeResolver`

Actualizado: 2026-09-06. `StationResolverObject::GetScope(VSG_SCOPE_PARENT)`
ya se materializa para los contextos catalog-aware: el pueblo más cercano se
selecciona con `(distancia Manhattan, town.id)`, `Town::copy_newgrf_parent_scope`
copia las variables modeladas y el PSA `7C` se elige por el GRFID de la
`StationSpec`. El renderer, la construcción y los eventos CB140–142 que usan
los nuevos wrappers con pools de mundo pasan también `GameState::towns`; las
APIs legacy sin catálogo/pueblos mantienen parent vacío. La asociación nativa
estación→pueblo y variables de `TownScope` no representadas continúan
pendientes en #329.

### #329-ROADSTOP-COST-MULTIPLIERS-414 — Action0 `0x15`

Actualizado: 2026-09-06. RoadStops conserva ahora los dos bytes nativos de
Action0 `0x15`: multiplicador de construcción y de limpieza por tesela, con
default `16`. El comando de construcción selecciona las categorías de precio
de bus o camión y aplica `GetPrice(..., multiplier, -4)`; retirar una parada
custom usa las categorías de limpieza correspondientes. Esto hace que `16`
mantenga el precio vanilla y permite que los GRF definan costos distintos sin
afectar el fallback de una parada sin spec. Regresiones cubren parseo,
aplicación al catálogo y un ciclo construir/limpiar con multiplicadores
distintos. Las listas bridgeables `0x13`/`0x14` y los scopes completos de
`BaseStation` ya se conservan en #415; su consumo al comprobar puentes sobre
una parada todavía sigue pendiente en #329.

### #329-ROADSTOP-BRIDGEABLE-415 — Action0 `0x13`/`0x14`

Actualizado: 2026-09-06. `parse_action0_roadstop_meta` ya interpreta las dos
listas de layouts nativas de OpenTTD: cada `ExtendedByte` declara cuántos
bytes siguen, `0x13` guarda la altura mínima de puente y `0x14` la máscara de
pilares no permitidos. `RoadStopSpecDef` y `ParsedRoadStopMeta` conservan seis
entradas (bahías NE/SE/SW/NW y drive-through X/Y), el apply del catálogo las
hidrata y la serialización JSON usa un default cero compatible con los
`std::array<BridgeableTileInfo, 6>` de OpenTTD. Si un GRF declara más de seis
layouts los bytes sobrantes se consumen, de modo que las propiedades
posteriores (`0x15`, `0x16`, `0xFD`) siguen parseándose. Las regresiones cubren
parseo, truncamiento al máximo, aplicación al catálogo y round-trip JSON. La
comprobación de altura al intentar tender un puente sobre una parada quedó
conectada en #416; la máscara de pilares aún está almacenada y requiere un
consumidor visual del compositor de puentes dentro de #329.

### #329-ROADSTOP-BRIDGE-CLEARANCE-416 — `PlaceRoadBridge`

Actualizado: 2026-09-06. El preflight y el execute de puentes comparten
`check_bridge_with_stations`, que recorre las teselas intermedias y resuelve
la parada vial concreta mediante `station_at_tile` y el layout bajo de `m5`.
Para una spec NewGRF compara la altura máxima real de la tesela más
`bridgeable_info[layout].min_height` con la altura del tablero; un valor cero
devuelve `BridgeTooLowForRoadStop`, igual que el rechazo de
`IsStationBridgeAboveOk` de OpenTTD. Las paradas vanilla, las estaciones que
no son bus/camión y los saves sin spec mantienen el fallback anterior. La
regresión cubre rechazo sin mutación, aceptación en la altura mínima y el
preview (`command_would_fail`). `disallowed_pillars` se consume ahora en el
renderer mundial de puentes: la tesela resuelve su parada, layout `m5` y spec,
cruza la máscara con la tabla vanilla de pilares del tipo/pieza/eje y omite el
bloque cuando corresponde; las paradas vanilla y los callers sin catálogo
mantienen el fallback. La persistencia de flags de pilares propios de puentes
NewGRF y otros scopes siguen pendientes en #329.

### #329-ROADSTOP-BRIDGE-PILLARS-417 — compositor de pilares

Actualizado: 2026-09-06. `spawn_bridge_deck_with_road_types` recibe el pool de
estaciones y `RoadStopSpecCatalog` desde el renderer del mundo. En cada vano
consulta `station_at_tile`, `m5` y la spec concreta; para una parada custom usa
`bridgeable_info[layout].disallowed_pillars`, y sin spec usa las seis máscaras
vanilla de `_station_bridgeable_info_roadstop`. La intersección se evalúa con
las tablas vanilla `ALL_PILLARS`, `SUSPENSION_PILLARS` y
`CANTILEVER_PILLARS` (incluidos `MiddleEven` sin apoyo), reproduciendo
`DrawBridgeMiddle(...).Any(pillars)`: si hay un pilar bloqueado no se emite el
bloque front/back de pilares, mientras tablero, barandas y catenaria siguen
intactos. Los wrappers de previews/tests pasan contexto vacío para conservar
compatibilidad. Regresiones cubren tablas de pieza/eje, máscara custom,
fallback vanilla y ausencia de estación; queda pendiente persistir flags de
pilares propios de `BridgeSpec` NewGRF y validar goldens de captura.

### #329-OBJECT-FUND-MORE-TEXT-428 — `CBID_OBJECT_FUND_MORE_TEXT`

Actualizado: 2026-09-06. El selector de objetos evalúa CB15C (`0x15C`) antes
de crear una instancia y pasa la vista seleccionada en `ObjectScopeResolver`.
`CALLBACK_FAILED` y `0x400` no agregan línea; `0..0x3FF` se clasifica como
`GRFSTR_MISC_GRF_TEXT + result`; `0x40F` recupera el `StringID` de `register
0x100`, y cualquier otro valor queda marcado como callback inválido. El
resultado no muta `GameState`; Action4 genérico (`0x80`) se parsea para
pseudo-sprites v1/v2 y se indexa por `(GRFID, StringID, idioma)`. CB15C local
consulta `0xD000 + result` y `0x40F` consulta el registro `0x100`; el
ObjectPicker aplica idioma solicitado, genérico `0x7F`, inglés y última variante como fallback.
Los códigos de control y Action4 específicos por feature no se expanden
todavía.

### #329-ACTION4-GENERIC-STRINGS-429 — catálogo de texto genérico

Actualizado: 2026-09-06. `collect_action4_generic_strings_from_grf` ignora
Action4 no genéricos, acepta esquema de idiomas extendido y máscara antigua,
y descarta únicamente la entrada cuyo terminador NUL no aparece. El refresco
de catálogos NewGRF reconstruye `SimulationRuntime.newgrf_string_catalog`
antes de aplicar Objects; la UI de CB15C deja de mostrar `Action4 pendiente`
cuando encuentra la cadena. La expansión de códigos de control y el text stack
completo permanecen como sucesores.

### #329-ACTION13-TRANSLATIONS-430 — traducciones genéricas

Actualizado: 2026-09-06. `collect_action13_translations_from_grf` valida el
GRFID contra el stack activo, usa el layout sin byte de idioma para GRF v7 y
anteriores y el layout con idioma para v8+, y sólo acepta los rangos genéricos
que upstream permite. Las cadenas no vacías y completas se agregan después de
Action4 para que la variante traducida tenga prioridad; un payload truncado,
fuera de rango o dirigido a un GRFID desconocido no modifica el catálogo.
La expansión de códigos de control y mappings Action0 específicos por feature
queda pendiente.

### #329-OBJECT-AUTOSLOPE-427 — `CBID_OBJECT_AUTOSLOPE`

Actualizado: 2026-09-06. `raise_land`, `lower_land` y `level_land` consultan
CB15D después del preflight de pendiente; sólo una pendiente no empinada con
el mismo `TileMaxZ` llega al scope Object/Town. `CALLBACK_FAILED` o cero
permiten y cualquier resultado no nulo rechaza sin mutar. Las regresiones
cubren la semántica booleana y la atomicidad; los scopes avanzados y el
writeback propio de objeto continúan en #329.

### #329-NEWGRF-TEXT-STACK-433 — referencias inline del text stack

Actualizado: 2026-09-06. `NewGrfStringCatalog::lookup_expanded` resuelve las
referencias `0x81` que el decoder deja como `⟦grf-string:0xNNNN⟧`. Convierte IDs
locales al rango genérico, reutiliza el fallback de idioma, expande hasta ocho
niveles y conserva un marcador ante cadenas ausentes o ciclos. El CB15C del
ObjectPicker ya consume esta salida; la materialización de parámetros y
choice-lists simples se documenta en #442, mientras la pluralización,
gender/case y la conexión de otros features siguen pendientes.

### #329-NEWGRF-TEXT-PARAMS-442 — parámetros y choice-lists simples

Actualizado: 2026-09-06. `NewGrfTextContext` permite entregar una pila de
valores sin estado global y `NewGrfStringCatalog::lookup_rendered` combina la
expansión inline con la sustitución de parámetros signed/unsigned/hex/string.
Las choice-lists que el decoder representa como `gender-list`, `case-list` o
`plural-list` conservan el prefijo y seleccionan la rama `choice-next:N` o la
rama default; una lista truncada permanece visible sin perder texto. HUD y
ObjectPicker usan el contexto vacío para elegir default. El mapeo de género,
caso y plural según la tabla del idioma, fechas y parámetros de otros scopes
requieren todavía un contexto específico y no se declaran paridad completa.

### #329-NEWGRF-TEXT-DATES-444 — fechas del text stack

Actualizado: 2026-09-06. Los controles de fecha `0x82`/`0x83` y `0x9A16`/
`0x9A17` se distinguen durante el decode y `NewGrfTextContext::with_date`
permite consumir el día de calendario en orden. `0x84` conserva su semántica
NewGRF de velocidad WORD; `date-iso` sólo se acepta como marcador explícito
del catálogo. `lookup_rendered` produce fecha larga (`1 ene 1950`), corta
(`ene 1950`) e ISO (`1950-01-01`) de forma determinista; valores ausentes o
inválidos conservan el marcador. El formato localizado, la conversión de
epochs base 1920/0 y género/case/plural siguen siendo sucesores del parent
#329.

### #329-NEWGRF-TEXT-PLURALS-445 — regla y parámetro de `plural-list`

Actualizado: 2026-09-06. El decoder conserva el `plural_form` y el offset de
`0x9A15` como `plural-list:<regla>:<offset>`. El renderer obtiene el contador
signed/unsigned desde ese parámetro y replica las quince ramas de
`DeterminePluralForm` de OpenTTD 15.3; `NewGrfTextContext::with_plural_form`
permite aportar o sobrescribir la regla cuando la cadena llega sin metadata.
Offset inexistente, texto no numérico y reglas fuera de `0..=14` conservan la
lista. Los marcadores de género conservan su offset para sucesores, pero el
catálogo automático por locale y gender/case siguen pendientes.

### #329-NEWGRF-TEXT-GENDER-CASE-446 — metadata de género y caso

Actualizado: 2026-09-06. Los marcadores `gender:<index>` y `case:<index>` se
consumen como metadata invisible. `NewGrfTextContext` acepta índices explícitos
para ambos; `gender-list:<offset>` también inspecciona un parámetro textual que
empieza con `⟦gender:N⟧`, mientras `case-list` usa el índice de caso o el
fallback manual existente. Sin contexto de género o con un parámetro ausente
se conserva la lista completa. El catálogo automático por locale y las tablas
lingüísticas siguen pendientes.

### #329-VEHICLE-CB31-FEEDBACK-434 — motivo textual de start/stop

Actualizado: 2026-09-06. El rechazo de `CBID_VEHICLE_START_STOP_CHECK` conserva
un diagnóstico efímero `(vehicle_id, GRFID, outcome)` y los botones de lista,
ventana y depósito lo resuelven con `NewGrfStringCatalog::lookup_expanded` y el
locale activo. Los resultados `LocalString`/`GrfString` muestran el motivo
Action4/Action13 expandido; `GenericDenied`, cadenas ausentes y otros errores
mantienen el mensaje genérico. No se persiste ni se reejecuta el callback.

### #329-VEHICLE-CB31-GROUP-435 — arranque/parada atómica de grupos

Actualizado: 2026-09-06. `SetVehicleGroupRunning` hace un preflight de cada
vehículo del grupo: conserva la validación de espera de horario en depósito y
evalúa `CBID_VEHICLE_START_STOP_CHECK` antes de tocar cualquier bit `running`.
Una denegación devuelve `NewGrfCallbackDenied`, deja la flota sin cambios
parciales y conserva el diagnóstico efímero de la unidad que rechazó para el
feedback textual de #434. La lista de vehículos usa el mismo catálogo y locale
que las acciones individuales. `try_autoreplace_vehicle` evalúa ahora CB31
cuando el autoreemplazo debe detener una unidad en marcha, conserva el
writeback persistente y publica el rechazo como noticia/diagnóstico; una unidad
ya detenida en depósito no recibe una segunda evaluación. Las reglas de CB31
para órdenes de depot siguen pendientes en #329. El comando
`SetDepotVehiclesRunning` también evalúa CB31 por unidad al arrancar o detener
masivamente vehículos estacionados: una denegación no aborta las demás unidades
y conserva el diagnóstico del último rechazo. La salida automática de una
orden de depósito no se mezcla con este call site: `VehicleEnterDepot` mantiene
la unidad en marcha cuando la orden no es de parada, por lo que la consulta
CB31 corresponde al start/stop explícito posterior, igual que en OpenTTD.

### #329-VEHICLE-CB31-MASS-DEPOT — arranque/parada masiva de depósito

Actualizado: 2026-09-12 (`ecf8edc2`). `SetDepotVehiclesRunning` comparte el
resolver de CB31 del comando individual y lo ejecuta sólo para las unidades
cuya bandera `running` cambia. Un resultado rechazado deja esa unidad en su
estado anterior, pero permite que el resto del depósito continúe; el último
`VehicleStartStopCallbackDiagnostic` queda disponible para el HUD. La prueba
de regresión cubre `D010` tanto al arrancar como al detener y verifica que una
unidad permitida se modifica en la misma operación.

### #329-VEHICLE-SERVICE-RELIABILITY-CATALOG — umbral porcentual

Actualizado: 2026-09-12 (`68cdf07c`). `NeedsServicing` resuelve el motor de la
unidad contra el catálogo activo y sigue su `variant_parent_id` cuando está
marcado `SyncReliability`, antes de calcular el umbral del intervalo en
porcentaje. Así la fiabilidad actual se compara con el motor efectivo de la
partida y no con el modelo vanilla del mismo tipo. El modo de intervalo en días
mantiene su cálculo de calendario y las APIs sin `GameState` conservan el
fallback vanilla.

### #329-VEHICLE-LENGTH-VERSION — frontera CB11/CB36

Actualizado: 2026-09-11 (`1c042321`). `vehicle_unit_length` selecciona CB11
para GRF < 8 y la propiedad `0x21`/`0x23` mediante CB36 para GRF ≥ 8. Un
resultado inválido de CB36 vuelve directamente a `shorten_factor` de Action0;
no se mezcla con CB11. `ConsistChanged` vuelve a evaluar las unidades cuyo
motor proviene de NewGRF antes de sumar la longitud, lo que corrige cadenas
importadas que comenzaban con el valor por defecto. Las APIs legacy sin
catálogo y los callbacks avanzados de vehículos siguen pendientes.

### #329/#567-SHIP-DEPOT-TIE-BREAK — empate por `DepotID`

Actualizado: 2026-09-12. `nearest_reachable_ship_depot_tile_indexed` conserva
la distancia cuadrática y la ruta navegable, pero ahora desempata por el ID de
depósito persistido en `MAP2`. Esto replica `FindClosestShipDepot` nativo, que
recorre `Depot::Iterate()` en orden del `DepotPool` y sólo sustituye un
candidato por otro estrictamente más cercano. La regresión usa dos depósitos
navales propios equidistantes con orden geométrico inverso al de sus IDs. El
selector antiguo por `y/x` queda cubierto como diferencia corregida; callbacks,
pathfinding completo y aceptación visual/framebuffer siguen pendientes en
#329/#567.

### #329/#567-SHIP-OWNER-TRANSFER — ownership de depósitos navales

Actualizado: 2026-09-12. La compra de una compañía ahora lee y escribe el
owner de infraestructura con la máscara baja de `MAPO` (`m1 & 0x1F`), igual
que `ChangeTileOwner_Water` nativo. Esto permite transferir ambas piezas de un
depósito naval aun cuando `m1` contenga clase de agua o `DockingTile`, y
conserva esos flags durante la operación. La regresión usa una adquisición de
compañía quebrada con el flag de atraque activo. Otros criterios de #329/#567
siguen pendientes.

### #329/#567-SHIP-DOCKING-RESET — limpieza del flag de atraque

Actualizado: 2026-09-12. La materialización de agua común reinicia ahora
`DockingTile` antes de que una ruta de construcción recalcule los amarres
válidos, igual que `MakeWater` nativo. Esto evita conservar una marca obsoleta
al reemplazar una sección por canal; la regresión cubre el owner del canal, la
clase de agua y el bit compartido de `m1`. Las altas y bajas de depósitos y
muelles siguen recalculando sus vecinos según su instalación activa. Otros
criterios de #329/#567 siguen pendientes.

### #329/#567-SHIP-DOCK-RAW-CONTRACT — contrato nativo de `MakeDock`

Actualizado: 2026-09-12. Las dos piezas de un muelle ahora conservan el
nibble bajo de `MAPT`, limpian `DockingTile` y reinician todos los campos raw
de `MakeStation`. La pieza de tierra fuerza `WaterClass::Invalid`, mientras
la pieza acuática conserva su clase original; ambas mantienen el `StationID`
compartido y el owner de la compañía. La regresión usa payload residual en
ambas teselas y verifica `MAPO`, `MAP2`, `MAP4`, `MAP5`, `MAP6`, `MAP7` y
`MAP8`. Otros criterios de #329/#567 siguen pendientes.

### #329/#567-SHIP-DEPOT-WATER-TYPE — validación del subtipo `MP_WATER`

Actualizado: 2026-09-12. Las consultas de `DepotID`, el asignador del pool y
el índice espacial ya exigen `WaterTileType::Depot` (`m5 >> 4 == 3`) cuando
la tesela semántica es `TileKind::ShipDepot`. Un `MAP2` residual sobre agua
común ya no reserva un ID ni aparece como depósito alcanzable; la regresión
`malformed_ship_depot_m5_does_not_consume_pool_or_lookup` cubre tanto la
consulta lineal como la indexada. La tolerancia de las fixtures sintéticas de
movimiento permanece separada de la validación del pool. Otros criterios de
#329/#567 siguen pendientes.

### #329/#567-SHIP-BUOY-RAW-CONTRACT — contrato nativo de `MakeBuoy`

Actualizado: 2026-09-12. La construcción de boyas ahora asigna un `StationID`
libre compartido, conserva el owner y la clase del agua en `MAPO`, limpia el
flag `DockingTile`, reinicia los campos crudos de la estación y conserva el
nibble bajo de `MAPT`, igual que `MakeBuoy`/`MakeStation` nativos. El registro
lógico queda neutral (`OWNER_NONE`) y la demolición puede realizarse desde otra
compañía sin perder el owner del canal subyacente. Las regresiones cubren
`m2/m2_hi`, `m3/m3hi`, `m5..m8`, `m6` y la restauración del agua. Otros
criterios de #329/#567 siguen pendientes.

### #329/#567-WATER-RANDOM-BITS — `MAP4` al materializar canal/río

Actualizado: 2026-09-12. Las operaciones de construcción de canal y río ahora
consumen una palabra global `Random()` y guardan su byte bajo en `MAP4`
(`m3hi`), igual que `MakeCanal`/`MakeRiver` nativos. La primitiva de agua
mantiene además una variante explícita para que los generadores y los comandos
no mezclen fixtures deterministas con el stream de gameplay. La regresión
verifica tanto el byte persistido como el estado posterior del RNG. Otros
criterios de #329/#567 siguen pendientes.

### #329/#567-SHIP-DEPOT-RANDOM-RESTORE — `MAP4` al demoler depósitos

Actualizado: 2026-09-12. `RemoveShipDepot` ahora consume un `Random()` por
cada sección restaurada de canal o río y persiste el byte bajo en `MAP4`; una
sección de mar conserva `MAP4 = 0`, como `MakeWaterKeepingClass` nativo. La
regresión demuele desde la sección sur, verifica el orden río→canal y compara
el estado final del RNG. Otros criterios de #329/#567 siguen pendientes.

### #329/#567-SHIP-DOCK-RANDOM-RESTORE — `MAP4` al demoler muelles

Actualizado: 2026-09-12. La demolición de un muelle ahora restaura su pieza
acuática mediante `MakeWaterKeepingClass`: si el agua subyacente es canal o
río consume `Random()` y persiste el byte bajo en `MAP4`; el tramo de tierra no
consume una tirada. La regresión parte de la pieza acuática y verifica el byte
raw y el estado final del RNG. Otros criterios de #329/#567 siguen pendientes.

### #329/#567-WATER-OBJECT-RANDOM-RESTORE — objetos acuáticos auto-demolidos

Actualizado: 2026-09-12. La limpieza automática de un objeto que ocupa agua
restaura cada tesela mediante `MakeWaterKeepingClass`, consumiendo un
`Random()` independiente para cada canal o río y dejando cero en mar. La
regresión usa un objeto autoremove de dos tiles dentro de la huella de un
depósito y comprueba la cantidad de palabras consumidas. Otros criterios de
#329/#567 siguen pendientes.

### #329/#567-SHIP-BUOY-RANDOM-RESTORE — `MAP4` al retirar boyas

Actualizado: 2026-09-12. La retirada de una boya restaura el agua subyacente
con `MakeWaterKeepingClass`: canal y río consumen `Random()` y guardan su byte
bajo en `MAP4`, mientras el mar conserva cero. La regresión cubre la retirada
por una compañía distinta y conserva el estado neutral de la boya antes de
restaurar el canal. Otros criterios de #329/#567 siguen pendientes.

### #329/#499-INDUSTRY-RANDOM-RESTORE — cierre de Oil Rig

Actualizado: 2026-09-12. El cierre mensual de una industria acuática usa ahora
el RNG global al restaurar cada pieza mediante el contrato equivalente a
`MakeWaterKeepingClass`: cada canal o río consume una palabra y escribe su byte
bajo en `MAP4`; el mar no consume RNG y queda en cero. La regresión cubre la
plataforma con estación neutral, verifica el byte raw y el estado final del
stream. Otros criterios de #329/#499 siguen pendientes.

### #329/#567-WATER-ELEVATED-SEA-RESTORE — agua sobre terreno elevado

Actualizado: 2026-09-12. La restauración compartida que modela
`MakeWaterKeepingClass` convierte un `Sea` con `z > 0` en `Canal`, consume
`Random()` y conserva el byte bajo en `MAP4`; el mar a nivel cero mantiene su
clase y no consume RNG. La regresión construye una estación sobre una tesela
de mar elevada y comprueba clase, `MAP4` y estado final del stream. Otros
criterios de #329/#567 siguen pendientes.

### #329/#567-WATER-SLOPE-RESTORE — `MakeWaterKeepingClass` en pendientes

Actualizado: 2026-09-12. La restauración compartida ahora deja suelo claro
cuando la clase original es canal/mar sobre una pendiente, y sólo conserva un
río si `GetInclinedSlopeDirection` devuelve una dirección válida. La rama de
suelo reinicia los campos raw como `DoClearSquare` y no consume `Random()`;
queda separada de la promoción mar elevado→canal. La regresión usa una
pendiente `SLOPE_NE` con payload residual y verifica limpieza y RNG. Otros
criterios de #329/#567 siguen pendientes.

### #329/#567-INDUSTRY-WATER-RESTORE — clausura de Oil Rig

Actualizado: 2026-09-12. La clausura de una industria acuática reutiliza la
decisión compartida de `MakeWaterKeepingClass`: una pieza de canal sobre una
pendiente se convierte en suelo claro, mientras que las piezas planas y los
ríos válidos conservan agua y consumen el byte bajo de `Random()`. La
regresión cubre payload residual y confirma que la pendiente inválida no
avanza el RNG. La retirada de estaciones neutrales y el resto de criterios de
#329/#567 siguen pendientes.

### #329/#567-WATER-CLEAR — `ClearTile_Water` para agua clara y costa

Actualizado: 2026-09-12. `ClearTile` ya despacha las teselas de agua clara y
costa por su contrato nativo: valida el dueño de un canal, rechaza vehículos,
limpia el tile raw, reactiva vecinos no inundables y usa `PR_CLEAR_WATER`,
`PR_CLEAR_CANAL` o `PR_CLEAR_ROUGH` según corresponda. Las esclusas conservan
su ciclo separado de tres piezas y siguen pendientes.

### #329/#567-WATER-LOCK-LIFECYCLE — ciclo de tres partes de `MakeLock`

Actualizado: 2026-09-12. `PlaceLock` escribe `Lower`, `Middle` y `Upper` con
la orientación diagonal nativa, las clases/owners originales y los campos raw
reiniciados. `ClearTile` resuelve cualquiera de las tres partes, exige
propiedad del `Middle`, rechaza vehículos en toda la huella y restaura primero
`Upper` y luego `Lower`, conservando el orden de `Random()` de `RemoveLock`.
El `Middle` fluvial usa `MakeRiver`; las demás clases vuelven a suelo claro.
La integración de esclusas sobre tierra y el resto de criterios de #329/#567
siguen pendientes.

### #329/#567-WATER-FREEFORM-EDGES — margen de construcción acuática

Actualizado: 2026-09-12. La rama de agua clara de `ClearTile` reproduce el
guard `IsInsideMM(..., 1, Map::Max() - 1)` de `ClearTile_Water` cuando
`freeform_edges` está desactivado. `CmdBuildLock` aplica la misma ventana al
tile `Lower`; la ruta de costa no recibe ese guard. El auto-clear sobre tierra
y el resto de criterios de #329/#567 siguen pendientes.

### #329/#567-WATER-LOCK-AUTO-CLEAR — limpieza compuesta de esclusas

Actualizado: 2026-09-12. `PlaceLock` replica la secuencia de `DoBuildLock` para
el subconjunto local de terreno despejado y árboles: `CMD_LANDSCAPE_CLEAR` se
evalúa primero para el centro, luego para cada extremo que no era `MP_WATER`,
y finalmente `MakeLock` materializa las tres partes. Los costes usan las
entradas nativas de hierba, rough, rocas, campos, árboles, agua/canal y
`PR_BUILD_CANAL`; la limpieza de árboles aplica el factor tropical y el
preflight mantiene la mutación atómica. Las estructuras no autoremovibles aún
tienen contrato separado y bloquean la construcción hasta que se porte.

### #329/#567-WATER-LOCK-BRIDGE-CLEARANCE — despeje bajo puentes

Actualizado: 2026-09-12. `PlaceLock` comprueba las tres partes contra la
altura efectiva del puente, reconstruida desde la rampa, su fundación y el eje
de `m5`; la búsqueda requiere que el tramo del puente contenga la parte
consultada. Los mínimos siguen la tabla nativa de `DoBuildLock`:
`Middle=2`, `Lower=3`, `Upper=2`. El error es atómico y específico, mientras
que un puente con altura suficiente conserva sus bits de vano al materializar
la esclusa. Las estructuras no autoremovibles aún requieren su propia
subetapa.

### #329/#567-WATER-LOCK-OBJECT-AUTOREMOVE — objetos en la huella

Actualizado: 2026-09-12. `PlaceLock` admite objetos `MP_OBJECT` con flag
`Autoremove`, valida la huella completa y utiliza la misma restauración de
agua/clase por tile que `ClearTile_Object`. El coste de la huella se integra
una sola vez con la limpieza del centro y el canal del extremo terrestre; la
secuencia también conserva el consumo de RNG de canal/río. Un objeto sin
`Autoremove` devuelve `ObjectInTheWay` sin modificar mapa, pool ni dinero.

### #329/#567-WATER-LOCK-STRUCTURE-BLOCKERS — estructuras protegidas por Auto

Actualizado: 2026-09-12. `PlaceLock` distingue ahora los bloqueadores que
`CMD_LANDSCAPE_CLEAR | Auto` de OpenTTD no puede retirar: casas,
industrias, estaciones, depósitos, aeropuertos, rampas de puente y bocas de
túnel. Las teselas navales conservan además los errores específicos de muelle,
boya y Oil Rig; el preview y la ejecución recorren las tres partes de la
esclusa sin mutar el mapa ante un fallo. La carretera/vía normal requiere otra
subetapa porque `ClearTile_Road` puede aceptar un único roadbit sin tranvía,
mientras que `ClearTile_Track` y las configuraciones compuestas deben
rechazarse.

### #329/#567-WATER-LOCK-ROAD-RAIL-AUTOCLEAR — carretera simple y vía normal

Actualizado: 2026-09-12. La limpieza automática de una esclusa acepta una
tesela `MP_ROAD` normal sólo cuando contiene un único `roadbit` y no tiene
tranvía; los cruces, combinaciones y overlays devuelven `MustRemoveRoadFirst`.
Una `MP_RAILWAY` normal no se elimina con `Auto` y devuelve
`MustRemoveRailroadTrack`; señales y otros subtipos siguen protegidos como
estructura. La carretera simple conserva su coste `PR_CLEAR_ROAD` y las tres
partes de la esclusa mantienen el preflight atómico.

### #329-VEHICLE-BUY-CATALOG-WAGON — acople desde la ventana de compra

Actualizado: 2026-09-12 (`f97265f0`). La ventana `Nuevos vehículos` resuelve
el motor seleccionado y las cabezas de tren del depósito contra el catálogo
activo antes de clasificar un vagón. Esto evita tratar un ID NewGRF como si
fuera el motor vanilla que ocupaba ese slot: el vagón custom recién comprado
se enlaza mediante `prev_unit` y aparece en la enumeración completa del
consist. La regresión ECS cubre el flujo de compra y el acople; los callbacks
avanzados y las APIs legacy sin catálogo siguen parciales.

### #329-VEHICLE-DETAILS-CATALOG-STATS — ficha y métricas del consist

Actualizado: 2026-09-12 (`0402e423`). La ficha de detalles consulta el motor
de cada unidad en `GameState.engine_catalog`; sus líneas de información,
capacidad y coste ya no usan el slot vanilla para un ID NewGRF. Los totales de
trenes llaman a métricas de peso/potencia catalog-aware, por lo que una cabeza
o vagón custom conserva sus valores de Action0 en la UI. El fallback de las
APIs legacy sin catálogo permanece disponible.

### #329-VEHICLE-AUTOREPLACE-CATALOG-UI — selector de motores NewGRF

Actualizado: 2026-09-12 (`529f046b`). La ventana de autoreemplazo obtiene los
motores de origen y destino con `engines_for_depot_kind_in` sobre el catálogo
activo, y usa la misma fuente para las etiquetas de reglas, resumen y ayuda.
Los IDs NewGRF ya no quedan fuera del selector ni pierden su nombre al
rehidratar una regla. La regresión cubre un motor custom de carretera; los
callbacks avanzados y las APIs legacy sin catálogo siguen parciales.

### #329-VEHICLE-NAME-CATALOG-UI — identidad visible del vehículo

Actualizado: 2026-09-12 (`79d79eaa`). `Vehicle::display_name_with_catalog`
centraliza la resolución del nombre contra `GameState.engine_catalog` y deja
los nombres manuales por encima del modelo. Los títulos y listados de
vehículo, depósito, órdenes, horario, refit, autoreemplazo y detalles usan
ahora esa fuente; un ID NewGRF ya no aparece con el nombre del slot vanilla.
La API legacy `display_name()` conserva el fallback estático para contextos
sin catálogo.

### #329-VEHICLE-RENDER-CATALOG-FALLBACK — fallback visual catalog-aware

Actualizado: 2026-09-12 (`d4c6a7a0`). Los fallbacks del renderer de vehículos
usan `engine_for_vehicle_catalog` y comparten el `EngineDef` activo para
imagen, geometría y posición. Trenes custom conservan su `train_image_index`,
vagones de carbón cambian al sprite cargado según su carga, y barcos con
`ship_image_index = 0xFD` recuperan `original_image_index`; el mismo criterio
se aplica a trailers, sombras, cámaras y previews laterales. Las vistas
NewGRF runtime siguen teniendo prioridad cuando existen; esta etapa cubre el
fallback nativo cuando no se puede resolver una vista custom.

### #329-CARGO-LOCOMOTIVE-CATALOG — guarda de carga con motor runtime

Actualizado: 2026-09-12 (`68a52b47`). La fase de carga consulta el
`EngineDef` del catálogo activo para reconocer una locomotora ferroviaria sin
vagón. Esto conserva el contrato nativo de que la cabeza no transporta carga
por sí sola, incluso cuando su ID sólo existe por Action0/NewGRF; si el
catálogo no conoce el motor, se mantiene el fallback vanilla para saves
antiguos. La regresión cubre capacidad propia en una locomotora custom y
stock de estación intacto.

### #329-VEHICLE-ROAD-STEP-CATALOG — paso vial de vehículo único

Actualizado: 2026-09-12 (`4d3a68f7`). La ruta
`Vehicle::step_with_map_and_accel_and_catalog` ya no pierde el catálogo al
delegar el tick de carretera sin vecinos. El controlador consulta el mismo
`EngineDef` activo para `CB36`, techo de velocidad, potencia, peso y
adelantamiento; las APIs públicas legacy mantienen su fallback vanilla. La
regresión limita a 20 la velocidad de un bus custom y detecta el incremento
incorrecto que producía la ruta vanilla.

### #329-AUTOREPLACE-COMMAND-CATALOG — regla de autoreemplazo

Actualizado: 2026-09-12 (`c4d604f4`). `SetAutoReplaceRule` resuelve el motor
origen y el destino en `GameState.engine_catalog`, con fallback a la tabla
vanilla para saves antiguos. Esto alinea el comando con el selector de la UI y
permite persistir reglas cuyos dos IDs provienen de Action0/NewGRF. La
regresión aplica el comando a dos buses custom y verifica ambos extremos de la
regla.

### #329-VEHICLE-LIST-CATALOG-FIRST-FRAME — sprite inicial de la lista

Actualizado: 2026-09-12 (`777006ac`). `spawn_vehicle_list_row` resuelve el
`EngineDef` de la unidad contra el catálogo runtime antes de crear la fila.
Así, un tren custom conserva desde el primer frame su `train_image_index` y no
presenta durante una reconstrucción la silueta vanilla que el sistema de
capas posterior reemplazaría. La regresión cubre la prioridad del catálogo;
las capas NewGRF completas siguen resolviéndose en el refresco de sprites.

### #329-VEHICLE-PICK-CATALOG-OFFSETS — selección sobre el sprite dibujado

Actualizado: 2026-09-12 (`47534e0d`). El picking del mapa usa ahora los
offsets/tamaño de la vista NewGRF del catálogo activo para calcular el centro
seleccionable. Esto alinea el clic con el fallback visual catalog-aware y deja
el radio y la prioridad por cercanía sin cambios; una vista runtime que aún no
esté materializada conserva el fallback de catálogo.

### #329-VEHICLE-CARGO-LABEL-CATALOG-POS — posición de etiqueta de carga

Actualizado: 2026-09-12 (`162018f3`). Las etiquetas opcionales de carga del
mapa toman la posición de la capa de vehículo que se resolvió en el mismo
`update_vehicles`; esto evita que un sprite NewGRF desplazado deje el texto en
la posición vanilla. El fallback conserva offsets del catálogo y el trabajo
extra queda limitado a partidas con etiquetas de diagnóstico activas.

### #329-CALENDAR-AGING-CATALOG — clase NewGRF en el barrido de calendario

Actualizado: 2026-09-12 (`54be092b`). `process_vehicle_calendar_day` pasa el
catálogo runtime a `age_vehicle_calendar_day_with_catalog`, de modo que la
decisión de aplicar `AgeVehicle` distingue una locomotora de un vagón custom
aunque su ID no exista en la tabla vanilla. La API sin catálogo mantiene el
fallback para consumidores legacy y una regresión evita duplicar el
decaimiento anual de un vagón NewGRF libre.

### #329-AUTORENEW-CLASS-CATALOG — clase de motor en autorreemplazo

Actualizado: 2026-09-12 (`2e1d1fe4`). `pending_autoreplace_for_service` y
`try_autoreplace_vehicle` pasan el catálogo runtime a
`needs_autorenewing_with_catalog`; la API legacy mantiene el fallback vanilla.
Así un vagón NewGRF sin unidad anterior no se ofrece como locomotora
autorrenovable sólo porque su ID no exista en la tabla estática.

### #329-RAIL-PATH-CATALOG — tipo de vía en YAPF

Actualizado: 2026-09-12 (`04bd9568`). Las rutas ferroviarias en vivo pasan el
catálogo runtime al resolver el motor antes de filtrar las teselas por
`required_rail_type`. El contrato cubre la ruta general, los andenes
alternativos, la adjudicación de plataformas y el reroute después de un
head-on; los motores NewGRF ya no caen en Rail por no existir en la tabla
vanilla. La API sin catálogo conserva el fallback legacy y la regresión separa
un corredor Maglev del comportamiento Rail anterior.

### #329-DEPOT-ENGINE-POWER-CATALOG — potencia en salida de depósito

Actualizado: 2026-09-12 (`4eb0edcf`). `tick_train_stay_in_depot_indexed` usa el
`EngineDef` del catálogo activo para la comprobación de potencia cuando la
caché de la cabeza todavía no fue reconstruida. Esto evita apagar un tren
NewGRF válido como si no tuviera motor en su primer tick; los saves sin
catálogo siguen usando la tabla vanilla.

### #329-AIR-FAST-CATALOG — aeronave grande/rápida en crash y sonido

Actualizado: 2026-09-12 (`890529c1`). La propiedad Action0 aircraft
`0x0A` (`AIR_FAST`) se materializa en `EngineDef.is_large_aircraft` y ahora
participa tanto en la decisión de crash como en el sonido de despegue. Un ID
NewGRF fuera de la tabla vanilla conserva su clasificación de jet en ambos
consumidores; los IDs vanilla mantienen el fallback histórico. La API
`aircraft_is_jet` sin catálogo continúa disponible para consumidores legacy.

### #329-RAIL-CLASS-CATALOG — humo, chispas y sonido de túnel

Actualizado: 2026-09-12 (`471f0f32`). Los consumidores de efecto visual por
defecto y el sonido `VSE_TUNNEL` resuelven la clase `EngineClass` del
`EngineDef` activo: `EC_STEAM` produce humo, `EC_DIESEL` humo diésel y
`EC_ELECTRIC`/`EC_MONORAIL`/`EC_MAGLEV` chispas o silencio de túnel. Los
wrappers que sólo reciben un ID mantienen el fallback vanilla para saves y
APIs legacy.

### #329-CONVERT-RAIL-CATALOG — compatibilidad de tren en conversión de vía

Actualizado: 2026-09-12 (`443b1ebb`). `check_convert_rail` consulta el
`required_rail_type` del motor en `GameState.engine_catalog` al verificar un
tren que ocupa la tesela. Esto conserva la conversión atómica y el error
`TrainIncompatibleWithRailType` para un motor NewGRF maglev/monorail frente a
una vía incompatible; los IDs desconocidos siguen usando el fallback vanilla.

### #329-VEHICLE-RENDER-TRACE-CATALOG — posiciones de diagnóstico catalog-aware

Actualizado: 2026-09-12 (`1e6342c4`). `record_render_trace` usa ahora
`vehicle_sprite_pos_at_with_catalog` para las posiciones lógica y extrapolada,
por lo que el CSV opt-in coincide con el sprite que se dibuja cuando un motor
NewGRF aporta offsets o dimensiones custom. La regresión verifica un bus cuyo
offset activo desplaza la posición más de 30 px respecto del fallback vanilla;
la traza conserva sus columnas y semántica de interpolación.

### #329-VEHICLE-PREVIEW-2CC-LIVERY — paleta 2CC de previews

Actualizado: 2026-09-12 (`9bbfeb6f`). Las previews de compra, vista de
vehículo y rotor calculan el esquema de librea de la compañía activa con el
contrato GUI, conservan los canales primario/secundario y hornean
`SPR_2CCMAP_BASE + primary + secondary * 16`; las filas de compra comparten
la clave de caché `(engine, primary, secondary)`. Antes el segundo canal
repetía el primario, por lo que una librea personalizada perdía su color
secundario. La regresión `vehicle_preview_uses_secondary_company_livery_for_2cc`
contrasta `2/9` con `2/2`; callbacks de remapeo que requieren una unidad real
y otros layouts GUI siguen pendientes.

### #329-VEHICLE-SIDE-CONTEXT — contexto real en tiras laterales

Actualizado: 2026-09-12 (`166062cf`). Las tiras laterales de lista, depósito
y detalles conservan una dirección visual fija, pero ya no llaman al resolver
de preview de compra: una unidad NewGRF se resuelve con su id real, cargo,
consist, callbacks y librea de grupo. La regresión
`vehicle_side_layers_use_actual_group_livery` verifica una máscara 2CC con
colores de grupo `4/9`; image types específicos de cada ventana, callbacks de
remapeo sin unidad y otros consumidores GUI siguen pendientes.

### #329-VEHICLE-IMAGE-TYPES — contexto visual en `var 10`

Actualizado: 2026-09-12 (`8bd9c649`). La resolución runtime conserva el
`EngineImageType` en el byte bajo de `var 10` y el índice de `SpriteStack` en
el byte alto: mapa `0x00`, depósito `0x10`, detalles `0x11`, lista `0x12` y
compra `0x20`. La regresión
`runtime_vehicle_layers_receive_purchase_image_type` verifica que un grupo
seleccione una vista distinta para compra frente al mapa; quedan callbacks,
layouts específicos y consumidores legacy pendientes.

### #329-VEHICLE-COLOUR-MAPPING-PREVIEW — callback de paleta en scope GUI

Actualizado: 2026-09-12 (`2155c05b`). Las previews de compra y rotor ejecutan
`CBID_VEHICLE_COLOUR_MAPPING` (`0x2D`) con un `Action2EvalCtx` efímero que
reproduce el motor sin unidad construida, la compañía activa, carga,
capacidad, año/fecha y parámetros del GRF. El resultado conserva `PaletteID`,
bit de librea de compañía, paletas `775..790`, 2CC y `804`; una unidad real
continúa evaluándose sobre una copia para no mutar su storage. El apply de
vehículos conserva el runtime cuando la máscara declara sólo `ColourRemap`,
para que el callback llegue a las ventanas GUI. Las regresiones
`vehicle_preview_applies_colour_mapping_callback` y
`callbacks_ac_vehicle_colour_mapping_respects_mask_and_company_bit` verifican
respectivamente una paleta explícita distinta del color activo y la variante
de API con contexto preparado. Quedan pendientes layouts/call sites GUI
adicionales, invalidación global fuera de la caché de vehículos y callbacks
avanzados; #329 sigue abierta.

### #329-VEHICLE-BUY-ROW-RUNTIME — filas compactas de compra

Actualizado: 2026-09-12 (`3a0e67f1`). Las filas compactas de “Nuevos
vehículos” consultan primero `vehicle_preview_layers`, igual que el panel
grande de detalle, y conservan `newgrf_preview()` como fallback únicamente
cuando el runtime no devuelve una capa. Así una misma ventana no mezcla el
sprite estático con otra vista por `EngineImageType`, SpriteStack, cargo,
callback o paleta del catálogo activo. La suite `ui::buy_window` mantiene 12
tests aprobados; quedan pendientes layouts GUI adicionales y consumidores
legacy fuera del resolver de vehículos.

### #329-VEHICLE-AIRCRAFT-SHADOW-LAYER — sombra con capa custom

Actualizado: 2026-09-12 (`28afcb51`). La sombra de una aeronave reutiliza la
primera capa NewGRF del cuerpo que ya resolvió la misma pose, en lugar de
volver a pedir siempre el sprite vanilla. También adopta sus offsets y
dimensiones para el anclaje auxiliar; si la capa no existe conserva el
fallback catalog-aware. `aircraft_shadow_reuses_custom_body_layer` comprueba
textura e igualdad de la alineación X/Y; quedan pendientes efectos/sombras
NewGRF con contratos avanzados y consumidores fuera de esta ruta.

### #329-VEHICLE-PREVIEW-STATIC-PALETTE — fallback estático con callback

Actualizado: 2026-09-12 (`b7ae1e1b`). Cuando una cadena runtime no devuelve
vistas, el fallback de `newgrf_views` conserva el `PaletteID` calculado por
`CBID_VEHICLE_COLOUR_MAPPING`, incluyendo paletas de compañía, 2CC, crash y
mapas Action5 instalados. El criterio se comparte entre el cuerpo y el rotor,
evitando que la ausencia de una vista runtime vuelva silenciosamente a la
librea primaria. La regresión de preview cubre tanto la ruta runtime como la
estática; quedan pendientes layouts/call sites GUI adicionales y consumidores
legacy fuera del resolver de vehículos.

### #329-VEHICLE-STATIC-VIEW-AFTER-RUNTIME-MISS — vista estática tras fallo runtime

Actualizado: 2026-09-12 (`07008e0a`). Un motor con runtime NewGRF puede no
devolver capas para una combinación concreta de pose, carga o callback aunque
conserve vistas Action1 estáticas. El resolver de entidades usa ahora esa vista
antes del sprite vanilla y aplica el mismo contrato de paleta 2CC/Action5 y sus
metadatos geométricos. `runtime_empty_layers_fall_back_to_static_catalog_view`
verifica píxeles, handle no vanilla, offsets y dimensiones; siguen pendientes
las capas avanzadas y los consumidores fuera de este call site.

### #329-VEHICLE-PICK-RUNTIME-OFFSETS — hit-test con capa runtime

Actualizado: 2026-09-12 (`33a87136`). El click del mapa puede ejecutarse antes
de que `update_vehicles` escriba los transforms del frame, por lo que calcula
la posición con `vehicle_world_position_with_newgrf` cuando están disponibles
los recursos visuales. Así el radio de selección sigue al primer sprite
runtime, incluidos offsets de Action2/SpriteStack; sin esos recursos conserva
el cálculo catalog-aware anterior. `pick_vehicle_uses_runtime_sprite_offsets`
verifica que el centro vanilla no seleccione y el runtime sí; quedan pendientes
el hit-test por bounds completos y consumidores legacy fuera del mapa.

### #329-VEHICLE-PICK-SPRITE-BOUNDS — hit-test por huella visible

Actualizado: 2026-09-12 (`efb35321`). El selector comparte ahora la geometría
de render de cada sprite: rectángulo centrado en sus offsets y dimensiones, o
unión de las capas runtime cuando el vehículo usa `SpriteStack`. Se mantienen
los filtros de visibilidad y la prioridad del centro más cercano, pero ya no se
descartan píxeles válidos por el radio aproximado de 34 px. La regresión
Las regresiones `pick_vehicle_uses_catalog_sprite_offsets` y
`pick_vehicle_uses_union_of_runtime_sprite_stack_layers` comprueban un clic a
35 px dentro de un sprite custom de 80 px, otro a 41 px fuera y una segunda
capa runtime separada de la primera; quedan pendientes callbacks y
consumidores legacy fuera de esta ruta.

### #326/#329-AIRPORT-TILE-COMPANY-PALETTE — máscara de compañía en AirportTile

Actualizado: 2026-09-12 (`f0b31430`). Los sprites Action1/TileSeq de un
`AirportTile` custom comparten ahora la política `MaskedAndRecolored` de
estaciones e industrias. El color del dueño forma parte de la clave del caché
sintético y se aplica a suelo, parents/children BUILD y vistas Action1/3 planas;
la ruta conserva los offsets, la selección Action2 y la relación child con la
fundación. La regresión
`rotated_newgrf_airport_layout_selects_relative_runtime_and_action5_foundation`
comprueba una máscara de rampa autora recoloreada a Green sin aceptar la
textura cruda. La cobertura de aeropuerto pasa 4 tests, además de Clippy
estricto, formato y `git diff --check`. Permanecen pendientes las paletas base
o custom que no usan esta máscara, la matriz exhaustiva de rotaciones/
foundations, sonidos y callbacks de aeropuerto aún no representados.

Corrección posterior (`8c42260f`): la traza `world-draw` de la vista plana
Action1/3 de `AirportTile` conserva el mismo `PALETTE_RECOLOUR_START +
owner_colour` que usa la textura horneada. Así el diagnóstico de paleta no
vuelve a reportar `PAL_NONE` después de aplicar la máscara; las limitaciones
de layouts, paletas restantes, foundations, sonidos y callbacks continúan.

Corrección posterior (`c5b3e166`): un `TileLayout` Action1 con paleta directa
`PALETTE_RECOLOUR_START..=+15` se hornea en el resolver core y llega al cliente
sin máscara pendiente. Las paletas directas no representadas, incluyendo
2CC, ya no pasan como textura cruda: el layout se marca incompleto para usar
fallback. `tile_layout_honours_explicit_company_palette_on_action1_sprite`
cubre ambos caminos; mapas 2CC, paletas custom Action1 con `PALETTE_VAR10`,
transparencia y otros modificadores siguen abiertos.

### #329/#425-OBJECT-2CC-PALETTE — librea de objetos NewGRF

Actualizado: 2026-09-12 (`b96d1448`). El flag `ObjectFlag::Uses2CC` ya se
conserva como `OBJECT_FLAG_USES_2CC`; al construir un objeto, `OBJS.colour`
guarda `colour1 + colour2 * 16` de la librea por defecto de la compañía. El
renderer usa ese byte para hornear las dos rampas en la vista plana y en cada
pieza `TileSeq` de suelo, parent o child, y separa cada combinación en la
caché. `object_sprite_cache_bakes_instance_2cc_and_separates_liveries` y
`object_initial_colour_keeps_default_2cc_livery` cubren píxeles, aislamiento
de texturas y persistencia del color inicial. El callback CB15B conserva su
byte resultante; siguen pendientes paletas custom Action1 con `PALETTE_VAR10`,
transparencia y layouts 16-bit.

Corrección posterior (`80709ae9`): el caché de objetos recibe ahora la tabla
Action5 `0x0A` del runtime y consulta el slot `TWOCC_PALETTE_BASE +
Object::colour` tanto para la vista plana como para cada pieza `TileSeq`. La
tabla forma parte del estado del caché y sus cambios invalidan los handles
horneados; la regresión `object_sprite_cache_bakes_instance_2cc_and_separates_liveries`
comprueba el mapa y la separación de libreas. #329/#425 permanecen abiertas
por los modificadores visuales restantes.

### #326/#329-TILELAYOUT-CUSTOM-ACTION1-PALETTE — mapas estáticos de paleta

Actualizado: 2026-09-12 (`7518216e`). El resolver común de `TileLayout` ya
materializa una paleta Action1 estática como tabla DOS `256×1`, la aplica a
sprites Action1 de suelo, parents y children, y limpia la máscara una vez
horneada. Un mapa ausente, corto o incompatible deja el layout incompleto para
conservar el fallback atómico; las paletas con registro `TLF_PALETTE`,
`PALETTE_VAR10`, transparencia y otros modificadores aún no se fuerzan como
textura cruda. `tile_layout_honours_static_custom_action1_palette` comprueba el
remapeo y su contrato de no doble recolorización; el alcance no cierra #326 ni
#329.

Corrección posterior (`f3d9e2f2`): `TLF_PALETTE` puede desplazar ahora una
paleta custom Action1 dentro de su set, o una paleta directa de compañía dentro
de `775..790`, usando el registro firmado y validando sus límites. Los índices
negativos o fuera del set conservan el fallback atómico; no se acepta todavía
la selección de otra cadena mediante `PALETTE_VAR10`.

### #329-VEHICLE-COLOUR-MAPPING-CONTEXT — contexto completo en consumidores reales

Actualizado: 2026-09-16 (`8829e150`). Los call sites de render de mapa, lista,
depósito, detalles, picking y rotor ya entregan a
`CBID_VEHICLE_COLOUR_MAPPING` el mismo `Action2EvalCtx` catálogo-aware que
resuelve la vista: consist, carga, `var 40/47/B4`, padre, badges, parámetros del
GRF, randomización y generación de paleta. Antes el callback real recibía sólo
`action2_eval_ctx_from_vehicle`, por lo que una selección basada en una
variable de consist podía caer a `CALLBACK_FAILED` aunque la vista runtime sí
fuera resoluble. `vehicle_colour_mapping_uses_prepared_consist_context` fija
esa frontera con `var 0xB4` y la paleta `Green`; las previews ya cubiertas
continúan usando su contexto GUI efímero. Quedan layouts, paletas especiales,
callbacks avanzados y consumidores legacy fuera del resolver común.

### #329-VEHICLE-VISUAL-EFFECT-CONTEXT — contexto completo en humo y chispas

Actualizado: 2026-09-16 (`6aa97ee9`). Los call sites autoritativos de
`TrainSmoke` preparan `Action2EvalCtx` desde la unidad y su consist, enriquecen
badges de vía y parámetros del stack NewGRF, y reutilizan ese contexto para
`CBID_VEHICLE_VISUAL_EFFECT` (`0x10`) y
`CBID_VEHICLE_SPAWN_VISUAL_EFFECT` (`0x160`). CB10 ya puede observar variables
catalog-aware como `0x40`, `0x47` y `0xB4`; CB160 conserva el RNG completo, los
registros `0x100..0x103` y el writeback de PSA del vehículo. Los wrappers de
core sin catálogo siguen disponibles para simulación/callers legacy y
conservan el comportamiento anterior. La regresión
`visual_effect_context_exposes_vehicle_variables_to_cb10` fija la diferencia
entre ambos scopes; permanecen pendientes otros callbacks visuales y
consumidores que todavía no migraron al resolver común.

### #326/#329-NEWGRF-RUNTIME-ONLY-VIEWS — cachés planas sin preview estático

Actualizado: 2026-09-16 (`050da4d3`). Las rutas Action1/3 planas de estación,
industria, casa y objeto pueden recibir gráficos materializados sólo por el
runtime Action2. Sus cachés conservan ahora el índice de vista pedido en la
identidad del handle cuando no hay vistas estáticas; así las orientaciones no
se aliasan en el slot cero. El overlay de estación reutiliza además el
resolver runtime con el contexto preparado, en lugar de descartar el sprite
por no existir en `newgrf_views`. Las regresiones verifican cuatro pares de
handles/píxeles y la selección direccional de estación; el subconjunto
runtime-only pasa siete pruebas. El alcance cubre el fallback/caché de estas
cuatro familias, no layouts TileSeq, paletas especiales, callbacks restantes ni
la invalidación de todos los consumidores: #326/#329/#567 continúan abiertos.

### #326/#329-NEWGRF-CACHE-FINGERPRINT — materialización después de Action2

Actualizado: 2026-09-16 (`725950a1`). Las cachés planas de estación, industria,
casa y objeto separan la resolución de la vista de la creación del handle. El
fingerprint se calcula después de la cadena Action2 e incluye `last_result`
(`var 1C`) y los registros producidos, por lo que un procedimiento o grupo
variational no puede dejar dos píxeles distintos bajo la misma clave. La ruta
de estación reutiliza la vista resuelta para sus offsets y evita evaluarla dos
veces. `object_runtime_cache_separates_previous_action2_result` cubre la
regresión; el alcance no cierra layouts, paletas especiales, callbacks ni la
invalidación global de consumidores: #326/#329/#567 continúan abiertos.

### #326/#329-NEWGRF-REUSE-RESOLVED-VIEW — geometría y textura de la misma evaluación

Actualizado: 2026-09-16 (`779f64c5`). Casas, industrias y objetos in-world
resuelven ahora su vista plana una sola vez por tesela. El descriptor usado
para offsets, bounds y posición se entrega al mismo helper que materializa el
handle, evitando que una segunda evaluación Action2 elija otro sprite o deje
un fingerprint inconsistente. Las 102 pruebas NewGRF verifican las rutas de
render; el alcance no cierra layouts TileSeq, paletas especiales, callbacks ni
la invalidación global de consumidores: #326/#329/#567 continúan abiertos.

### #326/#329-NEWGRF-FLAT-FINGERPRINT-CALLS — road stop y aeropuerto

Actualizado: 2026-09-16 (`5ac3c30d`). Los dos consumidores planos restantes
calculan la identidad de caché después de resolver su vista Action2. El road
stop separa la huella de su layout TileSeq de la del fallback plano; el
airport tile captura el estado final de `var 1C`/registros antes de crear la
textura. Las pruebas dirigidas de ambas familias pasan; no se alteran layouts,
paletas especiales ni callbacks restantes, por lo que #326/#329/#567 continúan
abiertos.

### #326/#329-NEWGRF-AIRPORT-FLAT-FRAME-CACHE — frames estáticos

Actualizado: 2026-09-16 (`aa810a3d`). `AirportTile` plano conserva el frame
`m7` en la variante de caché, tanto para `newgrf_views` estáticas como para la
resolución runtime; la textura ya no queda fijada al primer frame del mismo
`gfx`. Las entradas planas usan además un namespace distinto del bloque de
layouts `TileSeq`, cuyos slots siguen incluyendo `gfx` y capa. La regresión
`airport_flat_cache_keeps_static_animation_frames_separate` comprueba handles y
bytes RGBA distintos. Esto cubre la identidad de la vista plana, no los
callbacks, paletas especiales o layouts restantes; #326/#329/#567 continúan
abiertos.

### #326/#329-NEWGRF-ROADSTOP-SCOPE-FINGERPRINT — variables directas del scope

Actualizado: 2026-09-16 (`a50e729c`). Las cachés planas de `RoadStop` incluyen
ahora en su fingerprint las variables directas `45`, `46`, `47`, `F0` y `FA`
(zona/distancia al pueblo, compañía, facilidades y fecha), además de la vista,
tipo, terreno, road/tram, frame, random y triggers ya cubiertos. La regresión
`road_stop_scope_variables_invalidate_fingerprint` exige una identidad distinta
para cada una; esto evita filtrar la textura de una parada entre instancias con
el mismo spec/gfx. No cubre todavía layouts `TileSeq`, paletas especiales ni
callbacks restantes; #326/#329/#567 continúan abiertos.

### #326/#329-NEWGRF-STATION-SCOPE-FINGERPRINT — variables directas del scope

Actualizado: 2026-09-16 (`295bef63`). El dominio `Station` incorpora las
variables directas que el resolver prepara para las rutas de compra, fallback
y tesela: `41`, `45`, `46`, `47`, `48`, `49`, `82`, `84`, `86`, `8A`, `F0`,
`F1`, `F2`, `F3`, `F6`, `F7` y `FA`. La regresión
`station_scope_variables_invalidate_fingerprint` cambia cada una y exige un
fingerprint distinto, evitando alias entre estaciones con igual spec/gfx pero
distinto pueblo, compañía, aceptación, aeropuerto, historial, facilidades o
fecha. Las variables parametrizadas, registros, padres y estado persistente
siguen cubiertas por `runtime_fingerprint`; no se alteran layouts `TileSeq`,
paletas especiales ni callbacks restantes, por lo que #326/#329/#567 continúan
abiertos.

### #326/#329-NEWGRF-OBJECT-SCOPE-FINGERPRINT — variables directas del scope

Actualizado: 2026-09-16 (`0eebce78`). El dominio `Object` incorpora las
variables directas `42`, `47` y `48` que el resolver escribe para objetos
construidos: fecha, color de instancia y vista. La regresión
`object_scope_variables_invalidate_fingerprint` modifica cada valor y exige
un fingerprint distinto; las claves de materialización conservan además el
color y el índice de vista para sus contratos de paleta/orientación. Las
variables parametrizadas de vecinos, registros, padres y estado persistente
siguen cubiertas por `runtime_fingerprint`; no se alteran layouts `TileSeq`,
paletas especiales ni callbacks restantes, por lo que #326/#329/#567 continúan
abiertos.

Actualización #326/#329-NEWGRF-AIRPORT-ANIMATION-SOUNDS (2026-09-16,
`e0e466d6`): CB152 y CB153 de `AirportTile` propagan sus bits `8..14` como
sonido ambiental con la coordenada de la tesela, y las rutas de construcción,
carga, aceptación y scheduler ya drenan esa cola espacial. CB154 conserva sólo
la cadencia y no interpreta sus bits como sonido, igual que upstream. Las
animaciones de estación también conservan su origen. La fila continúa parcial:
faltan foundations de compositor, rotaciones runtime, paletas base/custom y
la delegación completa de `StationScope`; #326/#329/#567 siguen abiertos.

Actualización #326/#329-NEWGRF-AIRPORT-RELATIVE-ORIGIN (2026-09-16,
`9c0b49c6`): la variable `AirportTile` `0x43` se calcula contra el
`Station::airport.tile` nativo, conservado separado de `Station::pos` para
estaciones intermodales. El origen se mantiene al construir y en el round-trip
STNN; la carga de saves antiguos cae de forma compatible a `pos`. La regresión
de anclas distintas evita que el hangar desplace los offsets de layouts. La
fila sigue parcial por foundations/rotaciones, paletas y callbacks restantes.

Actualización #326/#329-NEWGRF-AIRPORT-REHYDRATE-ORIGIN (2026-09-16,
`3df42a2e`): la carga de `AirportTile` usa el origen
`STNN.normal.airport.tile` cuando está disponible y sólo infiere un ancla desde
la huella para saves legacy sin ese campo. Esto evita aceptar un layout
desplazado cuando el origen nativo no coincide con las teselas visibles; la
regresión `explicit_airport_origin_does_not_reinfer_a_shifted_layout` conserva
ese contrato. Foundations/rotaciones del compositor, paletas y delegación
completa de `StationScope` siguen pendientes.

Actualización #326/#329-NEWGRF-AIRPORT-NEARBY-Z (2026-09-16, `6fc377b8`): la
variable `0x60` de `AirportTile` convierte `GetTileZ` a píxeles para GRF v7 y
anteriores y conserva niveles de tesela desde GRF v8, incluyendo el tipo de
tesela, terreno/agua y pertenencia al aeropuerto. La regresión
`airport_nearby_land_info_respects_grf_version_z_units` fija el contrato para
ambas versiones. Foundations/rotaciones del compositor, paletas y delegación
completa de `StationScope` siguen pendientes.

Actualización #326/#329-NEWGRF-AIRPORT-NEARBY-TYPES (2026-09-16,
`a2964c14`): `AirportTile 0x60` comparte las conversiones comunes de OpenTTD
para árboles de costa (`MP_WATER`) y waypoints viales (`MP_ROAD`). Las
regresiones fijan ambos tipos falsos antes de empaquetar terreno, agua, altura
y pendiente; foundations/rotaciones del compositor, paletas y delegación
completa de `StationScope` siguen pendientes.

Actualización #326/#329-NEWGRF-AIRPORT-TROPIC-ZONE (2026-09-16,
`a225cefe`): `AirportTile` toma el terreno tropical de `TropicZone` en
`MAPT & 0x03`; `MAP7` conserva exclusivamente el frame de animación de la
tesela. Las rutas de construcción y limpieza de estaciones/aeropuertos
mantienen ese nibble al escribir `MP_STATION`, y las regresiones cubren la zona
de selva, el frame con bit 5 y una colocación sobre árbol tropical. La fila
continúa parcial por foundations/rotaciones, paletas y delegación completa de
`StationScope`.

Actualización #326/#329-NEWGRF-AIRPORT-ARCTIC-TERRAIN (2026-09-16,
`ed991210`): el resolver de `AirportTile` ya usa la línea de nieve efectiva
del mundo. `GetTileMaxZ` se aplica a station/airport/house/industry,
`GetTileZ` a water/void y los tipos clear/rail/road/trees consultan sus bits
nativos de nieve, densidad y ground; la ruta visual de Bevy pasa
`TileRenderContext.snow_line_height` a layout, vista plana y foundation. Las
regresiones cubren la comparación estricta y los formatos de suelo; la fila
sigue parcial por foundations/rotaciones completas, paletas y delegación de
`StationScope`.

Actualización #326/#329-NEWGRF-AIRPORT-ANIMATION-SNOW-LINE (2026-09-16,
`233569e5`): los callbacks CB152/CB153 de `AirportTile` reciben ahora la línea
de nieve efectiva también desde `TileLoop`, avance periódico, construcción y
triggers de carga/aceptación. Las variantes con sonidos y RNG global pasan el
valor persistido a `AirportTileScopeResolver`, mientras las APIs legacy
mantienen el default para callers sin `GameState`; `0x41` y `0x60` quedan
alineados con el renderer. La regresión
`airport_animation_scheduler_uses_effective_snow_line` cubre los dos callbacks
con líneas distintas. La fila sigue **parcial runtime**: foundations/rotaciones
exhaustivas, paletas, callbacks y consumidores NewGRF restantes mantienen
#326/#329/#567 abiertos.

### #326/#329-NEWGRF-CANAL-RESOLVER-SPLIT — `CBID_CANALS_SPRITE_OFFSET`

Actualizado: 2026-09-16 (`59261ba9`). La resolución de agua separa ahora las
dos operaciones nativas: primero obtiene el grupo/base Action1 de
`GetCanalSprite` y luego ejecuta `GetCanalSpriteOffset` con una copia del
contexto inicial. Un callback de `CF_WATERSLOPE`, `CF_DIKES` o
`CF_RIVER_EDGE` puede desplazar el slot, pero no alterar el grupo base por
efectos de `last_result`, registros o procedures. Esto impacta directamente
el ground, los diques y bordes que usa `ShipDepot`; la regresión
`canal_offset_callback_does_not_change_base_action1_set` lo fija. La fila
sigue parcial: no se cierran #326/#329/#567 mientras falten layouts, paletas,
callbacks y consumidores NewGRF restantes.

Actualización #326/#329-NEWGRF-AIRPORT-TILE-RANDOM-NIBBLE (2026-09-16,
`6243e322`): el scope de `AirportTile` y el replay de callbacks de animación
ya codifican los bits aleatorios de la tesela como `MAP3[4..7]`, igual que
`GetStationTileRandomBits`. El byte completo anterior contaminaba los bits
16..23 de `var 5F` con campos bajos de `MP_STATION`; esto podía seleccionar
ramas Action2 o semillas distintas en CB152/CB153. Las regresiones de contexto
y replay cubren ambas rutas. La fila continúa **parcial runtime**: todavía
faltan foundations/rotaciones exhaustivas, paletas, delegación completa de
`StationScope` y callbacks/consumidores NewGRF restantes; #326/#329/#567 siguen
abiertas.

Actualización #326/#329-NEWGRF-AIRPORT-TILE-OVERRIDES (2026-09-16,
`28c171f4`, `93751d90`, `371031db`): `AirportTile 0x62` traduce ahora el
`m5` vanilla mediante `airport_tile_overrides` antes de comparar GRFID e id
local, reproduciendo `GetAirportTileIDAtOffset`. Los caminos de animación
reciben la misma tabla desde `GameState`, y el compositor Bevy la usa al
resolver layout, vista plana y `CBID_AIRPTILE_DRAW_FOUNDATIONS`; esto evita que
un save con `subst` pierda el tile NewGRF visible o seleccione otro vecino en
un callback. La regresión de override `24→74` y las suites dirigidas pasan.
La fila continúa parcial: #326/#329/#567 siguen abiertas por los demás
layouts/rotaciones, paletas y consumidores/callbacks NewGRF.

Actualización #326/#329-NEWGRF-AIRPORT-TREE-SHORE-TYPE (2026-09-16,
`06dde409`): el byte `bb` de `GetNearbyTileInformation` para `AirportTile`
ya no clasifica todo bosque con `WaterClass` válida como `MP_WATER`. La
falsificación depende de `GetTreeGround() == TREE_GROUND_SHORE`, y el bit
agua/costa sigue al tipo efectivo, reproduciendo el caso de árbol de orilla y
separándolo del bosque normal. La regresión cubre ambos caminos; la fila sigue
parcial por foundations/rotaciones, paletas y consumidores/callbacks NewGRF
restantes de #326/#329/#567.

Actualización #326/#329-NEWGRF-AIRPORT-FACILITIES-SCOPE (2026-09-16,
`64256c24`): `AirportScopeResolver::0xF0` conserva ahora la máscara
persistida de `BaseStation::facilities` al resolver el parent de un
`AirportTile`; no la reconstruye desde `StopKind`. Las partidas legacy con
facilities cero mantienen el fallback efectivo. La regresión con máscara
`0x09` pasa junto con la batería AirportTile y Clippy estricto; siguen
pendientes la delegación StationScope completa, foundations/rotaciones,
paletas y consumidores NewGRF de #326/#329/#567.

Actualización #326/#329-NEWGRF-AIRPORT-FACILITIES-FILTERS (2026-09-16,
`5decc184`): los filtros de estación padre y vecinos de `AirportTile` respetan
ahora `BaseStation::facilities` mediante `Station::effective_facilities()`;
no exigen que `StopKind` sea Airport. Una estación intermodal Train + Airport
con máscara `0x09` conserva el scope y sus frames/consultas vecinas. La
regresión y la batería AirportTile pasan con Clippy estricto; siguen parciales
la delegación StationScope, foundations/rotaciones, paletas y consumidores
NewGRF de #326/#329/#567.

Actualización #326/#329-NEWGRF-AIRPORT-ORPHAN-CHILD-OFFSET (2026-09-16,
`94e7bfaa`): `DrawCommonTileSeq` ya está reflejado en la ruta `TileLayout` de
`AirportTile` para children sin parent. La entrada usa `DrawGroundSprite` con
sus offsets de pantalla firmados y su profundidad ground; si el tile está sobre
una foundation, se adjunta al parent de foundation. La regresión de composición
verifica el offset, la profundidad y el child posterior unido al parent. La fila
sigue **parcial runtime**: quedan otros productores/layouts, foundations y
rotaciones exhaustivas, paletas, delegación StationScope y callbacks/consumidores
NewGRF restantes de #326/#329/#567.

Actualización #326/#329-NEWGRF-TILE-LAYOUT-ORPHAN-CHILD (2026-09-16,
`68077824`): el contrato de `DrawCommonTileSeq` para un child sin parent se
aplica ahora de forma común a `Station`, `RoadStop`/`RoadWaypoint` y `Object`.
La entrada se dibuja en el pase ground con sus offsets screen-space firmados;
si existe una foundation, conserva la profundidad sortable y queda enlazada a
su parent. La prueba de objeto valida el anclaje exacto y las baterías de
TileLayout, road stop y waypoint pasan con Clippy estricto. La fila continúa
**parcial runtime**: siguen pendientes otros layouts, foundations/rotaciones
exhaustivas, paletas, delegación StationScope y callbacks/consumidores NewGRF
restantes de #326/#329/#567.

Actualización #326/#329-NEWGRF-TILE-LAYOUT-CHILD-OFFSET-SIGNEDNESS (2026-09-16,
`16e4c7ee`): la matriz refleja ahora que `DrawNewGRFTileSeq` convierte
`origin.x/y` de child a `uint8_t`, mientras `DrawRailTileSeq` conserva
`int8_t`. Casas, industrias, objetos y `AirportTile` usan la ruta unsigned;
estaciones, road stops y waypoints permanecen en la ruta signed. La regresión
de objeto con `0xFC` confirma el valor `252`, junto con 23 pruebas dirigidas de
TileLayout y Clippy estricto. La fila continúa **parcial runtime**: siguen
pendientes otros layouts, foundations/rotaciones exhaustivas, paletas,
delegación StationScope y callbacks/consumidores NewGRF de #326/#329/#567.

Actualización #326/#329-NEWGRF-TILE-LAYOUT-CONSTRUCTION-STAGE (2026-09-16,
`3df1fe1c`): casas e industrias pasan ahora su etapa de construcción al
resolver de `TileLayout`. La selección Action1 reproduce
`GetConstructionStageOffset` para sets de 1–4 sprites, tanto en suelo como en
la secuencia BUILD y sus paletas; `TLF_SPRITE`/`TLF_PALETTE` conserva el camino
de offset dinámico registrado. Las regresiones cubren las etapas 0–3 con sets
de tamaños distintos y las baterías dirigidas de core/cliente pasan con Clippy
estricto. La fila sigue **parcial runtime**: otros layouts,
foundations/rotaciones, paletas, delegación StationScope y callbacks o
consumidores NewGRF restantes mantienen abiertas #326/#329/#567.

Actualización #326/#329-NEWGRF-TILE-LAYOUT-PALETTE-MODIFIER-GUARD (2026-09-16,
`5580d7b9`): la matriz registra que las paletas directas de `TileLayout` no se
aplican por el solo hecho de estar presentes. BUILD sigue
`SpriteLayoutPaletteTransform` (`TRANSPARENT|RECOLOUR`) y ground sigue
`GroundSpritePaletteTransform` (`RECOLOUR`); sin esos modifiers la paleta
queda en `PAL_NONE`, incluidos los sprites directos del baseset. La regresión
negativa de estructura y las pruebas de compañía/crash/newspaper/bare-land
fijan el contrato; la fila continúa parcial y #326/#329/#567 siguen abiertas.

Actualización #326/#329-NEWGRF-TILE-LAYOUT-GROUND-CATEGORY-ALPHA (2026-09-16,
`6d66e7f7`): la matriz distingue ahora el color de suelo del color de la
secuencia BUILD. `GroundSpritePaletteTransform` no recibe `to`, por lo que los
grounds de casa, industria, objeto, estación, road stop/waypoint y aeropuerto
se emiten sin alpha de categoría; sólo sus modifiers y paleta directa afectan
la textura. El mismo contrato corrige el suelo de industria vanilla y las
capas ground de `StationGfx` aeroportuario. La prueba de fábrica verifica color
opaco y máscara de transparencia de destino; las 25 pruebas dirigidas de
TileLayout y Clippy estricto pasan. Esto sigue siendo una corrección parcial y
no cierra #326/#329/#567.

Actualización #326/#329-NEWGRF-INDUSTRY-ANIMATED-TRANSPARENCY (2026-09-16,
`5f2408b0`): las capas de `IndustryBuildingAnim` respetan la separación
nativa entre `DrawGroundSprite` y `AddSortableSpriteToDraw`: el suelo animado
permanece opaco y sólo el BUILD animado recibe el alpha de `TO_INDUSTRIES`.
La entidad recalcula el color al crearla y cuando cambia frame o preferencia;
6 pruebas dirigidas y Clippy estricto pasan. La corrección sigue parcial y no
cierra #326/#329/#567.

Actualización #326/#329-NEWGRF-TILE-LAYOUT-DESTINATION-TRANSPARENCY
(2026-09-16, `b3615d7b`): el renderer mantiene separado el ground de la
secuencia BUILD y aplica a esta última el contrato de transparencia de
`DrawCommonTileSeq`. En modo transparente, cada entrada no `OPAQUE` usa la
paleta de destino 802; Action1 hornea la máscara negra con alpha `64/255` y
las referencias directas del atlas usan el equivalente por color. La paleta
original sólo se conserva cuando `OPAQUE` bloquea la transparencia de categoría.
Pasan 17 pruebas de materialización, 27 regresiones de TileLayout, 29 del core
y Clippy estricto. La corrección sigue parcial y no cierra #326/#329/#567.

Actualización #326/#329/#567-SHIP-DEPOT-DESTINATION-TRANSPARENCY (2026-09-16,
`b7ed43ea`, ajuste de traza `6c5b22d7`): la ruta vanilla de `DrawWaterTileStruct` conserva ahora el
contrato de `AddSortableSpriteToDraw` para `TO_BUILDINGS`: las capas 4070..4075
reciben la máscara de destino 802 cuando la categoría está transparente y la
traza conserva `fallback=false` para esas capas materializadas. El agua emitida por `DrawWaterClassGround`,
los diques y los bordes no hereda esa máscara; `IsInvisibilitySet` sigue
suprimiendo únicamente la estructura. Pasan 27 regresiones de ShipDepot,
TileLayout dirigido y Clippy estricto. La corrección es parcial; otros
criterios de #326/#329/#567 —YAPF/regiones, callbacks, consumidores y
framebuffer— siguen pendientes.

Actualización #326/#329/#567-DEPOT-BUILD-DESTINATION-TRANSPARENCY (2026-09-16,
`2bc07e00`): las fachadas BUILD de depósitos rail y road reproducen ahora el
contrato de `DrawRailTileSeq(..., TO_BUILDINGS, ...)`: en modo transparente,
los parents vanilla, NewGRF y Action5 usan la máscara de destino 802. Los
grounds, overlays y la catenaria no heredan el estado de Buildings. Pasan 100
regresiones de depósitos y Clippy estricto; otros producers, callbacks,
consumidores NewGRF y el framebuffer mantienen la cobertura parcial de
#326/#329/#567.

Actualización #326/#329/#567-ROAD-STOP-BUILD-DESTINATION-TRANSPARENCY
(2026-09-16, `4320fe6e`): las capas BUILD de paradas bus/camión vanilla,
drive-through y Action5 usan el parent común con máscara de destino 802 en
modo transparente. La vista plana custom y los children de waypoint siguen
el mismo contrato; el `TileLayout` mantiene la decisión por entrada y la
precedencia `OPAQUE`. Pasan 35 pruebas de `road_stop`, 16 de `road_waypoint`
y Clippy estricto. La cobertura continúa parcial y no se cierran
#326/#329/#567.

Actualización #326/#329/#567-STATION-AIRPORT-BUILD-DESTINATION-TRANSPARENCY
(2026-09-16, `31aed2db`): el pase BUILD de estaciones/waypoints vanilla,
muelles, boyas y `StationGfx` aeroportuario aplica ahora la máscara de destino
802 en modo transparente; el fallback plano de `AirportTile` sigue el mismo
contrato. El techo de vidrio conserva su máscara calibrada y ground/overlays/
catenaria no se mezclan con `TO_BUILDINGS`. Pasan 142 pruebas filtradas por
`station` y Clippy estricto. La cobertura continúa parcial y no se cierran
#326/#329/#567.

Actualización #326/#329/#567-DIRECT-STATION-NEWGRF-BUILD-TRANSPARENCY
(2026-09-16, `7d35fc72`): la vista directa de estación ferroviaria NewGRF que
reemplaza la secuencia final de `DrawRailTileSeq` usa la máscara de destino
802 en modo transparente. No modifica la decisión por entrada de `TileLayout`
ni la calibración del techo de vidrio. Pasan las 142 pruebas de `station`,
Clippy estricto y formato; la cobertura continúa parcial y no se cierran
#326/#329/#567.

Actualización #326/#329/#567-BRIDGE-STRUCTURE-DESTINATION-TRANSPARENCY
(2026-09-16, `eb105e5f`): la matriz incorpora la separación nativa de las
categorías `TO_BRIDGES` y `TO_STRUCTURES`. Tableros, rampas, barandillas,
pilares y capas directas de puentes custom reciben la máscara de destino 802;
HQ, hitos vanilla y vistas planas de objetos NewGRF reciben la misma máscara
para estructuras. Los `TileLayout` siguen resolviendo `OPAQUE` y paletas por
entrada, mientras ground, foundations y catenaria permanecen fuera del cambio.
Pasan 78 pruebas de puente, 2 de estructuras y Clippy estricto; la cobertura
continúa parcial y no se cierran #326/#329/#567.

Actualización #326/#329/#567-HOUSE-INDUSTRY-DESTINATION-TRANSPARENCY
(2026-09-16, `811d453c`): las vistas directas NewGRF y las capas BUILD vanilla
de casas e industrias respetan ahora la máscara de destino 802 para
`TO_HOUSES`/`TO_INDUSTRIES`; los grounds y foundations quedan fuera del bit de
transparencia. Las capas animadas de industria actualizan la misma máscara al
cambiar frame. El renderer corta el ascensor de casa y los `draw_proc` de
industria cuando el edificio ya fue emitido transparente, manteniendo el
contrato de `DrawTile_Town`/`DrawTile_Industry`. Pasan 85 pruebas filtradas y
Clippy estricto. La cobertura sigue parcial y no se cierran #326/#329/#567.

Actualización #326/#329/#567-INDUSTRY-EFFECT-VISIBILITY (2026-09-16,
`717c8587`): los efectos de industria equivalentes a
`EV_CHIMNEY_SMOKE`/`EV_COPPER_MINE_SMOKE`/`EV_BUBBLE` ya no reciben alpha de
categoría. El estado transparente u oculto de `TO_INDUSTRIES` los hace
invisibles durante el ciclo, conservando posición, frame y ordenamiento para
cuando la categoría vuelva a visible. Pasan 46 pruebas focalizadas y Clippy
estricto; la cobertura de #326/#329/#567 continúa parcial y no se cierran.

Actualización #326/#329/#567-DIRECT-DEPOT-ROADSTOP-BUILD-TRANSPARENCY
(2026-09-16, `899dcc08`): las rutas directas de fachadas BUILD de road stops y
depósitos rail/road aplican la máscara de destino 802 para `TO_BUILDINGS`,
incluyendo grupos NewGRF y sustituciones Action5. Las secuencias `TileLayout`
no se alteran: mantienen el color intermedio hasta que `OPAQUE` y la paleta
directa se resuelven por entrada. Pasan 135 pruebas focalizadas y Clippy
estricto; la cobertura continúa parcial y no se cierran #326/#329/#567.

Actualización #326/#329/#567-TREE-CANOPY-DESTINATION-TRANSPARENCY
(2026-09-16, `2b5cc62f`): el pase sortable de árboles aplica la máscara de
destino 802 para `TO_TREES` en las copas, incluyendo las capas combinadas que
siguen al primer parent. El ground y el ajuste de media pendiente no heredan
la transparencia. Pasan 6 regresiones focalizadas y Clippy estricto; la
cobertura continúa parcial y no se cierran #326/#329/#567.

Actualización #326/#329/#567-ROADSIDE-DETAIL-DESTINATION-TRANSPARENCY
(2026-09-16, `c490f712`): los faroles y árboles laterales de `DrawRoadDetail`
ya no se materializan siempre blancos. Los faroles siguen `TO_HOUSES`, los
árboles `TO_TREES`; la ruta transparente usa destino 802 y la oculta suprime
el parent, sin afectar ground, obras, overlays ni catenaria. Pasan 31 pruebas
de transporte y Clippy estricto; la cobertura continúa parcial y no se
cierran #326/#329/#567.

Actualización #326/#329/#567-LOCK-STRUCTURE-DESTINATION-TRANSPARENCY
(2026-09-16, `0256f78b`): el stream BUILD de `DrawWaterLock` aplica ahora el
contrato de `TO_BUILDINGS` a sus capas custom, Action5 y vanilla. La máscara
transparente es destino 802 y la invisible suprime los parents; el fallback
separa agua y estructura sólo en esos modos, sin cambiar diques, bordes ni
ground de superficie. Pasan 24 pruebas focalizadas y Clippy estricto; la
cobertura continúa parcial y no se cierran #326/#329/#567.

Actualización #326/#329/#567-CATENARY-DESTINATION-TRANSPARENCY
(2026-09-16, `a3c14603`): la matriz registra que los consumidores de
`TO_CATENARY` —rail, carretera, estaciones, depósitos, túneles y puentes—
materializan la transparencia como destino 802 (`64/255`) y no como tinte
blanco. Los grupos custom `ROTSG_CATENARY_BACK/FRONT` sobre puentes reciben
la misma normalización antes de ser hijos del parent estructural. No se
modifican `ROTSG_GROUND`, `ROTSG_OVERLAY`, las superficies ni el modo oculto.
Pasan 64 pruebas filtradas y Clippy estricto; la cobertura sigue parcial y no
se cierran #326/#329/#567.

Actualización #326/#329/#567-SIGN-STATION-LABEL-TRANSPARENCY
(`c8c7fd87`): los productores de texto del viewport reflejan ahora el
contrato de `TO_SIGNS`. Los carteles de usuario transparentes usan un marco
de destino 802 y texto blanco opaco; los carteles de GameScript no agregan
marco. Las etiquetas de estaciones/waypoints cambian a `TextColour`, sin
panel, usando `SHADE_LIGHTER` de la rampa de compañía o gris claro para
estaciones neutrales/fantasma. La invisibilidad sólo omite carteles de usuario,
igual que `ViewportAddKdtreeSigns`; no se mezclan los labels de pueblos, que
siguen fuera de `TO_SIGNS`. Pasan 3 pruebas de carteles, 6 de estaciones y
Clippy estricto; la cobertura de #326/#329/#567 continúa parcial y no se
cierran issues madre.

Actualización #326/#329/#567-TEXT-EFFECT-VISIBILITY (`8b92e5ab`): los popups
de ingresos y el texto de carga de diagnóstico quedan alineados con
`DrawTextEffects`: `TO_TEXT` transparente u oculto no los pinta ni los vuelve
un sprite con alpha, pero conserva sus timers, movimiento y estado para
reaparecer si la preferencia cambia durante su vida. Se elimina el helper de
alpha de texto sin consumidores. Pasan 1 regresión de modos, 3 de popups, 3 de
vehículos y Clippy estricto; la cobertura de #326/#329/#567 sigue parcial y no
se cierran issues madre.

Actualización #326/#329/#567-BRIDGE-RAMP-MIDDLE-TRANSPARENCY (`70c8a2c5`):
el renderer separa la semántica nativa de puente entre cabeceras/rampas y
segmentos intermedios. Las primeras quedan sólidas bajo `TO_BRIDGES`
transparente u oculto; los segundos aplican destino 802 a deck de
carretera/tranvía, overlays Action5/custom y reserva PBS. `TO_CATENARY` no se
hereda de ese bit. Pasan 79 pruebas de puente, incluida la regresión de
rampas/colores; la cobertura de #326/#329/#567 continúa parcial y no se
cierran issues madre.

Actualización #326/#329/#567-DYNAMIC-VISUAL-REMAP (`8f325966`): el contrato
de remap separa la capa materializada de los visuales transitorios. Vehículos,
OVNIs, FX, humo de vehículos, burbujas, popups y destellos conservan su entidad
durante un rebuild de representación en detalle; cargas de partida y overview
los eliminan, y la flota se recrea sólo cuando no queda una instancia viva.
Las animaciones ligadas a tiles no se preservan porque deben regenerarse con la
nueva capa del mapa. Pasan 1.575 tests del cliente y la cobertura de
#326/#329/#567 continúa parcial; no se cierran issues madre.

Actualización #326/#329/#567-PALETTE-REAL-CLOCK (`8cd4cbd2`): los consumidores
visuales del ciclo de paleta para agua y faro/estadio leen `Time<Real>`, no el
reloj virtual de la simulación. Así la velocidad del juego no altera su
cadencia, mientras el run condition sigue apagándolos durante pausa o con
`FullAnimation` desactivado. Pasan 2 pruebas del faro, 5 del agua y Clippy
estricto; siguen pendientes el contador exacto al reanudar, otros ciclos,
paletas/producers y la composición global, por lo que no se cierran las issues
madre.

Actualización #326/#329/#567-INDUSTRY-FIZZY-REAL-CLOCK (`2a99e89f`): las
capas de fábrica de bebidas que consumen el ciclo `fizzy_drink` ya no leen el
reloj virtual de la simulación. El consumidor visual usa `Time<Real>`, igual
que la ruta de paleta de OpenTTD, de modo que cambiar la velocidad del juego
no acelera ni ralentiza la animación. La cobertura de industria/callbacks,
layouts, paletas restantes y compositor continúa parcial; no se cierran las
issues madre.

Actualización #326/#329/#567-PALETTE-EXACT-COUNTER (`8424a54a`): el renderer
comparte el contador `u16` de `DoPaletteAnimations`, avanza `+8` por pasada
permitida y aplica las fórmulas `EXTR`/`EXTR2` directamente. Los consumidores
de agua, fuego de refinería, `fizzy_drink`, faro/estadio y radio ya no dependen
de un tiempo de pared discretizado ni mantienen fases separadas. Pasan 569
pruebas render ejecutables, 1 ignorada, 1.577 tests del cliente y Clippy
estricto; la cobertura de #326/#329/#567 continúa parcial y no se cierran
issues madre.

Actualización #326/#329/#567-PALETTE-PAUSE-CLOCK (`ae70e27d`): el ciclo de
presentación usa ahora `PaletteAnimationClock`, alimentado con delta real y
detenido por el gate de pausa/animación completa. Agua, fuego de refinería,
`fizzy_drink`, faro/estadio y radio leen la misma fase, eliminando tanto la
dependencia de `Time<Virtual>` como el salto acumulado durante una pausa. Pasan
16 pruebas focalizadas, 1.576 tests del cliente y Clippy estricto; la cobertura
de #326/#329/#567 continúa parcial y no se cierran issues madre.

Actualización #326/#329/#567-TUNNEL-PORTAL-SEGMENTED (`c7495351`): el portal
`RTSG_TUNNEL_PORTAL` custom que se dibuja como child de la catenaria publica
también `ViewportSortableSegmentedChild` y `ViewportSortableSegmentedSource`.
Así la base Action5 y el portal conservan su PNG completo para el recorte local
de cada banda, sin perder el orden atómico del `SpriteCombine`. La regresión
verifica las dos fuentes bajo el parent de cable; la cobertura de composición y
callbacks/consumidores NewGRF sigue parcial y no se cierran issues madre.

Actualización #326/#329/#567-BRIDGE-COMBINE-SEGMENTED (`766ae4b7`, `697ea82c`):
las capas de puente combinadas ya no quedan limitadas a `ViewportSortableChild`
cuando su llamada nativa tiene bounds reconstruidos. La baranda frontal
vanilla/Action0, la catenaria trasera, el deck Action5, la reserva PBS y el
overlay de tranvía publican `PromotableChild`, `SegmentedChild` y su fuente
completa, con la inserción del parent estructural y el orden local del bloque.
Las regresiones verifican la estructura frontal, catenaria, tranvía y PBS; los
grupos `ROTSG_BRIDGE/OVERLAY/CATENARY_*` específicos que siguen en el helper
legacy requieren una etapa posterior para derivar sus bounds desde el sprite
NewGRF. La cobertura continúa parcial y no se cierran issues madre.

Actualización #326/#329/#567-BRIDGE-ROAD-GROUPS-SEGMENTED (`959a57e8`):
`ROTSG_BRIDGE`, `ROTSG_OVERLAY` y `ROTSG_CATENARY_BACK` específicos de carretera
se materializan como children segmentados con las `back_bounds[offset]` de
`DrawBridgeRoadBits`. El sprite decoded conserva su fuente completa; el
parent promovido recibe una identidad determinista derivada de RoadType,
selector e índice de vista, separada de los IDs vanilla. La regresión verifica
los tres grupos custom bajo el mismo parent trasero; la suite completa queda en
1.577 tests, 2 ignorados, y la cobertura de #326/#329/#567 sigue parcial.

Actualización #326/#329/#567-FIELD-FENCE-COMBINE-SEGMENTED (`8605cac0`):
el bloque nativo `DrawClearLandFence` conserva ahora su primer sprite como
parent y sus tres posibles cercas siguientes como children segmentados. Los
bounds reproducen el extent común 16×16×(4+`GetSlopeMaxPixelZ`) y los offsets
de esquina sólo alteran la posición visual; el orden de combinación queda
determinista en NW→NE→SW→SE. La regresión de `MP_CLEAR` verifica los cuatro
sprites y la fuente completa de cada child; la cobertura de composición y de
otras familias NewGRF continúa parcial y no se cierran las issues madre.

Actualización #326/#329/#567-VEHICLE-SPRITESTACK-COMBINE-SEGMENTED
(`76b7f9de`): `DoDrawVehicle` combina la secuencia de sprites de cada unidad,
no el consist completo. El renderer conserva esa frontera: el cuerpo o
trailer es el parent y las capas NewGRF 1–7 son children promovibles y
segmentables con `Vehicle::bounds`, orden local y fuente completa. Los
callbacks que terminan la pila dejan sus ranuras ocultas y sin metadatos de
promoción; los callbacks que cambian imágenes u offsets actualizan la fuente
sin restaurar el Z ya ordenado. La regresión cubre cabeza y trailer sin cruzar
parents; la suite queda en 1.577 tests, 2 ignorados y Clippy estricto. La
cobertura de callbacks/consumidores, otros combines y compositor global sigue
parcial, por lo que no se cierran las issues madre.

### #326/#329-STATION-CUSTOM-FOUNDATIONS — resolución y compositor

El parser conserva los flags Action0 `0x13` de foundations custom y el runtime
de estación invoca el Action2 de relocación con `param1=2` y
`layout | (edge_info << 16)`, limpiando el registro temporal y leyendo el bloque
desde `0x100`. Se cubren las dos familias nativas: foundations extendidas de
una pieza y foundations compuestas con `StartSpriteCombine`; la continuidad
NW/NE se aplica antes de resolver las piezas y el renderer conserva bounds
16×16×7, offsets NFO y superficie `FOUNDATION_LEVELED`. Los children del
combine publican fuente completa, `PromotableChild` y `SegmentedChild` para el
clipping por banda, con fallback al foundation vanilla si falta el grupo o una
imagen materializable.

Estado: **parcial runtime**. Hay regresiones focalizadas de `core`, estación y
compositor, además de 1.577 tests del cliente, 2 ignorados y Clippy estricto.
Quedan pendientes otros callbacks/consumidores NewGRF, captura raster y la
composición global; no se cierran #326/#329/#567.

### #326/#329/#567-TREE-CLIMATE-PALETTE — draw vanilla por clima

Actualización (2026-09-16, `72a40e20`, `bf71e943`): el productor vanilla de
`MP_TREES` conserva el tipo global de `m3`, selecciona las filas árticas,
rainforest, cactus, subtropicales y toyland de `tree_land.h`, y aplica las
filas árticas extra cuando la densidad de nieve es ≥2. Las entradas toyland
con `PALETTE_TO_*` se expanden a las siete etapas y se recolorean en una
caché RGBA por `(sprite, PaletteID)`; la traza mantiene la paleta por copa
después del orden `StartSpriteCombine`. Las regresiones de tablas, atlas y
spawn pasan 1.583 tests del cliente, 2 ignorados y Clippy estricto. Esto cubre
el draw vanilla y no cierra las issues madre: quedan otros producers,
callbacks/consumidores NewGRF, composición global y captura raster.

### #326/#329/#567-AIRPORT-TILE-PSA-SCOPES — `7C` y `\2psto`

Actualización (2026-09-16, `8b5eb1e6`, `0c482f3f`): el contexto de
`AirportTile` marca el scope self sin PSA y conserva la tabla persistente sólo
para el parent. El motor genérico devuelve “variable no disponible” para
`7C[param]` self, aplica el default de Action2 y no escribe con `\2psto`;
el parent mantiene su camino persistente. Las regresiones cubren la lectura,
el writeback y el contexto real; pasan 2.824 tests de core, 1 ignorado y
Clippy estricto. Es una corrección de contrato de scopes, no un cierre de
paridad completa: debe auditarse el backing store propio del aeropuerto frente
al de la estación y quedan otros callbacks/consumidores y compositor.

### #326/#329/#567-AIRPORT-TILE-NEARBY-TYPES — byte de tipo de `0x60`

Actualización (2026-09-16, `6bb40854`): `AirportTile` conserva el tipo nativo
`MP_TUNNELBRIDGE=9` para túneles y puentes, independientemente de si la
estructura es ferroviaria o vial, y mantiene los tipos crudos no cero de
`MAPT`, incluido `MP_OBJECT=10`, para mapas importados. El empaquetado de
`GetNearbyTileInformation` y las regresiones de rail tunnel/road bridge quedan
alineados con OpenTTD. Pasan 2.825 tests de core, 1 ignorado y Clippy estricto;
la cobertura de vecinos sigue parcial y no se cierran las issues madre.

### #326/#329/#567-AIRPORT-TILE-OILRIG-BOUNDARY — AirportTile vs. OilRig

Actualización (2026-09-16, `fcd02189`): `AirportTileScopeResolver` y el
scheduler aplican la frontera nativa `IsAirport(tile)`. Los mapas generados
usan `TileKind::Airport`; los SAV usan `MP_STATION` más
`StationType::Airport` en `MAP6`. Un `StationType::Oilrig` no se considera
tesela de aeropuerto aunque su `BaseStation` tenga facilidad aérea: conserva
el servicio de FTA, `airport_tiles` y el camino visual de agua, pero no recibe
variables de contexto `AirportTile`, información de vecino del mismo
aeropuerto, radar/animación legacy ni selección como candidato o ancla
NewGRF. Las estaciones mixtas conservan sus teselas Airport reales. Las
regresiones focalizadas cubren Action2 y `station_tile_anim`; pasan 2.827 tests
de core, 1 ignorado y Clippy estricto de la librería. El lint de
`--all-targets` sigue incluyendo 261 avisos preexistentes en tests; esta etapa
no los mezcla con el contrato de aeropuerto y la cobertura de las issues madre
sigue parcial.

### #326/#329/#567-BRIDGE-SPECIFIC-ORPHAN — grupos NewGRF sin fachada parent

Actualizado: 2026-09-16 (`9b0bfbd3`). Los grupos específicos de puente que
resuelven una imagen (`ROTSG_BRIDGE`, `ROTSG_OVERLAY` y catenaria) ya no quedan
como sprite suelto cuando la fachada trasera del `StartSpriteCombine` no pudo
materializarse. El fallback emite el grupo como parent sortable autónomo con
la caja, profundidad y ordinal de `AddSortableSpriteToDraw`; si la fachada sí
existe, la imagen mantiene su child `Promotable`/`Segmented` y la fuente
completa para clipping. La regresión
`orphan_bridge_specific_group_becomes_sortable_parent` fija el prisma
`16×16×1`, el Z y la ausencia de child artificial. No se altera la selección
Action2 ni se aproxima ninguna paleta; quedan abiertos otros combines,
layouts, callbacks y la comparación de framebuffer, por lo que #326/#329/#567
siguen parciales.

### #326/#329/#567-BRIDGE-PBS-ORPHAN — reserva PBS sin fachada parent

Actualizado: 2026-09-16 (`a9bc705a`). La reserva PBS de un puente que
materializa su imagen pero no obtiene la fachada trasera del combine se emite
como `ViewportSortableParent` autónomo mediante el mismo helper que los grupos
específicos NewGRF. Se conservan `BridgeTracePlacement`, bounds, profundidad y
ordinal; el camino con fachada mantiene el child `Promotable`/`Segmented`. La
regresión focal de puentes pasa junto con 1.586 tests del cliente, 2 ignorados y
Clippy estricto. El contrato sólo cubre este fallback de compositor y no cierra
las issues madre.

### #326/#329/#567-BRIDGE-VANILLA-ORPHAN — overlays sin fachada parent

Actualizado: 2026-09-16 (`211bb551`). La catenaria trasera vanilla, el deck
Action5 y el overlay de tranvía usan el fallback `ViewportSortableParent`
autónomo cuando el parent trasero combinado no se puede materializar. La
colocación conserva `BridgeTracePlacement`, bounds, profundidad y ordinal; con
fachada continúa el child `Promotable`/`Segmented`. La regresión ejercita los
tres roles y la suite queda en 1.587 tests del cliente, 2 ignorados, con Clippy
estricto verde. El alcance es sólo de compositor y no cierra las issues madre.

### #326/#329/#567-AIRPORT-TILE-FLAT-COMPOSITOR — fallback plano

Actualizado: 2026-09-16 (`20a3df19`). Las vistas planas Action1/3 de
`AirportTile` que no tienen `TileLayout` se registran como `sortable` y ahora
materializan ese contrato: en terreno plano la imagen es un
`ViewportSortableParent` con bounds derivados de offset/dimensiones, profundidad
de fuente e inserción estable. En terreno nivelado se conserva el vínculo
`ViewportSortableChild` con la foundation, sin crear un prisma independiente.
La regresión `airport_flat_cache_keeps_static_animation_frames_separate`
comprueba los dos frames, sus handles y la entrada al compositor. La suite del
cliente pasa con 1.587 tests y 2 ignorados, más Clippy estricto y
`git diff --check`. La fila sigue parcial: no cubre `TileLayout` adicional,
rotaciones completas, paletas base/custom, callbacks ni la comparación raster
de una matriz de aeropuertos; #326/#329/#567 permanecen abiertas.

### #326/#329/#567-AIRPORT-TILE-DIRECT-TRANSPARENT — paleta directa 802

Actualización (2026-09-16, `c753924f`): el consumidor visual de
`AirportDrawTileLayout` ya materializa referencias directas del baseset con
`PALETTE_TO_TRANSPARENT` cuando el wire conserva el modificador correcto.
`ground` usa `RECOLOUR`; las capas `BUILD` usan `TRANSPARENT`; la máscara
resultante es negra con alpha `64/255`, equivalente a oscurecer el framebuffer
en el blitter nativo. La tabla no declara soporte ficticio para 2CC, paletas
custom o mapas Action5 cuando el atlas sólo tiene una textura RGBA. Las
regresiones cubren la resolución airport, anchors NFO y ambas rutas directas;
la suite del cliente pasa con 1.583 tests y 2 ignorados. La cobertura de
paletas NewGRF y de las issues madre sigue parcial.

### #326/#567-SHIP-DEPOT-RASTER-CROP — comparación aislada del depósito

Actualización (2026-09-16): el fixture `mvp_openttd_ship.sav` se capturó a
512×512, zoom 1, origen 32,32 y se comparó con OpenTTD 15.3. El diff global
es de 1/262.144 píxeles y cae en la boya vecina (`256,245`); el recorte naval
de 120×90 tiene `AE=0`, incluyendo las fachadas 4070..4075 y sus anclas NFO.
La evidencia confirma paridad del depósito en esta escena, no de toda la
matriz de agua/vecinos ni de los consumidores NewGRF. El píxel de la boya se
mantiene como residual independiente para la siguiente auditoría; #326/#567
siguen abiertos.

### #326/#329/#567-PALETTE-INITIAL-PHASE — estado inicial del renderer

Actualización (2026-09-16, `5aa725c7`): el contador compartido de
`DoPaletteAnimations` inicia en `8`, porque la referencia ejecuta una pasada
desde `GfxInitPalettes` antes del primer draw. La ruta de radio conserva el
frame vigente al materializar boyas nuevas o al reconstruir visuales mientras
`FullAnimation` está desactivado; no aplica un tinte aproximado ni altera
boyas custom. La regresión de sistema cubre la fase inicial congelada y la
captura de `mvp_openttd_ship.sav` queda en paridad raster exacta
(`0/262.144`, sin hotspots) contra OpenTTD 15.3. Pasan 1.585 tests del
cliente, 2 ignorados y Clippy estricto. La cobertura de callbacks/paletas
NewGRF, vecinos y compositor permanece parcial; no se cierran las issues
madre.

### #326/#329/#567-RAILTYPE-GROUND-PASS — `DrawGroundSprite` y foundations

Actualizado: 2026-09-16 (`b1b90b1c`). Las vistas planas Action3 de
`RTSG_GROUND`, `RTSG_OVERLAY`, `RTSG_GROUND_COMPLETE` y la reserva PBS ya no
se registran como `sortable` cuando el draw proc nativo llama a
`DrawGroundSprite`. El renderer conserva el ancla NFO/recorte de la vista y
usa la profundidad `ground`; si `DrawFoundation` abrió un padre, registra el
sprite como child con el `extra_offs_y` de `DrawTrackSprite` y lo enlaza a
`ViewportSortableChild`. La regresión
`custom_rail_ground_keeps_nfo_anchor_outside_sortable_pass` fija la frontera
plana. La cobertura es parcial: no cierra #326/#329/#567 por layouts completos,
paletas especiales, pendientes/rotaciones y otros producers.

### #326/#329/#567-NEWGRF-FLAT-BUILDING-SORT — `IndustryTile` y `Object`

Actualizado: 2026-09-16 (`58479e34`). Las vistas Action1/3 que llegan por la
ruta plana de industria u objeto se distinguen del suelo `DrawGroundSprite`:
en una tesela plana abren un `ViewportSortableParent`, conservando el ancla
NFO, la caja derivada de offset/dimensiones, profundidad de fuente y ordinal
local. En una pendiente, la vista sin `TileSeq` permanece child de la
foundation, que es el contrato de compatibilidad ya ejercitado por
`sloped_newgrf_industry_overlay_is_child_of_foundation`. El objeto conserva la
paleta de `DrawTileLayout`: rampa única desde `PALETTE_RECOLOUR_START` y dos
rampas desde `TWOCC_PALETTE_BASE + Object::colour`. Esto corrige el compositor
sin afirmar soporte para layouts `BUILD`, paletas directas custom ni Action5.
La suite completa del cliente pasa con 1.590 tests, 2 ignorados y Clippy
estricto; #326/#329/#567 continúan parciales y abiertas.

### #326/#329/#567-NEWGRF-STATION-FLAT-BUILDING-SORT — fallback Action1/3

Actualizado (2026-09-16, `886841d5`): la ruta simple de estaciones
ferroviarias y waypoints que resuelve una vista Action1/3 publica un parent
`sortable` en plano, con bounds conservadores desde `DecodedSprite` y el
ordinal de capas BUILD posterior a la catenaria. La traza conserva la paleta
de compañía y el mismo ancla NFO; en una tesela inclinada registra y materializa
el sprite como child de `FOUNDATION_LEVELED`. La caja plana se comparte con los
fallbacks de industria/objeto. La regresión plana comprueba bounds, inserción y
profundidad y la inclinada conserva el parent de foundation. Pasan 1.591 tests
del cliente, 2 ignorados y Clippy estricto. Esto no implica soporte completo de
layouts `TileSeq`, callbacks, paletas/Action5 ni cierre de las issues madre.

### #326/#329/#567-NEWGRF-ROADSTOP-FLAT-BUILDING-SORT — fallback de depósitos

Actualizado (2026-09-16, `3bf99f08`): la vista simple Action1/3 de un
`RoadStopSpecDef` se registra como `sortable` en terreno plano y se materializa
con `ViewportSortableParent`, bounds derivados del ancla NFO, profundidad de
fuente y ordinal BUILD después de la catenaria. Una foundation conserva la
relación child y el offset de pantalla del draw inclinado. La regresión
`flat_newgrf_road_stop_view_joins_global_sort` cubre bounds, inserción y
profundidad; la suite completa pasa con 1.592 tests, 2 ignorados y Clippy
estricto. Layouts `TileSeq`, callbacks, paletas/Action5 y la validación raster
siguen fuera de este subalcance, por lo que no se cierran las issues madre.

### Observabilidad de vistas de carretera (`f982b116`)

Las vistas Action1/2/3 de carretera y tranvía que se resuelven para suelo,
waypoints, paradas y overlays de depósito ahora entran en `world-draw` como
evidencia `trace_only`. El registro conserva selector, índice, offsets y
dimensiones NFO y marca `sprite.source:"newgrf"`; usa una identidad sintética
estable porque `DecodedSprite` no conserva el ID global del GRF. El comparador
las excluye de la contención de IDs vanilla, sin ocultar la fila del JSONL.
Esto mejora la auditoría de selección y de foundation child, pero no declara
completos los callbacks ni los layouts dinámicos de RoadType; #326/#329/#567
siguen abiertas.
