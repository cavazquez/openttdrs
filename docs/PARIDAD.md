# Paridad OpenTTD ↔ openttdrs

Madurez, mapeos C++↔Rust, gaps, UI, divergencias y oráculos. Roadmaps de
producto: [PLANIFICACION.md](PLANIFICACION.md). La matriz única de
compatibilidad `.sav` está en
[`parity/sav-compatibility.md`](parity/sav-compatibility.md); pin JSON y
capturas siguen en `docs/parity/`.

**Referencia vigente al 2026-12-19** · OpenTTD 16.0, commit
`c86acf0b05839aa7b973bef5f8591a60caa8a13a`. Sobre la base `0a353515` se
revisaron las diferencias frente a 15.3 y se abrió el
[plan de paridad con 16.0](#paridad-con-openttd-160). La
[auditoría del proyecto](audits/2026-12-19-openttd-16.md) distingue las pruebas
con el ejecutable oficial, las comparaciones de código y las pruebas pendientes.
El [plan de jugabilidad y fluidez](#jugabilidad-y-fluidez) cubre desde la primera
respuesta visible hasta el ritmo de la simulación con muchos vehículos.
El [diario de primeras llegadas](parity/primeras-llegadas-16.md) incluye la
comparación del marco y del seguimiento de la locomotora en Sonwood Oeste.
Las capturas, mapas y recorridos históricos conservan su referencia original.

**Antecedente del 2026-09-19** · Se abrió el
[corte V1 de aceptación acotada](parity/acceptance-v1.md) solicitado para el
resumen del README. Fija fixtures, tolerancias, exclusiones y veinte tareas
atómicas nuevas, además de #582/#583 de Snap. El corte alpha anterior
#568–#577 conserva su evidencia; el acceso guiado retirado no vuelve al cliente.
El verde V1 sólo acredita su contrato, no paridad general. Los quince padres
históricos siguen retirados como `not planned`; sus brechas técnicas permanecen.
Las menciones posteriores a padres «abiertos» son registros del corte de
evidencia de cada sección, no instrucciones para reactivarlos. Ver la
[auditoría anterior](audits/2026-09-18-direction.md) y el
[plan vigente](parity/continuous-work-plan.md).

**Distribución alpha (2026-09-19):** el corte se publicó como
[prerelease `v0.1.0-alpha.1`](https://github.com/cavazquez/openttdrs/releases/tag/v0.1.0-alpha.1)
y [Snap Store `latest/edge`](https://snapcraft.io/openttdrs) para Linux amd64
(revisión 1). Esa revisión Snap tiene un bloqueo de arranque conocido. El fix
y smoke local de `0.1.0-alpha.2` están en `84144747`, con assets empaquetados y
raíz read-only; falta acreditar la revisión instalada/distribuida para cerrar
#582/#583. Distribuir el cliente no certifica paridad global, compatibilidad
universal de saves, NewGRF ni multijugador.

Para investigar una discrepancia de render de una partida `.sav`, seguir la
[metodología de paridad raw → semántica → draw](parity/METODOLOGIA_RENDER_SAV.md).
Cuando esa evidencia ya coincide pero el resultado compuesto difiere, usar el
[contrato de captura raster focalizada](parity/WORLD_SCREENSHOT_SCHEMA.md).

La paridad de mapas aleatorios se audita por estado lógico, no por capturas
gigantes: [`parity/random-map-matrix.md`](parity/random-map-matrix.md) separa
la apertura de `.sav` (15/15 exactos en la última matriz) de la generación con
el mismo seed (brecha de producto aún abierta). Las comparaciones Toyland 512²
de las seeds `1330935378` y `1330935379` coinciden en las seis fases
(`landscape`→`trees`) después de alinear el RNG de `TileLoop_Trees`, la
pendiente efectiva y la admisión de bocas viales existentes. Esto es evidencia
acotada a esas seeds/configuración; no se extiende a la paridad completa del
mapa ni a otras geometrías o fases posteriores. El control Arctic 512²
`1330935382` también quedó exacto en las seis fronteras después de alinear
`TileLoopTreesAlps` con el RNG global y contar agua fluvial en el escalado de
faros. RMAP-123 además alinea `RiverMakeWider` con `IsValidTile` en el borde
`MP_VOID` y conserva el `MAP2` de 16 bits cuando `RoughSnow` ocupa el byte
alto. RMAP-124 aplica también `CheckBridgeSlope` al preflight de puentes
municipales: las cuatro seeds árticas 512² (`1330935378`–`1330935381`) quedan
exactas en `landscape`→`trees`, comparando teselas y bloques 4×4; la
generalización del clima permanece abierta. RMAP-139 agrega al comparador los
ajustes explícitos de ríos (`amount_of_rivers`, `min_river_length`,
`river_route_random`) y `water_borders`; las combinaciones verificadas en
temperate 256²/512² dan cero diferencias raw y 4×4 en las seis fronteras.
La ampliación RMAP-140/141 comprobó además `arctic` 512² (seed
`1330935378`, por defecto y con `amount_of_rivers=1`, `min_river_length=2`,
`river_route_random=1`, `water_borders=0`) y `tropic` 512² (seed
`1330935380`): las seis fronteras dieron 0 teselas y 0 bloques 4×4 distintos.
Toyland 1024² (seed `1330935381`) excedió el timeout de 120 s del oráculo y no
se cuenta como evidencia.

## Estado canónico actual

**Corte V1 histórico: 2026-09-19 · base inspeccionada `84144747`.** La revisión
de código, fixtures y GitHub encontró tolerancias visuales universales en las
57 ventanas, pruebas TCP que pueden retornar sin conexiones y objetivos GS
que no filtran por cargo. Los criterios y límites se fijan en
[acceptance-v1.md](parity/acceptance-v1.md). Pasaron 95 tests seleccionados de
construcción, PBS, FTA y ruta vial/JSON; eso no equivale a CI completa, una
matriz raster nueva ni todos los contratos V1 aprobados.

**Corte de auditoría histórico: 2026-09-18 · `main` publicado `ca698e50`.**
Referencia: OpenTTD 15.3, commit
`14ec60f248547d4d062a1160f0fc26d742319888`. En esa base, CI fallaba en formato
y fuzz por su lockfile; la auditoría local también detectó 261 diagnósticos de
Clippy en tests del core y 266 en tests del cliente. No se declara validación
completa ni paridad nueva para aquella base. Sus cuatro bloqueos se resolvieron
en #568–#571; el corte de producto posterior se confirmó con la
[CI verde de `aa8fe3d9`](https://github.com/cavazquez/openttdrs/actions/runs/35433985317).
[Evidencia y alcance de revisión](audits/2026-09-18-direction.md).

El manifiesto [`active-backlog.json`](parity/active-backlog.json) fija la fecha,
base y lista de tareas **del corte 16.0**. Su checker comprueba consistencia
local; el estado remoto se contrastó al crear los issues. La base inspeccionada
es anterior al cambio documental para evitar autorreferencia; no representa
una certificación completa de ese commit.

### Evidencia técnica acumulada

Las capacidades de las matrices mantienen su evidencia fechada. Los siguientes
conteos y afirmaciones de validación pertenecen al corte histórico indicado;
no sustituyen el resultado de CI del 2026-09-18.

**Corte técnico histórico: 2026-09-05 · `main`, validado localmente hasta el commit
publicado `ad369c46` (base funcional `25d026a7`; el runtime de cargos custom,
la frontera SAV, el monitor de carga, los pesos vial y ferroviario, la CTT de
scopes de estación/parada e `IndustryTile`, la CTT de vehículos/refit y las
órdenes de refit de estación, incluido `CARGO_AUTO_REFIT`, quedan actualizados
en este corte; RMAP-147–152 además observan pools, estado constructor y la
traza ordenada de intentos industriales por fase).
Referencia: OpenTTD 15.3, commit
`14ec60f248547d4d062a1160f0fc26d742319888`.** Este corte y sus adendas
conservan el mapeo y la evidencia técnica; no definen la prioridad de producto.

Validación de este corte: formatter y clippy estricto en core/cliente, **2.048**
tests de core y **1.081** tests ejecutados del cliente (2 ignorados), además de
la regresión integrada de CTT de vehículos y RMAP-152; los conteos anteriores
son históricos.

El pin es la referencia de evidencia: un checkout local de OpenTTD con otro
commit o cambios sin confirmar sirve para investigar, pero no para declarar
paridad hasta regenerar la evidencia contra este pin.

Corrección vigente del corte: `26a915db` conecta al runtime los campos
`INDY.accepted[].history`, `accepted[].accumulated_waiting`,
`INDY.produced[].history` y `valid_history` para cargos representables; las
entregas, transferencias, el barrido diario y el rollover mensual los
actualizan, y el writer los reemite. Las frases de tablas antiguas que indiquen
que esos campos son sólo passthrough quedan superadas por este corte. Cargos
custom y callbacks sin call site siguen siendo brechas reales.

Corrección vigente adicional (`566ce56a`, completada en `a2a0ce35`): el importador distingue la frontera
`SLV_55`; los saves anteriores usan slots relativos al clima y los modernos usan
IDs globales en `STNN`, `INDY`, `VEHS` y `LGRP`. Los cargos custom `31..63` se
rehidratan como `CargoType::Custom` aun sin catálogo, se conservan en stocks,
packets e historiales y el writer moderno vuelve a emitir los 64 IDs globales.
El esquema JSON v27 acepta arrays custom de 32 entradas de saves anteriores y
materializa el slot 63 en el runtime. Nombre, peso, CTT y callbacks económicos
todavía dependen del `CargoSpec` activo. El corte SAV validó **2.033**
tests de core y **1.064** de cliente (2 ignorados), además de formatter, clippy y
la batería documental.

Actualización vigente adicional (`6266171f`): `ScriptCargoMonitor` acepta un
`CargoType::Custom` cuando su `CargoSpec` está registrado en el catálogo activo,
valida el mismo límite que OpenTTD y acumula entregas/recogidas usando el ID
global de seis bits. Sin `CargoSpec` el cargo continúa rechazándose (`-1`), y la
integración Squirrel/GameScript completa, textos y demás scopes siguen abiertos.

Actualización vigente adicional (`b32b87f4`): la física de carretera y la
ferroviaria reciben el catálogo `CargoSpec` activo y aplican `prop 0x0F`
(`weight`) a la masa cargada de buses, camiones, tranvías y consist ferroviarios.
Un peso NewGRF explícito ya modifica aceleración, esfuerzo tractor y
`cached_weight_t`; si falta la spec o el peso es cero se conserva el fallback
vanilla. La multiplicación `freight_trains`, el resto de settings económicos y
las propiedades CTT fueron separadas en el bloque siguiente.

Actualización #329-CARGO-TRAIN-WEIGHT-063 (2026-09-04, `b32b87f4`):
`ConsistChanged` suma el peso de cada unidad cargada con `CargoSpec::weight` y
recalcula `cached_weight_t`/esfuerzo tractor después de `LoadUnloadStation`,
incluidos motores vanilla, vagones y cargos custom registrados. La carga ya
afecta la aceleración ferroviaria del mismo tick sin reconstruir la topología
antes de cargar; la regresión `consist_changed_includes_active_custom_cargo_weight`
fija 8 unidades de peso 32 como 16 toneladas. El setting
`vehicle.freight_trains` todavía no está modelado, por lo que la escala de
trenes de carga y el resto de propiedades económicas siguen parciales.

Actualización #329-CARGO-FREIGHT-SETTING-064 (2026-09-04, `15c8bfcf`):
`GameState` persiste `vehicle.freight_trains` con el rango nativo `1..=255` y
default `1`; `PATS` lo lee/escribe con la versión `SLV_39` y los saves legacy
anteriores a esa frontera vuelven al default. `CargoSpec::is_freight` decide
qué cargas reciben el multiplicador, por lo que pasajeros y otros cargos no se
alteran. La masa resultante se usa en todos los rebuilds de consist y se
refresca después de cargar/descargar. La toolbar ya permite cambiar presets
habituales; la edición arbitraria tipo slider, las propiedades CTT y los demás
settings económicos continúan parciales.

Actualización #329-CARGO-FREIGHT-UI-065 (2026-09-04, `5e0938ff`):
`SetFreightTrains` valida el rango nativo y recalcula inmediatamente la masa de
los consist ferroviarios. El menú Ajustes expone el ciclo
`1/2/4/8/16/32/64/128/255` con etiqueta sincronizada al estado y conserva el
valor elegido al guardar JSON/SAV. La secuencia es un control compacto, no una
declaración de paridad completa de la ventana avanzada de settings.

Actualización #329-CARGO-CTT-066 (2026-09-04, `b25a2362`): las tablas CTT
explícitas ya invierten el label real de un `CargoSpec` custom (por ejemplo,
`TOFU`) en vez del label sintético `CSTM`. Las variables parametrizadas de
`StationScopeResolver` y `RoadStopScopeResolver` (`60`–`65`/`69`) recorren los
cargos custom registrados y sólo publican pares local↔global con ida y vuelta
válida; el renderer pasa el catálogo activo a ambos contextos. Las APIs legacy
sin catálogo conservan el fallback vanilla y no inventan una identidad.
CB140/141/142, industria y GUI ilimitada todavía requieren propagar el
catálogo en sus propios call sites. `AirportTiles` ya recibe tanto el catálogo
de cargos como el de aeropuertos para su scope padre; #329 sigue abierto.

Actualización vigente del corte: `036fda1f` implementa el monitor efímero de
carga compatible con `_cargo_pickups`/`_cargo_deliveries`: codificación nativa
de `CargoMonitorID`, activación explícita, reset al consultar y saturación a
32 bits. Las entregas a industrias y pueblos actualizan los monitores y
`GameState` expone las cuatro consultas y la limpieza por compañía. El mapa no
se persiste; bindings de GameScript y cargos custom siguen fuera del alcance.

Actualización #329-INDUSTRY-PRODUCED-HISTORY-050 (2026-09-03, `26a915db`):
los historiales `INDY.produced[].history` se actualizan por salida al
transferir o cargar directamente, giran con la ventana nativa de 61 registros
y se reemiten desde el estado runtime al guardar. La evidencia cubre
importación, transferencia, rollover y chunk; cargos custom y callbacks sin
call site siguen fuera del alcance.

Actualización #329-INDUSTRY-CARGO-MONITOR-051 (2026-09-03, `036fda1f`):
`CargoMonitor` reproduce el layout de bits y la semántica saturante/reset de
OpenTTD. `DeliverGoodsToIndustry` registra cada porción aceptada en la entidad
industria y en el pueblo de la estación; la aceptación restante se registra en
la segunda llamada de entrega. Las recogidas se acreditan sólo al confirmar la
entrega final. El runtime queda disponible desde `GameState`, sin persistencia
en JSON/SAV; bindings de GameScript, exclusividad y cargos custom permanecen
parciales.

Actualización #329-INDUSTRY-EXCLUSIVE-SUPPLIER-052 (2026-09-03, `470499ea`):
`INDY.neutral_station` y `INDY.exclusive_supplier` ya se importan, hidratan
en las entidades vivas y se reemiten con la codificación nativa
(`REF_STATION`/`Owner`). `STNN.base.owner` conserva compañías y
`OWNER_NONE`; `station.serve_neutral_industries` se lee/escribe en `PATS` y
respeta la compatibilidad anterior a `SLV_SERVE_NEUTRAL_INDUSTRIES`. La
entrega directa y el transporte de producción aplican la asociación neutral y
comparan la exclusividad contra el propietario de la estación, como
`DeliverGoodsToIndustry`. Regresiones cubren importación, exportación,
round-trip, selección de estación y rechazo por propietario. Permanecen los
bindings de GameScript, cargos custom no representables, reatachación cuando
falta el catálogo y los demás callbacks/scope; #329 continúa abierto.

Actualización #329-SCRIPT-CARGO-MONITOR-053 (2026-09-03, `8be6bbc6`): la
fachada pública `ScriptCargoMonitor` expone los cinco métodos de
`OpenTTD` (`GetTown/IndustryDeliveryAmount`,
`GetTown/IndustryPickupAmount` y `StopAllMonitoring`). Las consultas validan
compañías 0–14, cargos válidos del clima y la existencia del pueblo/industria;
ante un parámetro fuera de rango devuelven `-1` sin activar estado. El reset,
la saturación y la efimeridad siguen delegados al monitor runtime. Quedan
pendientes cargos custom, reatachación cuando falta el catálogo y los demás
bindings/scope de `GameScript`; #329 continúa abierto.

Actualización #329-INDUSTRY-SAV-054 (2026-09-03, `eb6bd78d`): el writer
`INDY` conserva como passthrough opaco las filas `accepted`/`produced` con
slots de cargos que no se pueden resolver sin el catálogo NewGRF. El
round-trip mantiene waiting/stock, rate, fechas, acumuladores e historiales,
pero esos cargos siguen sin ejecución económica ni callbacks hasta instalar
su `CargoSpec`; #329 continúa abierto.

Actualización #329-INDTILE-ANIMATION-055 (2026-09-03, `c88518c4`):
`IndustryAnimationTrigger` separa los cinco eventos de `IndustryTile` de la
pasada visual. CB25 `TileLoop` sólo se ejecuta sobre visitas, `IndustryTick`
al intervalo de producción y `CargoReceived` después de confirmar la entrega;
CB26/CB27 avanzan únicamente la lista de teselas activas. La regresión cubre
que un tick visual no active CB25. `CargoDistributed`,
`ConstructionStageChanged`, sonido, scopes restantes y cargos custom siguen
parciales; #329 continúa abierto.

Actualización #329-INDTILE-ANIMATION-056 (2026-09-03, `aa289076`):
`CargoDistributed` queda conectado después de una distribución efectiva a
estaciones; la máscara no se confunde con `IndustryTick` y el callback usa la
huella/PSA parent de la industria. `ConstructionStageChanged`, sonido, scopes
restantes y cargos custom siguen parciales; #329 continúa abierto.

Actualización #329-INDTILE-ANIMATION-057 (2026-09-03, `ca2939a7`):
`ConstructionStageChanged` queda conectado al alta inicial y a los cambios de
etapa observados por `TileLoop`. La primera llamada conserva el flag upstream
`var 18 |= 0x100`; las transiciones posteriores usan el ordinal sin extensión.
Ambos caminos hidratan el parent/PSA de la industria y tienen regresión del
callback. Sonido, scopes restantes, cargos custom y generación automática
siguen parciales; #329 continúa abierto.

Actualización #329-INDTILE-CARGO-ACCEPTANCE-058 (2026-09-03, `67ef8101`):
la aceptación exacta de carga de teselas de industria NewGRF ya se evalúa en
runtime. CB2C selecciona los tres slots locales de 5 bits y CB2B sus cantidades
de 4 bits con contexto de tesela/industria, CTT y writeback de PSA. La tabla
exacta alimenta la cobertura de estaciones y `unload_vehicles`, evitando que
un callback cero vuelva a aceptar `Goods` por el proxy genérico. Cargos custom
no resolubles, reatachación económica y callbacks restantes siguen parciales;
#329 continúa abierto.

Actualización #329-CUSTOM-CARGO-RUNTIME-059 (2026-09-04, `bd613e2a`): los
`CargoSpec` NewGRF conservan `(GRFID, local_id)` y reciben slots globales
`31..62`. Esos 32 cargos ya atraviesan `CargoStock`, `StationGoods`, packets,
industria, cobertura, producción/entrega, pagos, ratings, cargodist, refit y
autoreplace cuando el catálogo está instalado. No cambia el wire format SAV:
las filas custom sin catálogo, los slots `63+`, la CTT/GUI/variables completa y
los callbacks sin call site siguen parciales y no se declaran paridad completa.

Actualización #329-VEHICLE-CARGO-SLOT-077 (2026-09-04, `a2a0ce35`): el rango
ejecutable se alinea con `NUM_CARGO = 64` de OpenTTD; `CargoType::Custom(32)`
(ID global 63) ya atraviesa stocks, antigüedad de espera, `StationGoods`,
packets y las filas modernas de SAV. El JSON propio sube a v27 y acepta arrays
custom legacy de 32 entradas. Los IDs `64+` no son cargos válidos de OpenTTD;
GUI/variables ilimitadas y scopes económicos restantes siguen pendientes.

Actualización #329-VEHICLE-CUSTOM-REFIT-078 (2026-09-04, `61e0c53b`):
`CBID_VEHICLE_CUSTOM_REFIT` (`0x163`, bit 9 de `VehicleCallbackMask`) ya se
ejecuta para cada cargo conocido al calcular las opciones de refit. `param1`
lleva la máscara de `CargoClass` del cargo (incluido `CargoSpecDef::classes`)
y `param2` el slot local de la CTT explícita del GRF; sin CTT se aplica el
fallback por versión (`climate_slot` para GRF v1..6 y `bitnum` desde v7).
`CALLBACK_FAILED`/`0` dejan la máscara sin cambios, `1` incluye y `2` excluye;
resultados inválidos son no-op. La decisión catalogue-aware se usa en el
comando de refit, el ciclo de órdenes de depósito, los refits pendientes y
`ReplaceChain`/autoreplace. Las regresiones cubren CTT custom, clases, los
cuatro retornos y la frontera sin runtime. GUI/variables ilimitadas, scopes
económicos y otras callbacks/propiedades de vehículos siguen abiertos; #329
continúa abierto.

Actualización #329-VEHICLE-REFIT-COST-079 (2026-09-04, `4a80e6d3`): el parser
conserva la propiedad Action0 `refit_cost` (tren `0x1C`, road `0x1A`, barco
`0x13`, aeronave `0x15`) en `EngineDef`. El runtime ejecuta
`CBID_VEHICLE_REFIT_COST` (`0x15E`) con `CargoClass`, subtipo y slot local CTT;
decodifica el factor signed de 14 bits y el bit 14 de permiso de autorefit, y
usa la propiedad Action0 cuando el callback falla o no está instalado. El
factor se convierte al índice de precio correcto (doble para trenes) y se cobra
por unidad en refit manual, órdenes de depósito y autoreplace, respetando
fondos insuficientes. Las regresiones cubren los cuatro parsers, retorno
firmado, CTT custom y diferencia de coste en autoreplace. El permiso de
autorefit y las cadenas articuladas multiunidad aún requieren cobertura
completa; GUI/variables ilimitadas, scopes económicos y callbacks restantes
mantienen #329 abierto.

Actualización #329-VEHICLE-REFIT-COST-080 (2026-09-04, `acbc3675`):
`autoreplace_cost` recorre ahora la cadena que `ReplaceChain` va a reconstruir
y suma el coste CB15E de cada unidad con regla de reemplazo, incluida la
trasera dual-head. Las piezas articuladas generadas por CB16 se excluyen porque
se destruyen y materializan de nuevo; no se cobra dos veces por ellas. La
regresión de dos unidades verifica que el coste pasa de una a dos conversiones
cuando ambas cambian de motor/carga. El permiso de autorefit para estaciones y
las cadenas articuladas completas siguen pendientes; #329 permanece abierto.

Actualización #329-VEHICLE-STATION-REFIT-081 (2026-09-04, `92e8aee2`): las
órdenes de estación conservan `refit_cargo`/`auto_refit` en JSON y en `ORDL`;
`0xFD` (`CARGO_AUTO_REFIT`) y `0xFF` se distinguen al importar/exportar y los
IDs globales custom `31..63` se rehidratan cuando el slot es representable. La
fase de carga ejecuta el refit antes de filtrar capacidad o seleccionar stock,
incluso sin mercancía esperando; el auto-refit elige el cargo aceptado con más
stock, aplica `CBID_VEHICLE_REFIT_COST` y el bit 14 por unidad, recalcula CB36 y
descuenta el coste de forma atómica. También se conserva `Vehicle::refit_cap`
en refit manual, refit de depósito y autoreplace para que el tipo no se pierda
antes del primer packet. La selección de stock y el balanceo de capacidad son
un recorte determinista: faltan la reserva de siguiente estación, la selección
completa de `HandleStationRefit`, cadenas articuladas con tipos heterogéneos y
la UI que crea/edita este modo. #329 permanece abierto.

Actualización #329-VEHICLE-VISUAL-EFFECT-082 (2026-09-04, `b1df2500`): el
runtime ejecuta `CBID_VEHICLE_SPAWN_VISUAL_EFFECT` (`0x160`) para el modelo
avanzado elegido por CB10. Core decodifica contador, centrado/rotación y los
cuatro registros `0x100..0x103` (tipo y offsets signed X/Y/Z), persiste `7C` y
el renderer compartido materializa `F1`/`F2`/`F3`/`FA` con rotación según la
dirección. Los modelos reservados/desactivados no llaman CB160 y un fallo no
degrada a humo vanilla; depósitos, túneles, puentes, vehículos ocultos,
parados y trenes que revierten quedan suprimidos como en OpenTTD. El call site
compartido ya cubre trenes, carretera, barcos y aeronaves. Sigue siendo
parcial por sprites/sonidos locales, consist completo y la proyección exacta
de `auto_center`/offsets en todas las escalas; #329 permanece abierto.

Actualización #329-VEHICLE-VISUAL-EFFECT-083 (2026-09-04, `5682ef1c`): la ruta
estándar de `CBID_VEHICLE_VISUAL_EFFECT` (`0x10`) ya no queda limitada a
trenes. Cuando un GRF selecciona vapor, diésel o chispa sin el bit avanzado,
el renderer emite el efecto para carretera, barcos y aeronaves, conserva el
offset `0..15`, aplica la corrección de longitud de tren y respeta la inversión
visual. La decisión de velocidad, humo y estados ocultos comparte las reglas
de `ShowVisualEffect`; los valores `VE_DEFAULT` de vehículos no ferroviarios
siguen desactivados como en OpenTTD. Persisten como brechas los sprites/sonidos
locales, consist completo y la proyección exacta de offsets en todos los zooms;
#329 permanece abierto.

Actualización histórica #329-VEHICLE-VISUAL-EFFECT-084 (`25d026a7`): los
offsets `x/y/z` de CB10 y CB160 se convierten ahora desde coordenadas de mundo
OpenTTD mediante la proyección isométrica del cliente. El `z` del efecto ya no
se mezcla con el tercer componente sortable de Bevy: desplaza la altura visual,
mientras el orden de dibujo sigue siendo el de la tesela. Esto corrige la
posición del humo vanilla (`z=10`) y de registros avanzados en todos los zooms;
quedan pendientes sprites/sonidos locales, composición completa de consist y
sorter/viewport.

Corrección vigente (2026-09-04): la auditoría posterior encontró escala doble,
centrado invertido de trenes cortos y pérdida del offset al animar. El estado y
la evidencia independiente se mantienen en
[VEHICLE-VISUAL-EFFECT-085](parity/newgrf-callback-matrix.md#329-vehicle-visual-effect-085--posición-y-continuidad-de-efectos).
Las afirmaciones anteriores de posición exacta quedan reemplazadas por ese
alcance; #326/#329 siguen abiertos.

Actualización de animaciones de vehículos (2026-10-02): el ciclo CB160 `FA`,
las pruebas diferenciales y las brechas restantes se mantienen en
[movimiento y animaciones](parity/vehicle-animation-parity.md). El alcance
de esta etapa es el ciclo y conjunto de sprites del efecto; no cierra
#326/#329 ni certifica recorridos o emisión completa.

Leyenda: **alta** = jugable y ampliamente probado; **media** = funcional con
semántica parcial; **inicial** = primer corte utilizable; **ausente** = todavía
no existe. Ningún nivel implica compatibilidad binaria o de red con OpenTTD.

| Área | Estado vigente | Evidencia y límite principal |
|---|---|---|
| Tick y determinismo | **Alta** | Tick de 27 ms, RNG/orden autoritativo, hash canónico, replay y save/load deterministas |
| Carretera | **Alta funcional / media exacta** | Construcción, paradas bahía/drive-through, circulación izquierda/derecha, seguimiento y adelantamiento. Las cadenas articuladas NewGRF ya se materializan al comprar/reemplazar, se sincronizan detrás de la cabeza usando historial road persistido (incluidas separaciones de varias teselas) y se dibujan como children; la catenaria de superficie, paradas viales/waypoints y puentes usa las tablas vanilla y el fallback NewGRF correspondiente, y respeta `RoadStopSpecFlag::NoCatenary`. Falta fidelidad exhaustiva de tráfico/YAPF, tranvías y callbacks restantes |
| Ferrocarril | **Alta funcional / media exacta** | Consists, railtypes, ENTRY/EXIT/COMBO, PBS/YAPF, túneles/puentes y plataformas. Los oráculos externos aún cubren escenarios acotados |
| Economía y carga | **Media** | Catálogo multi-clima (#224/#273): pagos Oil/Wood tropic, Farm dual-output, packets/transfer/CargoDist; los contadores acumulativos `u64` saturan pagos NewGRF negativos a cero sin alterar el crédito firmado; NewGRF/cargos custom incompletos |
| Pueblos e industrias | **Media** | I/O por clima (#224/#273): UI fundación Arctic/Tropic/Toyland; layouts/gráficos aún parciales |
| Órdenes y horarios | **Media-alta en core / media en UI** | Full-load all/any, no-load/no-unload, transfer, non-stop/go-via, stop-location, refit de depósito y de estación (`CARGO_AUTO_REFIT` incluido), condicionales y timetable-start; la UI no expone todo |
| Fiabilidad y servicio | **Media en core / inicial en UI** | Averías normales/reducidas/OFF configurables desde Ajustes, intervalos días/porcentaje, servicio y autoenvío a depósito; falta el editor completo de intervalos/unbunch |
| Aviones | **Media** | Aeropuertos FTA, compra, vuelo, ruido y crashes; presentación y casos límite incompletos |
| Barcos | **Parcial → media MVP (#268)** | Infra acuática + `ChooseShipTrack`-like (path A*/cache), `FindClosestShipDepot` BFS, arrival dock/depot (8,8) / buoy ≤3, ocupación esclusa (bitset), golden interno tick pos/dir/z/orden. Residual: YAPF ship/water regions completas, goldens externos vs OpenTTD 15.3 |
| Guardado propio JSON | **Alta** | Formato versionado con migraciones y determinismo mid-run |
| Compatibilidad `.sav` | **Inicial-media** | Import/export interoperable de un subconjunto. La cobertura exacta, incluyendo la diferencia import vs export, está en [`parity/sav-compatibility.md`](parity/sav-compatibility.md); release ejecuta la matriz OpenTTD 15.3 sin `SKIP` |
| NewGRF | **Media de parseo / media de runtime** | Catálogos Action0/3/5 amplios y callbacks reales de estaciones, road stops, casas, industrias, cargos y vehículos (CB10/11/12/13/15/16/24/25–28/31/33/140–149/163). Los layouts estáticos de aeropuertos `Airports` conservan el `gfx` global de cada `AirportTile` y el renderer los consume por tesela con fallback vanilla; SAV conserva además tipo, layout, rotación y huella, y reatacha la variante exacta cuando el catálogo coincide. `AirportTiles` ya parsea frames/status/speed/triggers y badges de Action0 y ejecuta `CB0x152` (Built/TileLoop/NewCargo/CargoTaken/AcceptanceTick), `CB0x153` (next frame) y `CB0x154` (speed), con lista animada persistida, parámetros de cargo en `var18` traducidos por la CTT del GRF, variable `0x42` con la zona del pueblo más cercano, variable `0x7A` por la tabla de badges y `AirplaneTouchdown` conectado a las fases de vuelo; quedan foundations de compositor, rotaciones runtime y sonidos. Vehículos ya resuelven Action2 real por carga, sprite-stack de hasta ocho capas, wagon overrides de Action3 y CB16 con codificación GRF <8/≥8, espejo, IDs locales byte y extendidos (`ExtendedByte`, hasta 14 bits) y writeback `7C`; `CBID_VEHICLE_CUSTOM_REFIT` ejecuta por cargo con `CargoClass`/CTT local y decide inclusión/exclusión en refit manual, órdenes y autoreplace. La compra y el autoreemplazo de trenes y vehículos de carretera materializan las cadenas, enlazan unidades, conservan unidades del jugador y usan el catálogo activo. El movimiento vial sincroniza las piezas detrás de la cabeza con historial persistido multi-tesela y el renderer consulta la dirección invertida para las unidades marcadas como children. Los Action2 deterministas de vehículos ya respetan los tipos de scope parent (`0x82/0x86/0x8A`) y los random parent/relative (`0x83/0x84`) con contexto del padre inmediato, offsets firmados y el tramo especial del primer vehículo contiguo con el mismo motor. Variable `61` puede consultar var `62` con un segundo offset relativo del vehículo seleccionado y var `0x60` cuenta los IDs locales presentes desde esa unidad. Las listas de badges nativas de vehículos, tipos de vía y aeropuertos se traducen mediante GlobalVar `0x18`, se guardan en sus catálogos y alimentan las variables soportadas. Las industrias NewGRF aplican las dos tasas/cargos de salida, stocks separados y la matriz de multiplicadores de insumos al fundarse; las teselas de industria comparten ahora un contexto runtime entre vistas planas y `TileSeq` con random `m3`, etapa, terreno, zona/posición/frame, vecinos `0x60`–`0x62`, badges `0x7A` y variables parent de stock/producción. CB29/CB35 ejecutan los cambios de producción diarios/mensuales y CB15F el nivel inicial. Los grupos Action2 `IndustryProductionSpriteGroup` v0/v1/v2 se parsean, se resuelven desde Action3 y se consumen parcialmente en CB1/CB2: entradas pendientes, salidas legacy/adicionales y `again`; al importar y exportar `INDY`, las listas `accepted`/`produced` conocidas conservan sus entradas, stocks, rates y metadata de fundador/fechas/tipo/flags/año, incluida la fecha de última aceptación por cargo. El scope padre reexpone esos campos y `0xB4`/`0x6E` con los offsets nativos. `INDY.psa` y el pool `PSAC` ya se importan, hidratan y reemiten para las industrias, conservando índices y 256 registros por fila; `INDY.accepted[].history`, `accepted[].accumulated_waiting`, `INDY.produced[].history` y `valid_history` se hidratan y actualizan en runtime para cargos representables, con la ventana nativa completa de 61 registros, y se reemiten al guardar. Quedan pendientes el writeback de teselas, storages de otras entidades, scope/escala completa, mutaciones económicas fuera de esos caminos y cargos custom no mapeables. Los labels vanilla respetan el clima activo; los labels de cargos custom siguen limitados por el modelo de `CargoType` fijo. Los roadtypes resuelven `ROTSG_BRIDGE`/`ROTSG_OVERLAY`/`ROTSG_CATENARY_BACK/FRONT` tanto en superficie como en paradas viales y waypoints, incluyen el fallback vanilla `SPR_TRAMWAY_BASE` con sus 119 sprites extraídos, y respetan `NoCatenary`; la configuración activa `NGRF` ya se reconstruye desde SAV (archivo, GRFID, versión y parámetros); siguen pendientes `OBJS`/`OBID` estructurales. Ver las [matrices Action0/3/5](parity/newgrf-action0-matrix.md) y de [callbacks](parity/newgrf-callback-matrix.md) |
Actualización aeroportuaria #326 (2026-09-07): el picker lista los aeropuertos
NewGRF habilitados y conserva un índice Action0 exacto (también al rotar con
clic derecho); query, ghost y execute llevan el id global y ese índice. La
construcción valida y materializa sólo las teselas declaradas, preserva los
huecos, persiste layout/rotación en `STNN` y rehidrata offsets `(x,y)` sin
transponerlos. Esto no resuelve foundations, paletas, sonidos ni la rotación
runtime de sprites/children; la evidencia canónica y los límites están en
[newgrf-airport-layout-rotation-326.md](parity/newgrf-airport-layout-rotation-326.md).

Corrección del renglón NewGRF en este corte (`67ef8101`): el writeback de
CB25/26/27 de `IndustryTile` ya está conectado para `TileLoop`,
`IndustryTick` y `CargoReceived`, y la pasada visual ya no dispara CB25 por
tick. `CargoDistributed` y `ConstructionStageChanged` también tienen ahora
call sites con contexto parent/PSA; la primera llamada de construcción lleva
`var 18 |= 0x100`. La aceptación CB2B/CB2C de teselas de industria también
alimenta ahora la cobertura exacta de estaciones y la descarga. El residual
real son cargos custom/CTT, sonido, scopes y mutaciones aún parciales.

Precisión CTT de este corte (`b25a2362`): los cargos custom dejan de estar
limitados al label sintético en las variables de estación y parada vial cuando
el `CargoSpec` activo está disponible; el residual de la fila anterior se
refiere sólo a callbacks/scopes que todavía no reciben ese catálogo.

Actualización #329-CARGO-CTT-067 (2026-09-04, `7782568d`): los call sites
reales de animación de estaciones ferroviarias/waypoints ahora propagan el
catálogo `CargoSpec` activo. CB140 traduce `param2` por la CTT del GRF y las
variables de Action2 de las teselas reciben el mismo catálogo en `60`–`69`;
`Built`, `TileLoop`, `NewCargo`, `CargoTaken`, `VehicleLoads` y
`AcceptanceTick` pasan por las variantes catálogo-aware, incluyendo el
scheduler y la construcción de estaciones. La regresión `TOFU` verifica que
un `CargoType::Custom(0)` llega como índice local CTT 6 y actualiza toda la
plataforma. AirportTiles, industria y GUI/variables ilimitadas siguen siendo
residuales; #329 continúa abierto.

Actualización #329-CARGO-CTT-068 (2026-09-04, `9606544b`): los eventos de
`AirportTile` (`CB152` Built/TileLoop/NewCargo/CargoTaken/AcceptanceTick) que
recorren una estación ahora reciben el catálogo `CargoSpec` activo. El
`param2` de `NewCargo`/`CargoTaken` usa el label custom para invertir la CTT del
GRF; construcción y descarga pasan por la variante catálogo-aware y la
regresión `TOFU` verifica el índice local 6. Las APIs directas legacy siguen
disponibles sin catálogo; quedan pendientes industria y GUI/variables
ilimitadas, además de foundations/rotaciones/sonidos de AirportTile.

Actualización #503 (2026-09-07): los grupos Action2 de `AirportTile` que usan
scope padre ahora resuelven `0x7A[param]` contra la tabla local del GRF de la
tesela y los badges del `AirportSpec` construido. El renderer, CB150 y el
scheduler comparten `airport_spec_catalog`; el fingerprint incluye los
parámetros parent para que no reutilice sprites entre aeropuertos distintos.
La FTA propia, paletas, foundations/rotaciones y sonidos siguen abiertos en
#326/#329; ver [#503](parity/newgrf-airport-parent-badges-503.md).

Actualización #504 (2026-09-07): el mismo `AirportScope` padre ahora expone
`F0` (facilities de estación) y `FA` (fecha relativa de construcción saturada
a `WORD`) antes de la delegación residual de StationScope. `7C` ya carga el
PSA de aeropuerto y `parent_vars` participa en el fingerprint. Ver
[#504](parity/newgrf-airport-parent-scope-504.md). Permanecen fuera la
delegación StationScope completa, FTA, paletas, foundations/rotaciones y
sonidos de #326/#329.

Actualización #505 (2026-09-07): los callbacks runtime `AirportTile` escriben
ahora `\\2psto` del scope padre en el PSA de `STNN.normal.airport`, como
`AirportScopeResolver::StorePSA`; una primera escritura de cero no crea una
fila `PSAC`. La regresión recorre `CB152 → CB153` y comprueba la lectura del
valor persistido en el scheduler. El renderer se mantiene inmutable. Ver
[#505](parity/newgrf-airport-parent-psa-505.md). Siguen abiertos la delegación
StationScope, FTA, paletas, foundations/rotaciones y sonidos de #326/#329.

Actualización #329-CARGO-CTT-069 (2026-09-04, `b80b8362`): `CB3D`
(`IndustryRefuseCargo`) resuelve labels de cargas custom contra el catálogo
`CargoSpec` activo. La ruta cubre tanto la descarga de estaciones como el
procesamiento de insumos de la industria, incluso para instancias SAV que aún
no hidrataron sus slots; la API legacy sin catálogo conserva el fallback. La
regresión `TOFU` verifica el `param2` CTT 6. Producción CB1/CB2, callbacks de
tipos dinámicos y aceptación de `IndustryTile` siguen requiriendo una auditoría
catalogue-aware completa; #329 continúa abierto.

Actualización #329-CARGO-CTT-070 (2026-09-04, `391b35d9`): las rutas runtime
de producción industrial CB1/CB2 (`IndustryProductionSpriteGroup`) y de
cargos dinámicos CB14B/CB14C reciben el catálogo `CargoSpec` activo al
resolver índices locales. Labels custom como `TOFU` ya se materializan en
slots, multiplicadores y grupos de producción aunque una instancia provenga de
un SAV sin slots previamente hidratados; los wrappers legacy conservan su
fallback. La aceptación de `IndustryTile` y GUI/variables ilimitadas siguen en
auditoría; #329 continúa abierto.

Actualización #329-CARGO-CTT-071 (2026-09-04, `e67b1171`): la aceptación exacta
de `IndustryTile` (`CB2B`/`CB2C`) y la cobertura/descarga de estación reciben el
catálogo `CargoSpec` activo. Los labels custom del tile y de su industria parent
se resuelven aunque el SAV no haya hidratado `newgrf_input_cargo_slots`; la API
legacy conserva el fallback sin catálogo y la regresión `TOFU` confirma que el
flujo catálogo-aware acepta el cargo correcto y no lo confunde con `Mail`.
Quedan GUI/variables ilimitadas, callbacks de sonido, scopes avanzados y cargos
sin catálogo; #329 continúa abierto.

Actualización #329-CARGO-CTT-072 (2026-09-04, `85db7852`): las variables de
scope parent de `IndustryTile` (`0x40`–`0x47`, `0x69`–`0x71`, `0x88`–`0x90` y
sus historiales) resuelven labels custom contra el catálogo `CargoSpec` activo,
incluso cuando un SAV dejó vacíos los slots runtime. Renderer, shape-check,
autoslope y construcción pasan esa misma tabla; una regresión `TOFU` evita el
alias vanilla en stock, waiting y cargos producidos/aceptados. Los wrappers
legacy conservan su fallback sin catálogo. Animación/randomización, variables
GUI ilimitadas, sonidos y scopes restantes todavía requieren propagación; #329
continúa abierto.

Actualización #329-CARGO-CTT-073 (2026-09-04, `e1f698d3`): los callbacks de
animación de `IndustryTile` (`CB25`/`CB26`/`CB27`) reciben el catálogo
`CargoSpec` activo en `TileLoop`, `IndustryTick`, cambios de construcción,
`CargoReceived`, `CargoDistributed` y el avance de frames visuales. El scope
parent se solicita a partir de las variables realmente usadas por el grafo
Action2, por lo que `0x69`–`0x71` también mantienen la CTT de cargos custom aun
sin slots hidratados en el SAV. La regresión de `TOFU` fija stock=23 a través
del callback; wrappers sin catálogo conservan su fallback y #329 sigue abierto
por randomización, GUI/variables ilimitadas, sonidos y scopes restantes.

Actualización #329-CARGO-CTT-074 (2026-09-04, `a6f561b6`): la randomización
`IndustryTile` (`ResolveRerandomisation`/`CBID_RANDOM_TRIGGER`) propaga el
catálogo `CargoSpec` al scope parent en generación de mapa, `TileLoop`, tick de
industria y eventos `CargoReceived`/`IndustryTick`. Las ramas Action2 que usan
`0x69`–`0x71` ya seleccionan el cargo custom por CTT aun con slots vacíos en un
SAV; la regresión `TOFU` comprueba que la rama catalogue-aware reseedea el PSA
parent y que el wrapper sin catálogo conserva el fallback. GUI/variables
ilimitadas, sonidos, reatachación sin GRF y scopes restantes siguen pendientes;
#329 continúa abierto.

Actualización #329-VEHICLE-CARGO-CTT-075 (2026-09-04, `d6b4c5fc`): Action0
conserva el índice local del cargo por defecto (`0x15` trenes, `0x10` carretera,
`0x0C` barcos) y las listas CTT de inclusión/exclusión de trenes (`0x2C`/`0x2D`),
carretera (`0x24`/`0x25`), barcos (`0x1E`/`0x1F`) y aeronaves (`0x1D`/`0x1E`).
La aplicación de vehículos traduce esos índices mediante la tabla GlobalVar
`0x09` y el catálogo `CargoSpec`, por lo que un cargo custom como `TOFU` ya
queda en `EngineDef.cargo`, en las listas de refit y en la selección de sprites
por carga. La ventana de refit y el botón de vehículo usan las opciones
catalogue-aware y muestran el nombre del `CargoSpec`; el orden del catálogo
completo aplica `Cargoes` antes de vehículos. La regresión integrada cubre
default+include custom en un tren. El bloque siguiente (`97571c10`) completa
además las clases `allowed`, `disallowed` y `required` de los cuatro features:
se preservan en `EngineDef`, se resuelven contra `CargoSpecDef::classes` (o la
tabla vanilla) y se aplican con la semántica XOR de `refit_mask` antes de CTT
include/exclude. `vehicle_cargo_class_properties_parse_for_all_features` y
`vehicle_cargo_classes_filter_custom_catalog` cubren parser, runtime y refit
custom. El slot global 63 y `CBID_VEHICLE_CUSTOM_REFIT` ya están materializados;
siguen abiertos UI/variables ilimitadas, scopes económicos restantes y otras
propiedades Action0; #329 no se cierra.

| Multijugador | **Media propia** | Lockstep TCP, dedicated, late join y host migration; el servidor asigna empresa por peer, valida antes de secuenciar, rechaza issuer inválido y resincroniza desync por snapshot. Sigue siendo protocolo propio, sin lobby, auth, cifrado ni interoperabilidad OpenTTD |
| IA / GameScript / editor | **Inicial-media** | TransCargo/RoadHaul, GS-lite y editor propios; Squirrel compatible ausente |
| Idioma de la UI | **Parcial** | Locale persistente `es`/`en` (también reconoce los identificadores de pack OpenTTD `english*.lng`/`spanish*.lng` para esos dos locales), cambio en vivo y catálogo de etiquetas estáticas de menús, HUD, noticias y ventanas. El HUD dinámico (herramienta, telemetría, alertas operativas, errores de comandos y detalles de estación/depósito), el estado de pausa, el panel de órdenes (título, pool, hint, filas, modos, horarios, refit de carga, incompatibilidades y ruta), la configuración de Noticias (diez categorías, explicación y modos `Off`/`Summary`/`Full`, persistidos por cliente), compra de vehículos (títulos de depósito, ordenar y filtros), selector de paradas viales (título, secciones y prefijo de tipo), selector de estación rail (título, controles y prefijos `Accepts`/`Supplies`), selector de aeropuerto (título, ejes, tamaño y cobertura), selector de destinos (título, hint, botón y fallbacks vanilla), selector de objetos (título, prefijos y objetos vanilla), selector de puentes (título y resumen de tramo), selector de tipo de depósito (título y chips road/rail/ship), pickers de construcción (muelle, boya, waypoints, arbolado, terraformación y cartel), lista de carteles (acciones, estado vacío y encabezado), tooltips de selectores RailType/RoadType (incluida abreviatura eléctrica), los directorios de estaciones, industrias y pueblos (títulos, filtros, estados vacíos, tipos, cadenas y métricas dinámicas), la ficha de industria y su ventana de producción (títulos, estados, tipos vanilla, cadenas, métricas e historial), la ventana de autoridad del pueblo (título, resumen, acciones, estados y ratings), la vista de compañía (título, botón Finanzas y resumen económico), IA / TransCargo, Opciones de visualización (incluido el viewport `TO_*`), CargoDist, configuración NewGRF, Señales PBS y selector de señales, el depósito (título, chrome y edad), la vista de estación (clases, filtros, resúmenes, botones y tooltips), las listas de Órdenes compartidas, Liga y Subvenciones, Autoreemplazo, Sonido y música y el chrome/fallback de Story siguen el locale activo; los títulos de pistas, los reportes técnicos NewGRF, las páginas GameScript, los datos de órdenes, nombres de compañía, cargos, industrias y motores se mantienen literales. Los cuerpos/titulares generados por simulación y los 67 catálogos upstream siguen fuera de alcance (#331) |
| Render/UI vanilla | **Media funcional / baja de composición raster** | Hay cobertura OpenGFX y evidencia `world-draw` por tesela, pero no paridad global de framebuffer; la captura limpia vigente de Kale sigue siendo diferente. Véase [evidencia visual raster](#evidencia-visual-raster-vigente) |
| Plataformas y release | **Preparada con gates** | `main` protegido y checks Windows/macOS; queda dry-run/smoke de `0.1.0-alpha.1` en [#296](https://github.com/cavazquez/openttdrs/issues/296) |

Actualización SAV/NewGRF (2026-09-03, `916247a2`): `INDY.psa`,
`STNN.normal.airport.psa`, `CITY.psa_list` y el pool `PSAC` ya se importan,
hidratan sus referencias y se reemiten para industrias, aeropuertos y pueblos,
conservando índices y 256 registros por fila; el PSA no nulo de cada pueblo se
expone por GRFID en los scopes parent de casas y objetos, mientras los storages
propios de esas entidades y otros consumidores se mantienen como filas opacas.
CB17 de construcción de casas y CB157 de objetos evalúan ahora el parent real y
persisten `\2psto` en el PSA del pueblo por GRFID; los callbacks CB25/26/27 de
animación y la re-randomización `ResolveRerandomisation` de teselas evalúan el
scope parent de la `Industry` y persisten sus registros en la instancia viva
durante `TileLoop`, `IndustryTick` y `CargoReceived`; las máscaras parent se
reseedean una vez por footprint. El writer asigna/reemite
las filas nativas al exportar. El preflight de objetos usa copias de pueblos y
sólo las conserva al ejecutar una orden financiada. La lectura runtime y el
writeback siguen acotados a esos call sites;
Los rechazos CB157 conservan además el código/texto de ubicación sólo durante
el comando y el HUD lo consume sin persistirlo en SAV/JSON. El resto de la paridad queda
detallado en [`parity/sav-compatibility.md`](parity/sav-compatibility.md).

Actualización #329-INDTILE-PSA-033 (2026-09-03, `47afecd7`): la ruta normal de
animación de teselas ejecuta CB25/26/27 con el contexto parent de la `Industry`
y persiste `\\2psto` en su PSA vivo tras cada callback. La mención histórica a
"writeback de teselas" en filas inferiores queda restringida a randomización,
foundations y callbacks de sonido/slope/autoslope aún no conectados; no se
declara cerrado el issue #329.

Actualización #329-INDTILE-RANDOM-034 (2026-09-03, `601e7685`): la
re-randomización `Action2` de `IndustryTile` hidrata y persiste el PSA parent
de `Industry` durante `TileLoop`, manteniendo la asociación por `m2`/footprint.
Los triggers `IndustryTick` y `CargoReceived`, además de foundations/sonido/
slope/autoslope, siguen pendientes; #329 no se cierra por este subconjunto.

Actualización #329-INDTILE-TRIGGERS-035 (2026-09-03, `916247a2`): los call
sites económicos de `CargoReceived` y `IndustryTick` recorren ahora la huella
viva de cada industria con el contexto `IndustryTileResolverObject`, hidratan
el PSA antes de `ResolveRerandomisation`, conservan triggers no consumidos y
reseedean una máscara parent `0x83` una sola vez por footprint. La regresión
cubre ambos triggers y una industria de dos teselas. Siguen pendientes
foundations/sonido/slope/autoslope, historiales mutables y cargos custom; #329
continúa abierto.

Actualización #329-INDTILE-SLOPE-036 (2026-09-03, `9e01c1a9`): `IndustryTiles`
conserva `prop 0x0D` (`slopes_refused`) y ejecuta `CBID_INDTILE_SHAPE_CHECK`
(`0x2F`) por tesela durante la colocación NewGRF, con el tipo de creación y
layout en `param2`, parent temporal de industria y fallback `IsSlopeRefused`.
La semántica de GRF anteriores a v7 (booleano invertido) y de v7+ (éxito sólo
`0x400`) tiene regresiones. El renderer usa el ID correcto
`CBID_INDTILE_DRAW_FOUNDATIONS` (`0x30`); `CBID_INDTILE_AUTOSLOPE` (`0x3C`),
generación automática, sonido e historiales mutables siguen pendientes, por lo
que #329 permanece abierto.

Actualización #329-INDTILE-AUTOSLOPE-037 (2026-09-03, `fe70a433`): el
preflight de `raise_land`, `lower_land` y `level_land` ejecuta ahora
`CBID_INDTILE_AUTOSLOPE` (`0x3C`) con la guarda de `TerraformTile_Industry`:
tesela vieja/nueva no empinada y máximo absoluto sin cambio. `CALLBACK_FAILED` o
cero conservan la industria y el autoslope; un valor no nulo cae en la limpieza
normal. Se hidrata la instancia viva por `m2`/huella y se persiste su PSA `7C`.
La generación automática, sonido e historiales mutables continúan pendientes;
#329 permanece abierto.

Actualización #329-INDUSTRY-COLOUR-038 (2026-09-03, `63d37f04`):
`CBID_INDUSTRY_DECIDE_COLOUR` (`0x14A`) se ejecuta al fundar industrias
NewGRF. Sólo un resultado con bits 4..14 en cero reemplaza el color aleatorio
por su nibble bajo; `CALLBACK_FAILED`/resultados inválidos conservan el color
vanilla. El callback usa el parent inicializado, persiste `7C` y tiene
regresiones de unidad y colocación. Efectos especiales, cargos dinámicos y
generación automática siguen pendientes; #329 permanece abierto.

Actualización #329-INDUSTRY-REFUSE-039 (2026-09-03, `65682a42`):
`CBID_INDUSTRY_REFUSE_CARGO` (`0x3D`) ya se evalúa en el procesamiento de
entradas NewGRF después de verificar disponibilidad y antes de consumir el
lote de estación. `param2` lleva el índice local de cargo traducido por CTT;
los resultados no nulos aceptan, cero rechaza y `CALLBACK_FAILED` conserva el
fallback. Las regresiones cubren la inversión booleana y la conservación del
stock ante rechazo. La entrega directa `DeliverGoodsToIndustry`, su monitor y
su temporización todavía no están modelados; también siguen pendientes efectos
especiales, cargos dinámicos, sonido y generación automática.

Actualización #329-INDUSTRY-CARGO-TYPES-040 (2026-09-03, `389109c1`):
`CBID_INDUSTRY_INPUT_CARGO_TYPES` (`0x14B`) y
`CBID_INDUSTRY_OUTPUT_CARGO_TYPES` (`0x14C`) se ejecutan al fundar la
industria cuando el GRF declara las máscaras. Cada slot recibe su `param1`,
se valida contra la tabla CTT y reemplaza la lista estática de la instancia;
`0xFF`/`CALLBACK_FAILED` terminan la secuencia, y un runtime ausente conserva
el fallback estático. Se mantienen los multiplicadores de la matriz de inputs
por el índice estático de origen y una lista de salida vacía no vuelve al cargo
vanilla. El límite actual sigue siendo 3 entradas/2 salidas: faltan
`CargoTypesUnlimited`, cargos custom y persistencia/rehidratación SAV; #329
permanece abierto.

Actualización #329-INDUSTRY-CARGO-TYPES-041 (2026-09-03, `36662249`):
`prop 0x1A` de `Industries` se conserva como `IndustrySpecDef.behaviour` y el
bit `CargoTypesUnlimited` (`1 << 18`) amplía `CBID_INDUSTRY_INPUT_CARGO_TYPES`
y `CBID_INDUSTRY_OUTPUT_CARGO_TYPES` hasta 16 slots. La instancia conserva
salidas desde el tercer slot en `newgrf_extra_output_cargos`; su buffer de
stock ya se transporta y se exporta en `INDY`. Siguen pendientes el
procesamiento normal multi-output (rates/matriz), slots vacíos legacy, cargos
custom y rehidratación runtime de las listas desde SAV; #329 permanece abierto.

Actualización #329-INDUSTRY-CARGO-TYPES-042 (2026-09-03, `0fddd2f4`): la
producción y el procesamiento NewGRF ya recorren todas las salidas declaradas.
Se aplican tasas y multiplicadores por slot, la capacidad contempla los stocks
extra y `INDY` exporta sus esperas/tasas desde la tercera salida. La prueba de
cuatro entradas/salidas verifica 32 unidades por salida; quedan pendientes el
historial/GUI de slots ilimitados, cargos custom y rehidratación runtime SAV.

Actualización #329-INDUSTRY-SPECIAL-EFFECT-043 (2026-09-03, `6e3ad37a`):
`CBID_INDUSTRY_SPECIAL_EFFECT` (`0x3B`) se ejecuta en cada ciclo de 256 ticks
para los flags `PlantFields`/`CutTrees`; `param1` recibe la palabra `Random()`
y `param2` distingue campos (`0`) de árboles (`1`). La ruta escribe PSA `7C`,
acepta resultados booleanos válidos y aplica fallback nativo ante
`CALLBACK_FAILED`: `Chance16(1,8)` y espiral/periodo 512. Se reutiliza la
geometría de campos, se corta un árbol adulto de la espiral 40×40 y se agregan
45 unidades al primer output. `PlantOnBuild`, escalas/sonidos y goldens
integrales siguen pendientes; #329 permanece abierto.

Actualización #329-INDUSTRY-PLANT-ON-BUILD-044 (2026-09-03, `628d1fb9`):
la colocación manual vanilla de `Farm`/`FarmTropic` y la fundación NewGRF que
declara `IndustryBehaviour::PlantOnBuild` ejecutan 50 intentos de
`PlantRandomFarmField` después de materializar la industria. Se comparte la
geometría, cercas, límites climáticos y consumo del RNG global con generación
y efectos periódicos; cada campo conserva el `IndustryID` en MAP2. Falta el
hook de afterload/rehidratación SAV, además de escalas/sonidos y goldens.

Actualización #329-INDUSTRY-PLANT-ON-BUILD-045 (2026-09-03, `56aa7858`):
el importador SAV conserva la identidad, posición, tipo y tamaño de las
industrias de versiones `< SLV_32` y ejecuta su afterload una sola vez. Se
limpian los campos legacy con `MakeClear(CLEAR_GRASS, 3)`, se realizan 50
intentos de `PlantRandomFarmField` para cada industria `PlantOnBuild`, se
reatan los campos al `IndustryID`, se marcan las teselas para remap y se
preserva el RNG global. Si el catálogo NewGRF custom todavía no está aplicado,
la resolución se difiere y sólo se usa fallback vanilla; la reatachación
económica completa de tipos custom ausentes sigue pendiente. #329 permanece
abierto por slots vacíos legacy, cargos custom, historiales/GUI, escalas/sonidos
y goldens integrales.

Actualización #329-INDUSTRY-CARGO-TYPES-046 (2026-09-03, `9f2ecc31`):
CB14B/CB14C conserva los huecos `INVALID_CARGO` del modo legacy sin desplazar
los slots posteriores. Los vectores visibles mantienen `None` por posición,
los cargos válidos se compactan sólo para la economía y conservan su
`source_index` para tasas/multiplicadores; el parser ya no filtra `0xFF` y
`CargoTypesUnlimited` termina ante un inválido como OpenTTD. #329 permanece
abierto por cargos custom, rehidratación runtime SAV, historiales/GUI,
escalas/sonidos y goldens.

Actualización #329-INDUSTRY-SAV-047 (2026-09-03, `eaa3473d`):
al aplicar el catálogo NewGRF después de importar un SAV, las filas `INDY` se
reatan a su `IndustrySpecDef` por `IndustryType` y overrides sin ejecutar
callbacks de fundación. Se usan las listas serializadas `accepted`/`produced`,
se conservan huecos `INVALID_CARGO` y se reconstruyen cargos, tasas,
multiplicadores, stocks y fechas de espera; la regresión cubre una salida con
hueco inicial. Si falta el GRF o un cargo custom, se conserva el fallback y la
fila opaca. #329 permanece abierto por esa ausencia, `DeliverGoodsToIndustry`,
historiales/GUI, escalas/sonidos y goldens.

Actualización #329-INDUSTRY-DELIVERY-048 (2026-09-03, `12e6c751`): la
descarga normal materializa `DeliverGoodsToIndustry`: ordena industrias por
`DistanceMax`, excluye la huella de origen, respeta el límite `uint16` de
`accepted[].waiting`, consulta `CBID_INDUSTRY_REFUSE_CARGO` y actualiza fecha
y flag de aceptación. Los destinos se procesan después de `load_vehicles`, con
producción vanilla, CB1 de llegada o CB2 exclusivo diferido; la regresión cubre
exclusión, fecha, diferimiento y producción. Monitor `AddCargoDelivery`,
`exclusive_supplier`/neutral stations, aceptación exacta de estaciones,
historiales por salida y cargos custom siguen pendientes; #329 continúa abierto.

### Propiedad de cada estado (evitar trabajo duplicado)

| Área | Fuente canónica | Qué no debe duplicarse |
|---|---|---|
| Estado global, road y rail | Este documento | Las guías de mapa y los roadmaps sólo enlazan el estado vigente |
| Compatibilidad `.sav` | [`parity/sav-compatibility.md`](parity/sav-compatibility.md) | Matrices de import/export en `PLANIFICACION.md`, `MAPA_Y_FERROCARRIL.md` y README |
| NewGRF Action0/3/5 | [`parity/newgrf-action0-matrix.md`](parity/newgrf-action0-matrix.md) | El estado de ejecución de callbacks |
| NewGRF callbacks | [`parity/newgrf-callback-matrix.md`](parity/newgrf-callback-matrix.md) | Propiedades de catálogos Action0/3/5 |
| Composición raster vanilla | [Evidencia visual raster](#evidencia-visual-raster-vigente) y [`parity/WORLD_SCREENSHOT_SCHEMA.md`](parity/WORLD_SCREENSHOT_SCHEMA.md) | Porcentajes globales o afirmar que `world-draw` prueba el framebuffer |

Una modificación sólo actualiza su fuente canónica y este resumen si cambia la
madurez global. Las listas antiguas inferiores son evidencia histórica, no
backlog de implementación.

### Evidencia visual raster vigente

**Corte cuantitativo canónico — 2026-09-07.** La evidencia inmutable de esta
corrida está en
[`baseline-2026-09-07.json`](parity/evidence/kale-189-126/baseline-2026-09-07.json).
Usa `save/Kale_TitleGame.sav` SHA-256
`584d98c3d1dc389e938ce92aa357cc4a1c179bf9849133f9b85d2e956f3e0a69`, centro
`189,126`, `1280×720`, OpenGFX 8bpp y perfil `clean-static` (sin UI, rótulos,
vehículos ni capas de diagnóstico). La referencia es OpenTTD 15.3, pin oficial
`14ec60f248547d4d062a1160f0fc26d742319888`, a través del oracle instrumentado
`c2661164bcb6cbf5ab97b56ccbee7506a3b26833`; la candidata es
`d9b0537c8126ca8586ab6d9de3aeb8d887744b1f`. El JSON conserva además los SHA-256
de los tres PNG de cada nivel y la traducción de cámara, de modo que la tabla no
depende de una captura manual ni de un hash autorreferencial del commit documental.

La fila `1×` es el **baseline global de esta fixture**. Las demás filas son la
matriz diagnóstica del mismo mapa a los seis zooms discretos: no son mejoras ni
retrocesos comparables entre sí, porque cada zoom cambia el viewport, el
muestreo y las familias visibles. Ninguna fila declara paridad de framebuffer.

| Escala openttdrs | Zoom nativo OpenTTD | Alineación candidata | Píxeles distintos / total | Porcentaje | Rol |
|---:|---|---:|---:|---:|---|
| `0,25×` | `In4x` | `[-2, 0]` | 357.288 / 921.600 | 38,768229167 % | Diagnóstico de zoom cercano |
| `0,5×` | `In2x` | `[-1, 0]` | 421.700 / 921.600 | 45,757378472 % | Diagnóstico de zoom cercano |
| `1×` | `Normal` | `[0, 0]` | **155.118 / 921.600** | **16,831380208 %** | Baseline global de esta fixture |
| `2×` | `Out2x` | `[1, 0]` | 556.026 / 921.600 | 60,332682292 % | Diagnóstico de zoom alejado |
| `4×` | `Out4x` | `[1, 0]` | 754.329 / 921.600 | 81,849934896 % | Diagnóstico de zoom alejado |
| `8×` | `Out8x` | `[-7, -5]` | 691.520 / 921.600 | 75,034722222 % | Diagnóstico de máximo alejamiento |

La corrida normal queda alineada en `[0, 0]`, pero sigue diferente. Las
traslaciones de las otras filas son señales de cámara/viewport que el reporte
conserva; nunca se usan para ocultar bordes ni certificar equivalencia. Las PNG
versionadas antiguas de
[`kale-189-126`](parity/evidence/kale-189-126/README.md) son sólo una
ilustración archivada, no una segunda métrica vigente.

### Contrato focal V1-RAS — Kale `(132,2)`

Separado de este baseline global histórico, la candidata
`48f4d9a9830dfc088961577969082b25b5b02aa9` pasa el contrato V1 de Kale a
`800×600` Normal: tres PNG idénticos por motor, `dx=dy=0`, 45 píxeles RGBA
distintos (límite 480), 5 píxeles con delta >64 (límite 24), media 0,0024390625
(límite 0,05) y cero cobertura faltante. Los cinco zooms restantes se
conservan como diagnósticos y no cambian la madurez de composición global.
Los PNG, assets, pins y logs están en [la evidencia V1-RAS](parity/raster-v1-kale.md).

La profundidad local urbana de #322 ya mantiene las capas positivas de casas,
estaciones, fundaciones y depósitos dentro de su fila diagonal; el helper de
alineación de depósitos comparte ahora la misma codificación. El `world-draw`
estricto de la casa/fuente `(189,116)` contiene sus dos comandos, y las
capturas limpias en `0,25×`, `0,5×`, `1×`, `2×` y `4×` conservan el mapa visible.
Desde `d9b0537c`, el sorter runtime se acota a la región relevante del
viewport de la captura y excluye entidades ocultas antes de reservar slots:
la corrida normal determinista baja de 155.322 a 155.118 píxeles distintos y
de 6,3069 a 6,2971 de delta medio por canal. También incorpora al sorter los
parents `TILE_SEQ_LINE` de estaciones aeroportuarias. La selección de scope
corrige una regla de composición concreta, pero no completa producers,
children, clipping, pivotes ni el framebuffer por segmentos; #326 continúa
abierto.

La contención `--strict-reference` de `world-draw` sigue siendo útil, pero
compara decisiones y orden relativo por tesela antes de atlas/composición. El
oráculo complementario `world-sort` captura el vector final de
`ViewportSortParentSprites`: en la región mínima de Kale `(225,2)..(226,2)`
el sorter invierte cada pareja de capas de parada vial (`5982 → 5983` pasa a
`5983 → 5982`). El modo histórico de `compare_world_sort.py` contrasta ese
vector final con el stream `world-draw` candidato, que por contrato conserva
la inserción *pre-sort*; por eso informa esa inversión aunque el runtime ya la
aplique. Para validar el resultado efectivo de Bevy se debe pasar también
`--candidate-sort /ruta/a/trace-de-viewport.json`, generado con
`OPENTTDRS_VIEWPORT_SORT_TRACE_OUT`; en la misma región la traza candidata
confirma `5983 → 5982`. No queda una brecha de orden para esa pareja.

Esto acota una falsa alarma de composición, pero no declara paridad raster. El
puente runtime ya aplica el vector final a las capas BUILD de
paradas viales, depósitos viales y a los postes `TILE_SEQ_LINE` vanilla de
waypoints viales planos, a los parents globales de depósito ferroviario
eléctrico (cable de entrada + fachadas BUILD), a los faroles viales, a la
subsecuencia vanilla de estación ferroviaria eléctrica (postes, cable y capas
BUILD) y a los parents de edificios de casas vanilla visibles. En Kale las
8.497 casas tienen ahora caja y altura efectiva de `DrawFoundation` contenidas
por el oráculo, y el runtime las ordena con la clave diagonal estable de
`ViewportAddLandscape`; los 188 ascensores y el suelo `s1` de cada casa
inclinada conservan el delta de su parent de fundación. Las rampas de puente
con fundación materializada aplican la misma regla: su suelo posterior es un
child del último parent de `DrawFoundation`, no una capa diagonal independiente.
La vía y el suelo explícito de rail posteriores a una fundación comparten ahora
ese parent, por lo que el sorter desplaza muro, base y carril como un conjunto.
En el foco urbano Kale `(34,172)`, las casas sobre la foundation Action5 `5448`
ya usan la superficie elevada resultante una sola vez: antes el helper volvía a
compensar `TILE_HEIGHT` después de aplicar `ti->z` y bajaba `s1`/`s2` ocho
píxeles, abriendo una cuña negra junto al muro. Las capturas limpias locales en
`0,25×`, `0,5×`, `1×` y `2×` no reintroducen ese hueco. Es una regresión local
cerrada, no una medición global ni el cierre de #326.
Las variantes vanilla de asfalto/flecha de `DrawRoadGroundSprites`, los suelos
de paradas bahía/pasantes y de depósitos viales/ferroviarios, y la vía/reserva
PBS de una estación ferroviaria inclinada se adjuntan igualmente al último
parent de `DrawFoundation`; no conservan ya una Z independiente.
Los waypoints viales siguen ahora la misma secuencia de `DrawTile_Station`:
suelo orientado por `m5`, decoración `Roadside` de `m3`, overlay de tranvía
cuando el tile declara ese tipo y fundación nivelada con todos esos sprites como
children en pendientes. La catenaria conserva la altura efectiva de esa
superficie. El layout vanilla de los dos postes (`SPR_ROAD_WAYPOINT_*`, cuatro
recortes oficiales y cajas `3×16`/`16×3`) también se materializa por eje: en
plano cada `TILE_SEQ_LINE` publica su parent global con caja literal y ordinal
2/3; con fundación queda como child cuando corresponde. Los layouts `TileSeq` de
`NewGRF` para road stops, waypoints y estaciones rail ya se parsean desde
Action2, resuelven Action3/2→Action1 y materializan suelo, parents con cajas
`M(...)` y children relativos. El procesador runtime aplica `DODRAW`, offsets de
sprite, offsets de cajas/children y selección `var10`, y la huella de caché
incluye los registros `7D`/`0x100`; en estaciones rail la secuencia se emite
después de la catenaria y reemplaza el suelo vanilla cuando está completa.
Sprites base y paletas custom todavía conservan el fallback vanilla atómico;
queda pendiente el procesado equivalente para casas, objetos e industrias.
También incorpora los edificios industriales vanilla planos y estáticos, cuya
caja `M(...)` no cambia durante la composición; las pendientes, animaciones y
layouts NewGRF permanecen fuera de ese subconjunto.
Los cuerpos de vehículos y cada unidad de consist ahora reciben la caja
`Vehicle::bounds` de OpenTTD (incluidas longitudes diagonales de tren,
orientación de barcos y el vuelo de aeronaves) y una clave estable del pase
`ViewportAddVehicles`; la sombra y el rotor de helicóptero quedan como
children del cuerpo. Las vistas Action1/2 de vehículos de carretera, barcos y
aeronaves también aplican sus offsets NFO al ancla, igual que los trenes. Los
grupos Action2 real distinguen loaded/loading y el bit de sprite-stack NewGRF
crea hasta ocho children por unidad mediante la variable `0x10`; la terminación
explícita del stack mediante el registro `0x100` (bit 31) ya se respeta. El
renderer de vehículos materializa ahora las paletas vanilla 2CC (primaria y
secundaria), los mapas Action5 `0x0A` y `PALETTE_CRASH` (`804`), además de las
23 libreas por esquema. Los
scopes parent/relative básicos de vehículos ya se resuelven con el padre inmediato
y offsets firmados de la cadena. Los wagon overrides de Action3 ya se
resuelven por cadena de motor, cargo y grupo default durante el render de
vehículos. El renderer también aplica el color primario de librea por esquema
(clase de tracción, DMU/EMU, carga, tipo aéreo y tranvías) y respeta la librea
explícita del grupo y sus padres; quedan fuera los scopes completos, los
callbacks que aún no tienen call site y la invalidación global de cachés fuera
del renderer de vehículos.
En `(225,2)` las cajas de
`5982` y `5983` coinciden con el oráculo y Bevy recibe sus slots de Z en el
orden final `5983 → 5982`; en `(195,17)`, OpenTTD transforma la inserción
`5659 → 1063 → 1064` en `1063 → 5659 → 1064`, y el runtime conserva ese mismo
intercambio de slots. Para `(119,9)`, los faroles `1407 → 1406` pasan a
`1406 → 1407` con sus bounds de pendiente. En `(195,21)`, la estación pasa de
`5661 → 5641 → 1071 → 1069` a `1071 → 1069 → 5661 → 5641`; las cajas de PPP,
cable y plataforma se portan juntas. La captura limpia del foco vial queda alineada en
`[0,0]`. Ese registro de `2806e34a` es una inspección focal histórica, no una
métrica vigente ni una medición A/B aislada; por eso no se usa para atribuir
una reducción cuantificada al baseline canónico.

La integración sigue siendo parcial: las 3.014 fundaciones comunes de Kale
(incluidas 1.943 de casas) ya exportan sus bounds C++ exactos. El incremento
actual materializa también los `SPR_EMPTY_BOUNDING_BOX`: el separador de cada
tramo medio de puente y los dos de cada boca de túnel pasan a ser constraints
sin píxeles del sorter runtime; el portal de túnel sin catenaria participa con
ellos. Contra el `world-sort` completo de Kale se vinculan ahora **56.990 de
56.990 parents** de referencia (y ésta contiene 36.140 children). Esa cifra
demuestra cobertura de identidad y caja, no orden final: `world-draw` conserva
por contrato la inserción *pre-sort*, por lo que la primera inversión de la
parada `(225,2)` continúa siendo un diagnóstico esperado, no una forma de
falsear la traza reordenándola.

La captura limpia focal histórica de `31c7ec03`, en `(8,5)`, `1280×720` y
escala normal, quedó en `[0,4]`; sus hotspots se agruparon en celdas de 64 px
para priorizar zonas sin convertir una estructura alta en una tesela inventada.
El hito comprobó que el portal y su entorno continuaban componiéndose al
cambiar el zoom, no una mejora A/B aislada ni paridad de framebuffer. Su cifra
pre-baseline queda en el commit histórico, no compite con el corte canónico.

El runtime aplica el sorter compartido a los sprites directos de fundación,
buildings vanilla de casas, árboles `MP_TREES` con sus children combinados,
mitades vanilla de muelle, el subconjunto plano/estático de industria vanilla y
las seis capas `TILE_SEQ` del depósito naval y, desde este bloque, el ground de
Canal con sus diques y las pendientes vanilla de Río, además de las piezas
estructurales de puentes (cabezas de rampa con caja explícita, barandillas de
vano y pilares) cuando tienen sprite vanilla disponible. Esas entidades
conservan `ViewportSortableParent`, la caja `M(...)` de `world-draw`, el orden
de inserción por tesela y su slot de profundidad; el test de ambos ejes evita
volver a la profundidad diagonal fija. Esto corrige una familia concreta de
#326, pero no al conjunto **global** de producers. El mismo contrato ya se
aplica a los cables y postes de catenaria de vanos y rampas, que antes
quedaban con Z local fija aunque `world-draw` los marcara como `sortable`.
Los overlays de tablero Action5, la reserva PBS y el overlay de tranvía de
puente se adjuntan ahora al parent trasero del bloque `StartSpriteCombine`,
conservando su ventana de profundidad y su orden local; el overlay vanilla de
tranvía en los vanos toma los bits de la rampa sur y usa la tabla específica de
seis offsets de `DrawBridgeRoadBits` (incluidos los offsets 11..14), en lugar de
leer la tesela de agua del vano. Si el parent visible no está disponible, se
mantiene el fallback independiente para no perder el sprite. Los grupos
NewGRF `ROTSG_BRIDGE`/`ROTSG_OVERLAY` de carretera ya se resuelven
contra la rampa sur del puente, aplican los offsets específicos, sustituyen el
deck Action5 cuando entregan una superficie y quedan como children del parent
trasero combinado. `ROTSG_CATENARY_BACK` y `ROTSG_CATENARY_FRONT` también se
resuelven con la misma prioridad carretera→tranvía: la mitad trasera queda
unida al parent posterior y, cuando existe, la delantera abre el parent del
bloque frontal; la baranda frontal se conserva como child de esa catenaria,
igual que el `StartSpriteCombine` nativo (en una cabeza sin baranda frontal se
conserva el parent de la cabeza). Cuando no
hay grupos específicos, el fallback vanilla de `SPR_TRAMWAY_BASE` selecciona
las seis filas de puente (`95..106`) con sus 119 sprites extraídos y las mismas
cajas `SpriteBounds` delanteras/traseras. El flag Action0
`RoadTypeFlag::Catenary` y el tranvía vanilla determinan si se solicita el
grupo. Los layouts/children completos de objetos, industrias y casas ya se
materializan; los callbacks de fundación `0x150` de casas y teselas de
industria ya pueden suprimir `FOUNDATION_LEVELED` y dejan el layout sobre el
relieve original cuando devuelven cero. Siguen pendientes scopes, callbacks
restantes y paletas especiales.
Los overlays de estación rail NewGRF se resuelven también en pendientes y se
vinculan al parent de la fundación nivelada. Sus layouts `TileSeq` completos
ahora sustituyen el suelo y emiten parents/children con cajas `M(...)`; los
layouts incompletos mantienen fallback vanilla. Los railtypes NewGRF con grupos
Action3 de ground/underlay/overlay ya reemplazan el bloque combinado vanilla
en vías normales, cruces y reservas PBS, conservan los offsets NFO de sprites
HD y se vinculan a la fundación activa (con fallback por vista ausente). El
flag `RailTypeFlag::NoSpriteCombine` ya selecciona el grupo
`RTSG_GROUND_COMPLETE` (selector 12) para teselas planas, usando el bitmask de
vías menos uno como índice, y mantiene el overlay PBS separado; si falta la
vista, conserva la vía vanilla. `RTSG_DEPOT` (selector 8) ya se aplica a las
seis fachadas relocatables (`SE_1`, `SE_2`, `SW_1`, `SW_2`, `NE`, `NW`), con
resolución Action2 por tesela, offsets NFO y el mismo sorter/parent de
fundación; si una vista no existe, la capa individual cae a OpenGFX. El
parser/runtime conserva también `RTSG_TUNNEL` (selector 3) y
`RTSG_TUNNEL_PORTAL` (selector 10). En una boca ferroviaria con `UsesOverlay()`
se dibuja la superficie `RTSG_TUNNEL` con el ancla NFO y orden independiente,
antes de PBS/catenaria, aunque la fachada se resuelva por separado; si falla
cualquiera de las vistas, sólo esa capa conserva el portal OpenGFX.
Cuando `RTSG_TUNNEL_PORTAL` resuelve una vista Action2, la fachada sortable ya
usa el sprite custom y su centro NFO (`tunnel-front-newgrf`) como child de la
base. La base de césped `SPR_RAILTYPE_TUNNEL_BASE` se extrae del Action5 `0x17`
oficial por clima y se carga con sus slots normal/nieve antes del overlay; la
ausencia de un PNG cae sólo esa capa al portal OpenGFX. Las variantes de
pendiente/rotación y paletas especiales todavía requieren una matriz específica.
La dirección de la boca ya respeta `m5 & 3` (`GetTunnelBridgeDirection`) aun
cuando la pendiente efectiva del mapa no coincida; la matriz de cuatro
direcciones y los ocho slots normal/nieve tienen regresión explícita, pero no
implica paridad del compositor de foundations ni de paletas especiales.
En vehículos marítimos, las listas CTT `0x1E/0x1F` ya conservan inclusión y
exclusión de cargos y la máscara final de refit descarta los cargos excluidos;
el resto de propiedades CTT variables continúa pendiente.
Los objetos NewGRF ya reevalúan
Action2 por tesela con random, offset de footprint, pendiente/terreno,
animación, owner, fecha, color, vista y zona/distancias (`0x42`, `0x45`/`0x46`)
del pueblo asociado. La asociación usa `Object::town` importado y cae al pueblo
más cercano en mapas legacy; las vars `0x60`/`0x61`/`0x62`/`0x63` consultan
id, random, información y animación de teselas vecinas del mismo footprint, y
`0x64` devuelve cantidad/distancia de instancias por tipo. Los conteos se
calculan una vez por pase. Los layouts `TileSeq` completos reemplazan el suelo
y emiten parents/children con cajas `M(...)`; los sprites
base, paletas custom y layouts incompletos conservan fallback vanilla. Los
producers de industria y
las industrias NewGRF ya usan sus offsets Action2 runtime y cuelgan el overlay
del parent de la fundación nivelada cuando existe. Las casas NewGRF también
reevalúan Action2 por tesela (etapa/hash, edad, zona `0x42` del pueblo cuyo
`TownID` está en `MAP2` —fallback al más cercano en mapas legacy—, terreno,
frame, posición y random/triggers) y registran el edificio con bounds
conservadoras como parent sortable; los layouts `TileSeq`/children completos de
industria y casa ya reemplazan el suelo/edificio vanilla. Las variables `0x44`,
`0x60`/`0x61` (conteos por `HouseID`) y `0x62`/`0x63` (información/frame de
teselas vecinas) usan el mapa y una instantánea de conteos por pase. El
callback de fundación `0x150` ya decide, por casa, si se conserva el cimiento
nivelado; siguen pendientes los conteos por clase, aceptación de estaciones,
color/view y las paletas especiales no basadas en la rampa de compañía fuera
del renderer de vehículos, además de un contrato runtime completo.
El sprite-stack de vehículos ya resuelve grupos
Action2 real (loaded/loading) y materializa hasta ocho capas como children
ordenados por unidad. La compra y el autoreemplazo de trenes y vehículos de
carretera materializan las piezas articuladas y enlazan la cadena; el
movimiento vial sincroniza las unidades detrás de la cabeza y el renderer las
mantiene como children. El historial road se persiste y permite resolver
cadenas de varias teselas; la orientación espejo del callback también se
persiste por unidad y selecciona la vista invertida. Action0 y Action3 de
vehículos aceptan la codificación `ExtendedByte` y conservan IDs locales de
hasta 14 bits al enlazar y renderizar piezas articuladas. Las listas de badges
de vehículos y tipos de vía se traducen con GlobalVar `0x18` y alimentan las
variables `0x64`/`0x65`/`0x7A`, incluidos offsets relativos. Siguen
siendo residuales los scopes/callbacks avanzados que requieren estado completo
de consist; los
wagon overrides de Action3 ya conservan la cadena de motores anterior y se
seleccionan por cargo con fallback al grupo default.
El callback de vehículo `0x32` ya se ejecuta en el barrido económico
escalonado, conserva `day_counter` y triggers pendientes entre saves, y aplica
la máscara de reseed del grupo Action2 activo. Su resultado conserva los bits
de invalidación de paleta y la huella de Action2 que consume la caché visual,
por lo que un cambio de randomización no reutiliza la textura anterior.
La API `trigger_vehicle_randomisation_chain` ya conserva los 16 bits de la
palabra aleatoria y propaga `NewCargo`/`AnyNewCargo`, `Depot` y `Empty` por la
cadena, respetando la palabra compartida o independiente que corresponde a
cada trigger. La simulación conecta `NewCargo` al primer lote cargado de
industria o estación, `Empty` al vaciado completo del consist y `Depot` al
borde de entrada de trenes, barcos, vehículos de carretera y aeronaves (el
hangar es el estado físico del avión).
El callback `0x2D` (color mapping) también se consulta para motores NewGRF con
la máscara correspondiente y sus paletas de compañía `775..790`, 2CC
(`SPR_2CCMAP_BASE + primary + secondary * 16`) y crash (`804`) ya entran en
la clave de caché de sprites runtime. Las 23 libreas por esquema y la herencia
de grupos se resuelven para ambos canales; los mapas Action5 propios se
consultan cuando el GRF los instala. Sigue pendiente la invalidación visual
completa del callback en consumidores que no pasan por la caché de vehículos.
El callback `0x36` (modify property) ya expone resultados signed/unsigned de
15 bits y alimenta el acortamiento de unidades de tren y carretera mediante las
propiedades `0x21`/`0x23` cuando no hay CB11. La velocidad efectiva consulta
`0x09` (tren), `0x15` (carretera), `0x0B` (barco) y `0x0C` (aeronave) durante el
movimiento, pendientes, crucero, adelantamiento y rating de estación, con
fallback a Action0 y writeback de `7C`. La capacidad también consulta las
propiedades `0x14`/`0x0F`/`0x0D` por clase (y `0x11` para correo aéreo) al
comprar, refitar y materializar articulados, conservando un callback válido de
cero. Potencia (`0x0B`/`0x13`), peso (`0x16`/`0x14`) y esfuerzo tractor
(`0x1F`/`0x18`) también se resuelven con sus unidades nativas y alimentan el
recálculo físico de consist ferroviario; los ceros válidos y las piezas
articuladas viales sin motor se conservan. El tick vial de la simulación ya
resuelve esos valores contra el catálogo activo, incluida la comparación de
velocidad de `RoadVehCheckOvertake`; las APIs legacy sin catálogo aún usan el
fallback estático.
La capacidad dinámica durante la partida ya se refresca al entrar en
`LoadUnloadStation`, incluyendo la suma de consist y las unidades articuladas;
los factores de compra/explotación de CB36 también se aplican al construir,
vender, autoreemplazar, valorar activos y cobrar el coste anual. Quedan las
APIs legacy sin catálogo y el resto de propiedades Action0.
Las operaciones de depósito y la importación SAV refrescan `ConsistChanged`
contra el catálogo activo después de acoplar, desacoplar, mover o vender
unidades, por lo que las cachés de capacidad, velocidad, potencia, peso y
esfuerzo tractor no vuelven a la tabla vanilla.
La predicción ferroviaria de salida de tesela usada por las señales y la salida
de depósito también recibe el catálogo activo: `PROP_TRAIN_SPEED` (`0x09`) se
resuelve sobre una copia del vehículo y limita los dos pasos especulativos del
*locomotive handler*, sin escribir dos veces los registros `7C`. La regresión
`train_tile_prediction_uses_newgrf_speed_property` cubre el caso reductivo;
potencia/TE/arrastre dinámicos y el resto de propiedades siguen residuales.
En barcos, la velocidad NewGRF ya respeta el orden nativo de `Ship::UpdateCache`:
primero se consulta `PROP_SHIP_SPEED` (`CBID_VEHICLE_MODIFY_PROPERTY`, `0x0B`)
y después se aplica la fracción de mar/canal. La regresión
`ship_cb36_speed_is_fractioned_after_callback` fija que un callback 80 con
fracción 128/256 produce 40, sin volver a la velocidad Action0 del catálogo.
Las propiedades dinámicas restantes y las APIs legacy sin catálogo siguen
siendo residuales.
La ruta común de movimiento y el controlador de barcos reciben el catálogo
activo, y el cálculo de `StationVisit` usado por ratings también resuelve la
velocidad CB36 desde ese catálogo; los helpers sin catálogo siguen siendo
compatibilidad explícita para fixtures y consumidores legacy.
El `sound_effect` de Action0 de vehículos también se traduce en la salida:
valores globales usan el baseset y valores `SOUND_COUNT + id` buscan el sample
local de Action11, mientras `0`/`0xFF` conservan el sonido vanilla.
La carga gradual ya ejecuta CB12 (`load_amount`) cuando el motor declara la
máscara correspondiente.
Los focos naval
`138,7..140,10` y de muelle `136,1..139,3` vinculan
7/7 parents candidatos al orden final C++; es evidencia del contrato de cajas y
no una certificación raster. Los 383 comandos `industry-building` de Kale ya
están contenidos por `world-draw`; eso no equivale a que sus variantes dinámicas
o NewGRF tengan parent/children runtime. La relación rail base/vía posterior a
fundación ya queda cubierta en runtime. El ancla visible de cada
`DrawFoundation` aplica también `SpriteBounds.origin` antes de proyectar el
sprite; para la media foundation rail añade el recorte `SubSprite` y no vuelve
a aplicar el offset de child ya compensado por ese origen. En el foco Kale
`(229,149)`, la foundation `5499` con origen `(8,0,0)` deja de abrir rombos
negros ni triángulos verdes: `world-draw` conserva 282/282 comandos contenidos.
El hito focal `afaec71d` verificó el artefacto a `0,25×`, `1×` y `2×`, pero su
medición previa a este corte queda en el commit histórico y no se compara con
la tabla actual. Persisten otras familias de infraestructura en las vistas
amplias, por lo que #326 sigue abierto y no hay paridad raster. Restan children,
clipping, anclajes finales y framebuffer fuera de este foco; el siguiente
trabajo debe extenderse a piezas visibles de puentes y familias NewGRF de
estación, aeropuertos y objetos, sin rebajar el baseline ni extrapolar una
región a paridad general.

El camino de zoom conserva ahora también la representación correcta al cruzar
el límite de detalle: si el viewport pasa de overview `4×/8×` a sprites
individuales (o cambia entre ambos strides), el remap fuerza un rebuild y no
reutiliza los chunks que describían la capa anterior. Esto corrige el caso de
rombos persistentes/franjas negras después de alejar y volver a acercar; no
reduce la diferencia raster global ni cierra #326.

Actualización #549 (2026-09-08): las solicitudes de remapeo visual ya tienen
prioridad monótona `None < Incremental < Full`. Un paneo detallado sólo agrega
o retira chunks, conserva las entidades de chunks solapados y los vehículos;
una carga, una transición overview/detalle o una opción visual exige `Full` y
no puede ser rebajada por trabajo incremental posterior. La carga en caliente
de un mundo de iguales dimensiones reconstruye la capa completa y sincroniza
la cámara. Las regresiones headless cubren coalescencia, paneo real 256² de
ida/vuelta y carga de igual tamaño; la matriz de zoom sigue siendo la evidencia
del contrato de cobertura, no una declaración de paridad raster general.

En #331, el feedback de errores de comandos del HUD se traduce al consumir la
cadena española del comando, por lo que también cambia en vivo al alternar
`es`/`en`. Esto cubre construcción, vehículos, órdenes, estaciones, terreno,
autoridad y NewGRF sin tocar nombres propios ni texto editable; los mensajes
de ventanas que siguen generándose como párrafos y los catálogos upstream
continúan explícitamente pendientes.

Actualización #370 (2026-09-05): la ventana de trucos y su entrada en Ajustes
usan claves `es`/`en` en vivo, incluido su estado dinámico. Las fechas que el
cliente materializa en CheatWindow, la statusbar y la barra del editor pasan
por la presentación del locale (por ejemplo, `16 Jun 1950` en inglés), sin
alterar ticks, SAV ni noticias que son datos de simulación. La lista de
objetivos ahora construye también su estado vacío inicial; títulos y cuerpos
provenientes de GameScript o jugadores siguen sin traducirse. Este corte no
abarca titulares/cuerpos generados ni los catálogos upstream completos, por lo
que #331 permanece abierto.

Actualización posterior de #331 (2026-09-05): el cuerpo completo de Ayuda
ahora alterna `es`/`en` en vivo y preserva nombres de comandos y hotkeys. La
captura real en inglés confirma la superficie y el viewport con scrollbar
clásico mantiene el contenido dentro de una pantalla baja. Titulares/cuerpos
generados y los catálogos upstream permanecen fuera de este corte.

El perfil `CLEAN` normaliza la UI, las preferencias persistidas y los overrides
de transparencia conocidos, pero no convierte al renderer actual en un gate
pixel-perfect: mientras el orden global de composición siga divergente, la
captura debe servir para localizar y medir, no para certificar paridad.

Ya existe un port puro y testeado de `ViewportSortParentSprites` en
`render/viewport_sort.rs`, incluidos parents vacíos y children. Las capas BUILD
vanilla de paradas Bus/Truck, depósitos viales, postes de waypoints viales,
árboles `MP_TREES` y sus copas combinadas,
las seis mitades StationGfx de muelle, el ground/dique de Canal, las pendientes vanilla de Río, los seis layouts del depósito naval, los
bundles de catenaria/fachada de depósitos ferroviarios y las entradas eléctricas
de túnel con sus fachadas combinadas, los faroles viales, casas vanilla y el
subconjunto plano/estático de industrias vanilla ya aportan bounds al compositor.
En particular, la secuencia vanilla de estación rail PPP/cable/plataforma ahora
materializa sus prismas como parents globales, y el vidrio de techo queda como
child de su techo precedente. Las demás familias
todavía carecen de bounds, identidad de parent o vínculo de children completos;
esa cobertura parcial no es evidencia de composición global aplicada.

Actualización #326-ROADSIDE-DETAILS (2026-09-09): los detalles de
`DrawRoadDetail` —faroles `1406`/`1407` y árboles roadside `4626`— entran
ahora como parents individuales en el compositor global. Cada uno conserva la
caja nativa `{dx,dy,0} × {2,2,16}`, ancla su Z sobre la superficie efectiva y
recibe un orden de inserción posterior a las fundaciones y anterior a
`DrawBridgeMiddle`. En Kale `(189,117)`, `1280×720`, escala normal y perfil
limpio, la traza candidata pasó de cero a 313 detalles roadside; frente a la
traza nativa scoped quedan cuatro tuplas ausentes y tres adicionales de
borde/scope. La captura limpia baja de 97.256 (10,553 %) a 93.780 (10,176 %)
píxeles distintos y el delta medio por canal de 3,828 a 3,705. Las otras cinco
escalas de la matriz (`0,25×`, `0,5×`, `2×`, `4×`, `8×`) no cambian. Es una
mejora focal del productor y no resuelve composición por segmentos, clipping,
pivotes ni framebuffer; #326 permanece abierto.

Actualización #326-RAIL-STATION-GLOBAL (2026-09-09): `DrawRailCatenary` y
`DrawRailTileSeq` de estaciones rail vanilla dejan de reordenarse en un vector
local. Cada PPP, cable y capa `TILE_SEQ_LINE` conocida entra como parent del
compositor global antes de `DrawBridgeMiddle`; `1083`–`1086` conserva su
semántica de máscara como child del techo inmediatamente anterior. Waypoints
rail y layouts NewGRF quedan deliberadamente fuera: aún no publican el contrato de
parents/children completo. En la traza scoped de Kale `(189,117)`, al
normalizar el flag nativo de transparencia, las tuplas parent exactas comunes
con OpenTTD pasan de 1.136 a 1.330: se añaden 195 sin perder ninguna. La
candidata contiene 17 plataformas `1070`, 18 `1072` y las entradas de
catenaria asociadas; quedan tres `1072` y tres tuplas de catenaria nativas sin
contraparte en este corte. La captura limpia normal baja de 93.780 (10,176 %)
a 93.173 (10,110 %) píxeles distintos y el delta medio por canal de 3,705 a
3,672. La matriz completa de píxeles distintos es `0,25×`
234.392→233.640, `0,5×` 389.710→388.068, `1×` 93.780→93.173, `2×`
532.663→532.807, `4×` 750.289→750.107 y `8×` 705.911→705.907. Por tanto la
mejora no es monótona: `2×` aumenta 144 píxeles y el delta medio sube en
`0,25×`, `2×` y `8×`. Esta etapa corrige el productor y su orden global, no la
composición segmentada, clipping, pivotes ni framebuffer; #326 y el contrato
global completo de children de #561 siguen abiertos.

Actualización #326-ROAD-STOP-GLOBAL (2026-09-09): las capas BUILD
`TILE_SEQ_LINE` vanilla de paradas Bus/Truck ya no usan el vector local: cada
una publica un parent global con la caja literal del layout y conserva la
profundidad fuente antes del sort. Sus claves empiezan en el ordinal 2, dejando
reservados los slots nativos de fundación y catenaria; esta última todavía es
un productor local separado, por lo que el corte no afirma que la secuencia
vial completa esté globalmente compuesta. Waypoints, depósitos viales y layouts
NewGRF tampoco se mezclan aquí. En Kale `(189,117)`, la traza candidata añade
56 registros de la familia visible `5978`–`5983` y la intersección de tuplas
parent exactas normalizadas pasa de 1.330 a 1.385. No queda una tupla única
nativa de esa familia sin contraparte candidata; los segmentos del oráculo
nativo repiten algunas geometrías, así que eso no equivale a emparejar sus
registros crudos uno a uno. La captura limpia normal cambia de 93.173
(10,110 %, delta medio 3,672) a 93.226 (10,116 %, 3,674) píxeles distintos.
La matriz completa es `0,25×` 233.640→234.056, `0,5×`
388.068→388.170, `1×` 93.173→93.226, `2×` 532.807→532.855, `4×`
750.107→750.092 y `8×` 705.907→705.908. Sólo `4×` baja 15 píxeles;
las otras escalas empeoran levemente. Esta etapa corrige el productor y hace
visible su contrato al compositor, no declara mejora raster ni paridad global;
#326 permanece abierto.

Actualización #326-ROAD-DEPOT-GLOBAL (2026-09-09): las fachadas BUILD vanilla
de depósitos viales (`1408`–`1413`) pasan del orden local a parents reales del
compositor global. Cada `TILE_SEQ_LINE` conserva su prisma `sx×sy×20`, ancla
NFO y profundidad fuente; el ordinal 1 deja el 0 a la foundation en una
pendiente. El suelo sigue siendo child de esa foundation y los overlays
custom y las variantes tram `DEPOT_NO_TRACK` no se incorporan a este corte. En Kale `(189,117)`, la traza
añade dos parents `1408` y dos `1409`, no elimina ninguna tupla candidata y la
intersección parent exacta normalizada con OpenTTD pasa de 1.385 a 1.389; no
queda una tupla única nativa de esas fachadas sin contraparte candidata. La
matriz de píxeles distintos no empeora: `0,25×` 234.056→234.056, `0,5×`
388.170→388.170, `1×` 93.226→93.207, `2×` 532.855→532.819, `4×`
750.092→750.086 y `8×` 705.908→705.906. En normal el delta medio varía de
3,674282 a 3,674402, por lo que la reducción de 19 píxeles no es una
declaración de paridad ni de mejora general del framebuffer. #326 sigue
abierto por catenaria/waypoints viales, producers restantes, composición por
segmentos, clipping, pivotes y framebuffer.

Actualización #326-ROAD-DEPOT-TRAM-BASELINE (2026-09-09): un depósito de
tranvía vanilla puro —`m4()`/`m3hi = INVALID_ROADTYPE (63)` y
`m8()[6..12] = ROADTYPE_TRAM`— ya relocaliza toda la secuencia BUILD de
`_road_depot` al bloque Action5 `SPR_TRAMWAY_DEPOT_WITH_TRACK`. Así, la boca y
fachada SE pasan de `1408`/`1409` a `6035`/`6036` (y análogamente las otras
direcciones), conservando los prismas `TILE_SEQ_LINE` y la profundidad global,
pero sustituyendo tamaño/ancla por los NFO de los sprites `tramway_049+`.
La regresión ECS fija IDs, assets, bounds, ordinales y centros de ambas capas;
no dibuja un `SPR_TRAMWAY_OVERLAY` separado porque el set relocalizado ya
contiene la vía. `ROTSG_DEPOT` custom, `ROTSG_OVERLAY` y Action5
`DEPOT_NO_TRACK` seguían pendientes en este corte base. No hay nuevo foco Kale
ni métrica raster, y #326 permanece abierto.

Actualización #326-ROAD-DEPOT-NEWGRF (2026-09-09): `ROTSG_DEPOT` (selector
8) ya sustituye la secuencia BUILD de un depósito vial con el grupo Action3 del
roadtype NewGRF activo. Si la tesela conserva roadtype, éste tiene prioridad;
sólo `INVALID_ROADTYPE` deriva al tramtype, igual que `DrawTile_Road`. Las seis
vistas relocatables conservan el ID lógico, prisma `TILE_SEQ_LINE`, ordinal y
profundidad fuente vanilla, pero toman tamaño/ancla de la vista Action1/2 tras
evaluar terreno, random, tablas de tipo y parámetros del GRF; además hornean
la `GetCompanyPalette` del propietario y la incorporan a la clave de caché. La
misma ruta de caché/evaluación ahora sirve a puentes y depósitos. La regresión
ECS de un SE sintético fija ambas texturas, la paleta, anchors, boxes e
inserción global. No hay foco Kale ni métrica raster nueva; `ROTSG_OVERLAY` y
Action5 `DEPOT_NO_TRACK` siguen pendientes, por lo que #326 continúa abierto.

Actualización #326-ROAD-DEPOT-ACTION5-NO-TRACK (2026-09-09): el estado
runtime de Action5 `0x0B` conserva ahora la última carga activa que cubrió los
slots de depósito `49` (`WITH_TRACK`) o `113` (`NO_TRACK`), incluyendo el
orden entre GRFs; el bloque base `openttd.grf` parte de `WITH_TRACK`. En un
depósito vanilla de tranvía puro, `NO_TRACK` relocaliza las capas BUILD SE de
`1408`/`1409` a `6099`/`6100` y dibuja aparte
`SPR_TRAMWAY_OVERLAY + GetRoadSpriteOffset(SLOPE_FLAT, DiagDirToRoadBits)`.
Cada slot Action5 real conserva su ancla/tamaño NFO, el prisma/ordinal
`TILE_SEQ_LINE` canónico y hornea la paleta del propietario en una entrada de
caché separada; los slots no reemplazados mantienen el atlas base. Las
regresiones cubren precedencia de stack, paletas de dos propietarios y el SE
`NO_TRACK` con overlay, bounds e imágenes Action5. No hay medición Kale nueva:
`ROTSG_OVERLAY`, la composición de tramtypes custom y clipping/pivotes/
framebuffer siguen fuera, por lo que #326 continúa abierto.

Actualización #326-ROAD-DEPOT-ROTSG-OVERLAY (2026-09-10): el depósito vial
consulta ahora el roadtype NewGRF con la misma prioridad road→tram de
`DrawTile_Road` antes de decidir sus capas. `ROTSG_GROUND` (selector 2) es el
contrato de `UsesOverlay()`: si no ganó `ROTSG_DEPOT`, `ROTSG_OVERLAY`
(selector 1) se resuelve con
`GetRoadSpriteOffset(SLOPE_FLAT, DiagDirToRoadBits(dir))`, conserva su ancla
NFO y queda como `DrawGroundSprite` —child de `FOUNDATION_LEVELED` en una
pendiente—. Si el overlay falta o resuelve vacío no reaparece el riel vanilla;
si gana `ROTSG_DEPOT`, tampoco se dibuja la capa separada. Las regresiones ECS
fijan la selección GROUND/OVERLAY, la ancla SE y la prioridad sobre
`ROTSG_DEPOT`. No hay foco Kale ni métrica raster nueva: el fallback Action5
para tramtypes custom, clipping, pivotes y framebuffer continúan abiertos en
#326.

Actualización #326-ROAD-DEPOT-CATENARY-ACTION5 (2026-09-10): la decisión del
fallback de depósito ya lee los metadatos Action0 del roadtype efectivo por
separado de sus vistas Action3. Cualquier tipo con `RoadTypeFlag::Catenary`
entra al bloque Action5 global: un tramtype puro sin `UsesOverlay()` conserva
`DEPOT_WITH_TRACK` cuando ese fue el último replacement activo; un roadtype
válido o un tipo con ground propio fuerza `DEPOT_NO_TRACK`, como
`DrawTile_Road`. Esto permite usar los sprites Action5 incluso cuando el tipo
custom no publicó una vista visual propia. La ECS construye ambos tipos sin
Action3 y fija `6035`/`6036` frente a `6099`/`6100`, incluidos los parents y
profundidades. No se cierra #326: la composición completa de superficies,
catenaria y layouts de tramtypes custom, además de clipping, pivotes y
framebuffer, sigue pendiente.

Actualización #326-SHIP-DEPOT-WATER-GROUND (2026-09-10, `ca239842`): la
auditoría de la captura naval confirmó un gap de raster que no estaba separado
en el inventario. El modelo conserva `WaterClass` también para
`TileKind::ShipDepot`, y las seis piezas 4070..4075 se posicionan con sus
tamaños/anclas NFO reales (`4070/4071` 64×64, `4072/4073` 32×53 y
`4074/4075` 14×13), mientras los prismas `TILE_SEQ` de `water_land.h` mantienen
los cuatro casos de eje/parte. El ground de Canal ya reproduce la decisión de
`DrawWaterEdges`: agua 4061 más los slots de dique 5380..5391, con recortes y
anclas extraídos del NFO activo y regresiones de selector, spawn y transforms.
Mar sigue sin diques, como en OpenTTD, y los sprites/bordes de Río en pendiente
continúan pendientes; por eso este avance no declara paridad ni cierra #326 ni
#567. La división quedó registrada en [#563](https://github.com/cavazquez/openttdrs/issues/563)–[#567](https://github.com/cavazquez/openttdrs/issues/567).

Actualización #326/#567-RIVER-WATER-GROUND (2026-09-10, `2dee9535`): la
comparación con `DrawRiverWater` completa el ground vanilla que faltaba en el
corte anterior. Las pendientes `SLOPE_SE`, `SLOPE_NE`, `SLOPE_SW` y `SLOPE_NW`
seleccionan respectivamente `SPR_CANALS_BASE+0..3` (`5328..5331`), con los
cuatro recortes y anchors NFO del perfil OpenGFX activo. La rejilla ya no aplana
las alturas de una tesela `WaterClass::River`; el batch conserva el sprite como
`WaterTile::STATIC`, y un `ShipDepot` fluvial importado lo emite antes de sus
capas `TILE_SEQ`. El perfil vanilla no publica `CF_RIVER_EDGE`, por lo que no
se inventan bordes fluviales: los callbacks/sprites River de NewGRF, el caso
Canal genérico fuera de depósitos y la comparación framebuffer siguen abiertos.
Las regresiones del cliente pasan 1305 tests (2 ignorados); #326 y #567 siguen
abiertos.

Actualización #326/#567-CANAL-WATER-EDGES (2026-09-10, `ff65f7a2`): el
selector de `DrawWaterEdges(true, 0, tile)` y la materialización de los slots
5380..5391 se comparten ahora entre `ShipDepot` y las teselas Canal genéricas.
Esto corrige también las esquinas/diques del agua de canal fuera de una
estructura, sin convertirlos en `WaterTile` animados ni en parents sortables.
La cobertura queda probada con el caso aislado de ocho piezas y con los
depósitos; #326 y #567 siguen abiertos sólo por los callbacks River/Canal
custom de NewGRF, la composición global y el framebuffer.

Actualización #326/#567-CANAL-ACTION5-GROUND (2026-09-10, `bdc72551`): las
rutas reales de spawn del mundo ya reciben el estado runtime
`canal_action5_newgrf_sprites`. Los slots 0..3 de `0x08 Canals` reemplazan las
cuatro pendientes de Río y los slots 52..63 reemplazan los doce diques, tanto
en teselas Canal como en el ground previo de `ShipDepot`. El
`NewGrfAction5SpriteCache` materializa la textura RGBA sin perder
`width/height/x_offs/y_offs` NFO; cuando falta cache, imagen o sprite la
representación vanilla queda intacta. Las regresiones cubren un dique de
depósito, una pendiente fluvial, el cache de ambos rangos y el fallback de
agua; la suite focalizada de agua pasa 50 tests y Clippy estricto queda verde.
Esto cierra esta subbrecha de reemplazos Action5, pero no #326 ni #567:
siguen pendientes `CF_RIVER_EDGE`/callbacks y sprites River/Canal custom, la
traza completa con bounds/paleta y la comparación de framebuffer.

Actualización #326-TUNNEL-CATENARY-GLOBAL (2026-09-09):
`DrawRailCatenaryOnTunnel` ya conserva su `SpriteCombine` en runtime. En una
boca eléctrica el cable de entrada `5656`/`5658` es el parent global con el
prisma `SpriteBounds` literal; la fachada frontal vanilla/Action5 y, cuando
existe, `RTSG_TUNNEL_PORTAL`, quedan como children del mismo bloque atómico.
Si el PNG de catenaria no se puede resolver, la fachada conserva su parent
propio: el fallback no pierde ni el sprite ni su orden. En Kale `(189,117)`,
`1280×720`, perfil limpio, la traza runtime contiene las cuatro cajas visibles
de cable y el inventario `world-draw` no deja ninguna de esa familia sin
contraparte. La traza scoped normalizada conserva tres de esas filas por su
segmentación de viewport; aun así la intersección exacta sube de 1.389 a 1.392
y no pierde tuplas nativas. La matriz de píxeles distintos es `0,25×`
234.056→234.056, `0,5×` 388.170→388.158, `1×` 93.207→93.194, `2×`
532.819→532.788, `4×` 750.086→750.081 y `8×` 705.906→705.905; el delta medio
normal baja de 3,674402 a 3,668558. Es una corrección local de composición,
no paridad global: familias restantes, clipping, pivotes y framebuffer siguen
abiertos en #326, y el contrato global completo de children sigue en #561.

Actualización #326-CAPTURE-FREEZE (2026-09-09): el modo de captura instala
`VisualCaptureFreeze` antes de la primera transición a `InGame`. Así cubre el
intervalo en que `SimRunState` nace como `Running` y la petición de `Paused`
desde `OnEnter` todavía no se materializó: antes se filtraban tres ticks y las
capas aeroportuarias animadas de Kale pasaban del radar/manga nativos
`2685`/`2678` a `2686`/`2679`. La regresión de simulación prueba que no avanza
ningún tick en ese intervalo, y las capturas limpias a 40 y 180 frames son
byte-idénticas; la traza vuelve a publicar los dos IDs y sus cajas nativas.
La matriz del mismo SAV mejora en cinco escalas: `0,25×` 234.056→233.848,
`0,5×` 388.158→387.222, `1×` 93.194→92.419, `2×` 532.788→532.259 y `4×`
750.081→749.705 píxeles distintos; a `8×` sube levemente
705.905→705.953 y el delta medio 30,018109→30,022781. Esa excepción queda
registrada: este corte hace reproducible el instante del SAV, no declara una
mejora general del framebuffer ni cierra #326 o #561.

Actualización #326-PAINT-RECT-CULLING (2026-09-09): el filtro preciso previo
al sorter ya no decide la visibilidad de un parent no vacío por su prisma 3D.
`AddSortableSpriteToDraw` lo hace por el rectángulo semiabierto del PNG antes
de encolarlo; el cliente reproduce ese contrato con la geometría que Bevy
compone (`custom_size`, recorte/atlas, `Anchor`, escala y rotación). Las cajas
vacías mantienen su prueba 3D y un asset aún no resuelto usa el fallback
geométrico anterior. En Kale `(189,126)`, `1280×720`, perfil `clean-static` y
Normal, el inventario normalizado exacto contra el mismo frame nativo pasa de
1.552 a 1.570 tuples comunes: los faltantes nativos bajan de 29 a 11 y los
candidatos sin contraparte de 116 a 100. Así entran, entre otros, los parents
Maglev `1235`, `1241`, `1244` y `1246` del borde izquierdo sin abrir un margen
global de prefetch. El PNG Normal es determinista entre dos capturas y cambia
de 100.182 a 100.151 píxeles distintos; el delta medio por canal varía
levemente de 3,888860 a 3,888904. La matriz vigente mide 352.960 / 396.048 /
100.151 / 524.417 / 750.195 / 692.486 píxeles distintos en
`0,25×`/`0,5×`/`1×`/`2×`/`4×`/`8×`. Es una corrección del contrato de culling,
no paridad de framebuffer: los 11 parents nativos residuales, 100 candidatos
adicionales y las diferencias raster amplias mantienen #326 y #561 abiertos.

Actualización #326-ROAD-WAYPOINT-GLOBAL (2026-09-09): los cuatro postes
vanilla `TILE_SEQ_LINE` de road waypoint (`6143`/`6144` en eje X y
`6141`/`6142` en eje Y) pasan del orden local a parents del compositor global
en terreno plano. Conservan los prismas literales de `station_land.h`
`16×3×16`/`3×16×16`, la profundidad fuente y los ordinales 2/3, después de
reservar los lugares de fundación y catenaria. En pendiente no se fuerza esa
independencia: cada poste sigue como child de la foundation nivelada. La
regresión ECS comprueba el enlace plano X y la profundidad fuente; otra prueba
convierte ambos ejes a las cajas absolutas exactas, y la regresión inclinada
preserva el vínculo y el orden local con la foundation. Kale no contiene un
waypoint vial focal,
por lo que esta etapa no atribuye cambio alguno a la matriz raster. #326 sigue
abierto por catenaria vial, layouts custom/NewGRF, producers restantes,
clipping, pivotes, children globales y framebuffer.

Actualización #326-ROAD-CATENARY-GLOBAL (2026-09-09): cada llamada de
`DrawRoadTypeCatenary` de una tesela `MP_ROAD` normal publica ahora sus
`AddSortableSpriteToDraw` como parents del compositor global. El recorte
trasero conserva tres columnas literales —oeste `(15,0,z)×(1,1,z_wires)`,
norte `(0,0,z)×(1,1,z_wires)` y este `(0,15,z)×(1,1,z_wires)`— y el frente
conserva la losa `(0,0,z_wires)×(16,16,1)` de `road_cmd.cpp`; la base efectiva
posterior a `DrawFoundation`, la profundidad fuente y la ancla NFO viajan con
cada parent. Los ordinales 4–11 preservan el stream carretera → tranvía y no
colisionan con fundaciones ni roadside. El mismo contrato se aplica a un grupo
`ROTSG_CATENARY_*` NewGRF cuando se resuelve; no se fuerza un sprite ausente.
La regresión ECS comprueba los ocho recortes de una calle road+tram y sus
prismas/ordinales exactos; otra cubre la columna inclinada. Las paradas y
waypoints viales siguen usando su ruta local en este corte, porque sus layouts
BUILD ya ocupan un contrato de ordinales distinto. Kale no tiene un foco vial
de catenaria reproducido para esta etapa, así que no se atribuye un cambio a la
matriz raster. #326 sigue abierto por esas paradas/waypoints, producers
restantes, clipping, pivotes, children globales y framebuffer.

Actualización #326-ROAD-WAYPOINT-CATENARY-GLOBAL (2026-09-09):
`DrawTile_Station` emite `DrawRoadCatenary` después del suelo de un road
waypoint y antes de `DrawRailTileSeq(TO_BUILDINGS)`. El waypoint vanilla sin
`TileLayout` custom publica por ello sus tres columnas traseras y su frente
como parents globales, con los prismas literales de `road_cmd.cpp`, base
efectiva, profundidad fuente y ancla NFO. Los ordinales 4–11 reservan el
stream completo carretera → tranvía y los dos postes BUILD pasan a 12/13, sin
colisionar con la foundation. En una pendiente la catenaria sigue siendo un
parent con la altura nivelada; suelo y postes BUILD conservan su vínculo child
con la foundation. Las regresiones ECS cubren el waypoint X plano y el
inclinado, incluidos bounds, ordinales, profundidad fuente y altura efectiva.
Los waypoints con layout NewGRF y las paradas Bus/Truck siguen locales hasta
reconciliar sus contratos BUILD; no se les atribuye este arreglo. Kale no
contiene un foco vial de waypoint/catenaria para medir raster, así que #326
permanece abierto por esos productores, clipping, pivotes, children globales y
framebuffer.

Diagnóstico #326-ROADSTOP-SORT-SCOPE (2026-09-15): la vista de
`Kale_TitleGame.sav` alrededor de `19,210` (800×600, `Normal`) se exportó en
ambos motores. La captura nativa registra `8` invocaciones independientes del
sorter y `1024` parents; la candidata registra `765` parents globales y `30`
proxies locales. La inversión que el comparador lineal mostró entre la capa de
parada (`sprite 1302`) y la estación (`5978`) es un falso positivo de alcance:
se comparó un segmento nativo con un vector global de Bevy. La diferencia
raster es `21526/480000` píxeles (`4,4846%`, delta medio `1,3792`) y mezcla
techos de estación, puente, edificios y árboles; no demuestra un defecto de
road-stop. El stream estructural de esa zona y el foco específico anterior
siguen coincidiendo. No se modifica el compositor ni se cierra #326; queda
pendiente un comparador por segmentos o un foco aislado antes de usar el orden
como evidencia de una regresión.


Actualización #326-ROAD-STOP-CATENARY-GLOBAL (2026-09-09): las paradas
Bus/Truck vanilla sin `TileLayout` custom ya respetan el orden nativo
suelo/overlay → `DrawRoadCatenary` → `DrawRailTileSeq(TO_BUILDINGS)`. Sus
columnas traseras y frente road/tram son parents globales con los prismas de
`road_cmd.cpp`, la base efectiva posterior a foundation y profundidad fuente;
los ordinales 4–11 preceden a las capas BUILD desde 12. La regresión ECS cubre
una drive-through plana y otra nivelada en pendiente, verificando bounds,
altura efectiva, ordinales y el vínculo child de sus capas de suelo. Las
paradas y waypoints con `TileLayout` NewGRF completo o incompleto comparten ya
la catenaria global 4–11; si el layout incompleto cae al fallback atómico,
sus capas BUILD vanilla comienzan en 12. Sólo `NoCatenary` conserva los
ordinales legacy. Kale no tiene un foco vial reproducible para medir raster;
#326 permanece abierto por esa evidencia raster, clipping, pivotes, children
globales y framebuffer.

Actualización #326-ROAD-STOP-STATIC-TILELAYOUT-GLOBAL (2026-09-09): las
paradas Bus/Truck con `TileLayout` NewGRF completo y materializable entran
también en el stream global nativo: la catenaria road/tram ocupa 4–11 y sus
parents BUILD arrancan en 12. El cambio conserva el prisma `TILE_SEQ_LINE`,
la profundidad fuente y el child ligado a su parent NewGRF; la regresión ECS
verifica esos bounds/ordinales y las texturas Action1 de ground, parent y
child. Los layouts incompletos —sprites base o paletas sin materialización
atómica— conservan deliberadamente su fallback/orden local, y los road
waypoints con layout NewGRF siguen pendientes. No hay foco Kale vial para
atribuir una variación raster; #326 y #561 continúan abiertos por composición,
clipping, pivotes, children globales y framebuffer.

Actualización #326-ROAD-WAYPOINT-STATIC-TILELAYOUT-GLOBAL (2026-09-09): los
road waypoints con `TileLayout` NewGRF completo y materializable ya respetan
el mismo orden suelo `WaypGround` → `DrawRoadCatenary` → BUILD: los cables
road/tram ocupan 4–11 y los parents `TILE_SEQ_LINE` arrancan en 12. El helper
ECS común cubre paradas Bus/Truck y un RoadWaypoint, preservando bounds,
profundidad fuente, texturas Action1 y el vínculo child/parent. Los layouts
incompletos conservan deliberadamente la catenaria directa y el fallback
existente; no se reclama raster nuevo ni se cierra #326 o #561.

Actualización #326-ROAD-STOP-LAYOUT-FALLBACK (2026-09-10, `55d570f2`): el
fallback de un `TileLayout` de parada vial incompleto queda fijado como
atómico. La regresión construye una parada Bus con ground/parent `Action1`
válidos y un child que requiere una paleta no materializable; el renderer
descarta todo el layout custom parcial y conserva el asfalto vanilla
`SPR_ROAD_PAVED_STRAIGHT_*`, las dos capas BUILD vanilla y la catenaria directa
de la ruta local. La prueba además verifica que ninguna textura NewGRF ni
parent custom sobreviva al fallback. El RoadWaypoint completo ya tiene su
regresión paralela y su variante incompleta conserva el mismo contrato. Esto
delimita #563, pero no habilita todavía el sort global de la catenaria directa
ni aporta una comparación raster/oráculo específica; #326 y #561 siguen
abiertos.

Actualización #326-ROAD-STOP-LAYOUT-CATENARY-GLOBAL (2026-09-12): la catenaria
road/tram de una parada o waypoint ya entra al compositor global aunque el
`TileLayout` NewGRF no pueda materializarse completo. El fallback sigue siendo
atómico —descarta ground/BUILD custom parciales—, pero conserva los recortes
de catenaria con sus prismas `DrawRoadTypeCatenary` en 4–11 y emite el BUILD
vanilla posterior desde 12. La regresión ECS cubre parada y waypoint
incompletos, ambos ejes y layout vacío; `NoCatenary` mantiene su ruta legacy.
Esto resuelve la brecha estructural de #563; aún falta el foco raster/oráculo
vial y no se cierra #326 ni #561.

El ciclo focal de catenaria de #326 conserva ahora, junto con cada recorte
Action5 vanilla, su rectángulo y ancla NFO (`width`, `height`, `x_offs`,
`y_offs`). El renderer aplica además `SpriteBounds::origin` y
`SpriteBounds::offset` antes de proyectar el cable o poste, igual que
`AddSortableSpriteToDraw`; cubre vía normal, estación, depósito, puente y
túnel, y usa los metadatos decodificados cuando un NewGRF reemplaza el slot.
El mismo extractor genera y verifica las 36 entradas para que PNG y anclas no
diverjan. El hito de catenaria `6fc43010`, foco `(32,162)`, `384×320`, OpenGFX
8bpp, perfil `clean-static` y escala normal, fue una mejora focal de anclaje.
Sus números previos a este corte se conservan con ese commit, no como una
segunda lectura vigente; el orden global y otras familias de composición siguen
pendientes en #326.

Actualización #326-RAIL-WAYPOINT-GLOBAL (2026-09-09): el waypoint ferroviario
OpenGFX2 deja de depender del orden local. Sus cuerpos X `4974`/`4975` y Y
`4976`/`4977` entran como dos parents globales por tesela, con los prismas
literales `16×3×16`/`3×16×16`, la profundidad fuente y los ordinales 16/17
posteriores a la catenaria. Los toldos CC X `4978`/`4979` e Y `4980`/`4981`
conservan su posición de pantalla y quedan como children del cuerpo
correspondiente, por lo que el sorter los mantiene dentro de su bloque antes
del parent global siguiente. La regresión ECS cubre ambos ejes, bounds
absolutos, los cuatro vínculos y la ventana de profundidad; la unitaria fija
la geometría y los slots del layout OpenGFX2. Kale no contiene un foco de
waypoint ferroviario para atribuir un delta raster. #326 y #561 siguen abiertos
por producers restantes, clipping, pivotes, children globales y framebuffer.

Actualización #326-RAIL-DEPOT-GLOBAL (2026-09-09): el cable de entrada
`DrawRailCatenary` y las fachadas `DrawRailTileSeq` de depósitos ferroviarios
dejan de recibir sólo un orden local. El cable usa su prisma direccional de
`_rail_catenary_sprite_data_depot` como parent global en el ordinal 1; las
capas BUILD vanilla y `RTSG_DEPOT` usan los prismas `TILE_SEQ_LINE` de
`_depot_gfx_table` desde el ordinal 2, o desde 1 si no hay catenaria. La
fundación conserva como children sólo el suelo y la reserva PBS; incluso un
sprite `RTSG_DEPOT` inclinado conserva su ancla NFO y pasa a ser parent con la
superficie nivelada. La regresión ECS del depósito eléctrico SE comprueba
`5659`/`1063`/`1064`, sus bounds y el orden final `1063 → 5659 → 1064`; otra
cubre el grupo NewGRF inclinado. La evidencia estructural reutiliza Kale
`(195,17)` y no atribuye una nueva métrica raster. #326 y #561 permanecen
abiertos por producers restantes, clipping, pivotes, children globales y
framebuffer.

## Backlog sucesor activo

La ruta `61 → 0x60` ya conserva el parámetro `ExtendedByte` completo (WORD,
hasta 14 bits) en el contexto relativo; los IDs locales altos no se truncan al
resolver la variante de Action2.

Las listas nativas de badges de vehículos (`0x33`/`0x2A`/`0x26`/`0x24`) y tipos
de vía (`0x1E`) se traducen con GlobalVar `0x18`, se guardan en `EngineDef` y
catálogos rail/road, y alimentan las variables Action2 `0x64`/`0x65`/`0x7A`,
incluidos offsets relativos.

<!-- active-parity-backlog:start -->

## Paridad con OpenTTD 16.0

Las comprobaciones de esta versión se detallan en el registro técnico de cada bloque.

### Jugabilidad y fluidez

Las [pruebas de jugabilidad](parity/jugabilidad-16.md) comparan lo que tarda
en verse una acción, el movimiento de cámara y el avance de la partida.
Cada tarea tiene un gesto o una observación y un control independiente.

Los 36 casos de la auditoría de 16.0 tienen verificaciones documentadas.
No quedan tareas activas en este corte. Los resultados se limitan a los
escenarios y equipos que se detallan en cada registro.

<!-- active-parity-backlog:end -->

Orden y aceptación en el [plan vigente](parity/continuous-work-plan.md).

### Verificaciones de simulación y partidas en 16.0

El [control de mapas](parity/random-map-issues.md#regresión-acotada-de-160)
detalla las dos versiones instrumentadas y la fase de terreno de #611 y #612.
Los siguientes controles usan la [referencia fijada](parity/openttd-reference.json).

- #613 y #614. `python3 scripts/breakdown_16_oracle.py` reproduce 12 filas de
  carga, descarga y marcha. Las averías reducidas conservan fiabilidad y RNG
  en estación. El control normal y el vehículo en marcha respetan el tope del
  modelo de 39321 en escala nativa. Rust comprueba la conversión a porcentajes.
- #615. `python3 scripts/temperate_payment_oracle.py --check` conserva los 712
  casos previos y verifica ingresos de 115, 111, 104 y 83 con el envejecimiento
  en 0, 50, 100 y 250 %. El porcentaje se aplica al liquidar el pago.
- #616 a #618. `cargo test -p openttdrs-core --test sav_load` cubre dos
  carteles de igual dueño con colores independientes, blanco antes de 363 y
  etiquetas RAIL y ROTT asimétricas en ambos lados de 367. Se contrastan
  etiquetas reales al volver a guardar el SAV de control con 16.0.
  El escritor conserva la versión 358 y el alcance del cambio de carteles
  se limita a la importación y el modelo.
- #623 y #624. `python3 scripts/aircraft_range_oracle.py` comprueba la propiedad
  0x1F (0 y 513) y la propiedad siguiente. Coteja ocho tramos con la opción
  activada o desactivada, incluidos 10, 11 y dos diagonales. El comando de
  copia valida la ruta antes de reemplazar órdenes. La inserción individual
  conserva la regla de OpenTTD.
- #629. `ship_dest_tile_distinguishes_buoys_from_missing_orders` diferencia
  el cero antiguo de una boya válida en el origen desde 364. El centinela
  0xFFFFFFFF queda sin destino.

| Área | Criterio verificado |
| --- | --- |
| Pruebas | [#611 Adaptar la traza de árboles tropicales a 16.0](https://github.com/cavazquez/openttdrs/issues/611) |
| Mapas | [#612 Generar el terreno áspero en grupos](https://github.com/cavazquez/openttdrs/issues/612) |
| Vehículos | [#613 Conservar la fiabilidad durante la carga con averías reducidas](https://github.com/cavazquez/openttdrs/issues/613) |
| Vehículos | [#614 Limitar la fiabilidad al máximo vigente del modelo](https://github.com/cavazquez/openttdrs/issues/614) |
| Economía | [#615 Aplicar el porcentaje de envejecimiento al pago de carbón](https://github.com/cavazquez/openttdrs/issues/615) |
| Partidas | [#616 Leer el color del texto de un cartel guardado](https://github.com/cavazquez/openttdrs/issues/616) |
| Partidas | [#617 Normalizar la etiqueta ferroviaria RAIL al leer partidas](https://github.com/cavazquez/openttdrs/issues/617) |
| Partidas | [#618 Normalizar la etiqueta vial ROTT al leer partidas](https://github.com/cavazquez/openttdrs/issues/618) |
| Aviones | [#623 Conservar el alcance 0x1F de un avión NewGRF](https://github.com/cavazquez/openttdrs/issues/623) |
| Aviones | [#624 Respetar la opción de desactivar el límite de alcance](https://github.com/cavazquez/openttdrs/issues/624) |
| Partidas | [#629 Distinguir una boya en (0, 0) de un vehículo sin destino al leer el SAV](https://github.com/cavazquez/openttdrs/issues/629) |

### Transporte y ventana de partidas en 16.0

Los casos de transporte se regeneran con `python3 scripts/transport_16_oracle.py`.
Compila los fragmentos del [código fijado](parity/openttd-reference.json) en
escenarios controlados. Los datos de entrada se limitan a estas geometrías.

- #621. Dos camiones a 40 y 30 con máximos de 100 y 90 sobre el eje X. En
  ocho configuraciones coinciden el bit de adelanto y los controles de cruce,
  sentido contrario y continuidad. Se mira la salida del cruce incluso cuando
  el cruce ocupa la segunda casilla examinada.
- #622. En un canal recto, el barco con el bit 5 pasa de rumbo 5 a 1 con
  rotación 1 y proa secundaria, conservando el sprite 5. El barco convencional
  empieza con rotación 5 y gira. La prueba comprueba el retorno y la bandera
  de la proa en una partida guardada.
- #625. Al construir el depósito se exigen tres niveles sobre la esquina más
  alta. Con dos niveles se conservan saldo, entrada y puente. El caso aceptado
  también conserva el vano sobre el depósito.
- #627. Con los radios predeterminados de 16.0 para paradas de autobús, dos
  estaciones alcanzan casas de la ciudad y una queda fuera. El resultado no
  depende de que hayan tenido servicio. Otra casilla de la misma estación puede
  ampliar la cobertura. La variable propia de la parada conserva el tipo vial.
- #628. `create_and_reopen_kale_directory_from_save_window_preserves_existing_sav`
  pulsa los controles de la ventana, crea y abre Kale, guarda y vuelve a cargar
  viaje.sav. Comprueba que repetir la creación deja el archivo idéntico y que
  la ventana rechaza nombres vacíos y rutas con separadores.

| Área | Criterio verificado |
| --- | --- |
| Carretera | [#621 Distinguir el sentido de salida al adelantar en un cruce](https://github.com/cavazquez/openttdrs/issues/621) |
| Barcos | [#622 Invertir un barco de dos proas sin hacerlo girar](https://github.com/cavazquez/openttdrs/issues/622) |
| Puentes | [#625 Controlar la altura al colocar un depósito ferroviario bajo un puente](https://github.com/cavazquez/openttdrs/issues/625) |
| NewGRF | [#627 Exponer la cantidad de estaciones cercanas en la variable urbana 0x43](https://github.com/cavazquez/openttdrs/issues/627) |
| Interfaz | [#628 Crear una carpeta desde la ventana de guardado](https://github.com/cavazquez/openttdrs/issues/628) |

### Inversión de trenes y reloj de simulación en 16.0

La traza se genera con `python3 scripts/train_reversal_16.py --binary /ruta/a/openttd`
tras aplicar `patches/openttd-16.0-train/passes.patch` mediante
`git apply --unidiff-zero` a la referencia 16.0 y recompilarla. Las partidas
derivan del SAV v362 con un extremo recto y una señal de reserva de sentido único.
El registro guarda paso, avance, velocidad, fracción, ID y sentido del frente,
las tuplas de ID, x, y y orientación de cada unidad y las reservas del mapa.

- #619. Al invertir con vagón en cola, los centros 739 y 747 pasan a 747 y 739.
  La reserva sigue en (46, 37), vía X. El primer paso anula el avance y el
  segundo termina en 1. La comparación de nueve ticks incluye la salida de la
  señal ya ocupada. No habilita entrar a contramano desde otra casilla.
- #620. Con dos motores el frente pasa de la unidad 2 a la 28. Los centros
  permanecen en 739, 747 y 755, con orientación 1 y sentido de marcha 5.
  En el tick 9 las tres unidades se desplazan un píxel hacia
  la derecha. La inversión manual doble recupera el sentido inicial. Esta
  prueba cubre vía recta y no certifica persistencia ni todas las geometrías.

Las pruebas `train_passes_` comparan el estado inicial, ambos pasos de inversión
y cada fin de tick en modo normal y con perfilado. Una tercera prueba usa la
partida sin editar y coteja los 500 ticks contra 16.0, incluidas las reservas
del andén. Se conserva la traza histórica de 15.3. El primer cambio se da en
el tick 146 del recorrido, cuando el avance pasa de 13 a 1.

#633. La prueba del reloj con el mismo SAV, centro y zoom a 640 × 480 registra
tres series de 60 segundos por motor con cada límite, tras cinco segundos de
calentamiento. La diferencia máxima de ticks es 0,045 % y no hay saltos.
En la serie sin carga de compilación, los dos motores cumplieron el objetivo de dibujo. Las iteraciones
de dibujo y las actualizaciones de X11 se documentan por separado en
[la comparación de jugabilidad](parity/jugabilidad-16.md#reloj-en-partida-real).

| Área | Criterio verificado |
| --- | --- |
| Trenes | [#619 Comprobar el primer paso después de invertir al final de vía](https://github.com/cavazquez/openttdrs/issues/619) |
| Trenes | [#620 Invertir sin intercambiar posiciones cuando hay motor en la cola](https://github.com/cavazquez/openttdrs/issues/620) |
| Simulación | [#633 Mantener el ritmo de la partida a velocidad normal cuando baja el refresco](https://github.com/cavazquez/openttdrs/issues/633) |

### Pausa visible en la partida pequeña

La [serie de F1](parity/jugabilidad-16.md#pausa-en-la-partida-pequeña)
cubre 20 entradas por motor y dos controles negativos. La diferencia del
percentil 95 fue de 13,63 ms. La [prueba con toda la flota](#pausa-con-la-flota-de-kale-en-160) corresponde a #646.

| Área | Criterio verificado |
| --- | --- |
| Medición | [#631 Medir de la pulsación F1 al primer cuadro que indica pausa](https://github.com/cavazquez/openttdrs/issues/631) |

### Catenaria de tranvía en rampa de puente

En la partida derivada del tren de tres unidades, la cabecera vial en
(31, 34) tiene carretera y tranvía, altura 1 y dirección SW. OpenGFX 8.0
reemplaza los sprites de respaldo mediante Action5 con longitud y posición
extendidas. La traza del port exige el suelo, la rampa, el overlay, el cable
trasero y el delantero en ese orden. El último inicia un grupo separado.
La sustitución de la rampa por una capa con profundidad independiente ocultaba
un píxel de poste en el primer nivel alejado.

Se aisló la capa en ambos programas apagando sólo el cable de la rampa. Una
tercera captura usa una partida sin tranvía. La prueba exige coincidencia de
cada píxel visible, su posición y color, y de los recortes junto a la calzada.
También exige que la traza del control vial carezca de los dos cables y del
overlay. Las diferencias fuera de la capa no se usan como prueba de paridad.

| Modo | Píxeles de cable desde 4× hasta 0,125× | Faltantes | Sobrantes | Otro color |
| --- | --- | --- | --- | --- |
| [8bpp-simple](parity/traces/tram-ramp-8.json) | 2464, 616, 154, 64, 17, 1 | 0 | 0 | 0 |
| [32bpp-optimized](parity/traces/tram-ramp-32.json) | 2464, 616, 154, 67, 24, 10 | 0 | 0 | 0 |

Para reproducir, aplicar `patches/openttd-16.0-tram/ramp.patch` con
`git apply --unidiff-zero` a 16.0 y compilar OpenTTD con SDL y OpenGFX 8.0.
Ejecutar para cada modo con Xvfb, Pillow y NumPy.

```sh
xvfb-run -a -s "-screen 0 640x480x24 -noreset -nolisten tcp" python3 scripts/compare_tram_ramp_16.py --native /ruta/a/openttd --client target/release/openttdrs-client --blitter 8bpp-simple --out /tmp/rampa8
xvfb-run -a -s "-screen 0 640x480x24 -noreset -nolisten tcp" python3 scripts/compare_tram_ramp_16.py --native /ruta/a/openttd --client target/release/openttdrs-client --blitter 32bpp-optimized --out /tmp/rampa32
```

El centro directo y el muestreo de ambos modos pertenecen a la captura
diagnóstica. La prueba se limita a esa rampa del juego base. No cubre todas
las orientaciones ni las combinaciones de dos redes eléctricas personalizadas.

| Área | Criterio verificado |
| --- | --- |
| Puentes | [#626 Verificar la catenaria de tranvía en una rampa de puente](https://github.com/cavazquez/openttdrs/issues/626) |

### Arrastre, flechas y zoom sobre el terreno en 16.0

Las [series de cámara](parity/jugabilidad-16.md#cámara-sobre-terreno-en-pausa) registran entradas reales y respuesta visible en los seis zooms. El arrastre conserva sus 160 px y las 100 idas y vueltas sobre la ladera coinciden al píxel. Al soltar la flecha, el error del recorrido residual queda dentro de un píxel en las veinte pruebas.

| Área | Criterio verificado |
| --- | --- |
| Cámara | [#634 Igualar la distancia de arrastre con el botón derecho](https://github.com/cavazquez/openttdrs/issues/634) |
| Cámara | [#635 Detener la cámara al soltar una flecha](https://github.com/cavazquez/openttdrs/issues/635) |
| Cámara | [#636 Conservar el punto del mapa bajo el cursor al cambiar un nivel de zoom](https://github.com/cavazquez/openttdrs/issues/636) |

### Construcción y andenes en 16.0

Las [mediciones de Sonwood](parity/jugabilidad-16.md#construcción-y-andenes-en-sonwood)
verifican las doce casillas, un único cambio de saldo, la cancelación y los
clics sobre un tren y dos extremos del andén. Se conservan las diferencias
de precio, de ventanas secundarias y de latencia.

| Área | Criterio verificado |
| --- | --- |
| Construcción | [#639 Hacer que la vista previa del autorraíl siga al cursor](https://github.com/cavazquez/openttdrs/issues/639) |
| Construcción | [#640 Mostrar la vía recién construida al soltar el ratón](https://github.com/cavazquez/openttdrs/issues/640) |
| Construcción | [#641 Cancelar un trazado con Escape sin construir al soltar](https://github.com/cavazquez/openttdrs/issues/641) |
| Selección | [#642 Poder elegir un tren detenido sobre un andén con un clic](https://github.com/cavazquez/openttdrs/issues/642) |
| Órdenes | [#643 Aceptar cualquier casilla del andén al dar una orden Ir a](https://github.com/cavazquez/openttdrs/issues/643) |

### Flota y guardado en Kale

La [lista y el guardado en marcha](parity/jugabilidad-16.md#lista-y-guardado-en-marcha)
se midieron con 3.293 vehículos. Cada selección abrió el tren 1 entre 151
cabeceras y se reabrieron los seis archivos creados durante el arrastre.
La [prueba de vagones](parity/vagones-kale-16.md) contrasta las direcciones
y las casillas contra el SAV de origen y sigue la curva del tren 138.

| Área | Criterio verificado |
| --- | --- |
| Interfaz | [#644 Abrir la lista de trenes sin bloquear la partida de Kale](https://github.com/cavazquez/openttdrs/issues/644) |
| Partidas | [#647 Conservar la respuesta de la cámara mientras se guarda un SAV](https://github.com/cavazquez/openttdrs/issues/647) |

### Pausa con la flota de Kale en 16.0

En los [20 intentos con F1](parity/jugabilidad-16.md#pausa-con-toda-la-flota), cada pulsación detuvo el reloj una vez y la cámara siguió respondiendo.

| Área | Criterio verificado |
| --- | --- |
| Controles | [#646 Pausar una flota grande con una sola pulsación de F1](https://github.com/cavazquez/openttdrs/issues/646) |

### Seguimiento y control en Kale

Las [series de seguimiento](parity/jugabilidad-16.md#seguimiento-y-control-en-kale),
[ventana](parity/jugabilidad-16.md#ventana-del-tren-en-movimiento) y
[arrastre por la estación](parity/jugabilidad-16.md#arrastre-por-la-estación)
registran posiciones, tiempos y pausas con la flota de la partida completa.

| Área | Criterio verificado |
| --- | --- |
| Flota | [#632 Evitar tirones de cámara al cruzar una estación con toda la flota de Kale](https://github.com/cavazquez/openttdrs/issues/632) |
| Seguimiento | [#637 Seguir al tren con doble clic en Centrar](https://github.com/cavazquez/openttdrs/issues/637) |
| Seguimiento | [#638 Devolver el control al jugador al arrastrar durante el seguimiento](https://github.com/cavazquez/openttdrs/issues/638) |
| Interfaz | [#645 Arrastrar la ventana de un vehículo sin que se despegue del cursor](https://github.com/cavazquez/openttdrs/issues/645) |

### Registro técnico de los padres retirados

El siguiente texto conserva avances de #328/#329 anteriores al cambio de
dirección. Sus contratos generales siguen sin certificarse; esos issues están
retirados de la planificación, no completados por esta reorganización.

El tramo de identidad básica de #328 ya está implementado: `VEHS.common`
conserva y reemite compañía propietaria, nombre personalizado y el
`EngineID` nativo, incluso cuando el motor no existe en el catálogo Rust.
También conserva fiabilidad, decaimiento, contadores de avería y beneficios
anuales de `VEHS.common`, evitando reiniciar el estado operativo al cargar.
La edad, vida útil, última revisión, subtipo de carga y cuenta atrás de
envejecimiento también viajan en el round-trip y se vuelven a aplicar al reloj
del estado. Las semillas aleatorias de `NewGRF`, los triggers pendientes y la
última estación visitada (`random_bits`, `waiting_triggers` y
`last_station_visited`) también se conservan con sus tipos/sentinelas nativos.
La carga vehicular y de estación por paquetes físicos (`CAPA`) ya se reemite
con sus referencias `STNN`/`VEHS`, edades, origen, siguiente salto, feeder y
vector recorrido. `VEHS.common` también conserva la última estación de carga,
su tick, año calendario de compra, cuenta atrás de carga/descarga, valor
contable, el contador legacy `cargo_paid_for` y el arreglo nativo
`cargo.action_counts` (transferir/entregar/conservar/cargar). Esto no cierra el issue:
la orden activa ya conserva sus campos crudos (`type`, `flags`, `dest`, refit y
horario) y los contadores diarios (`day_counter`, `tick_counter`,
`running_ticks`). El estado común también conserva el contador de movimiento de
32 bits, `economy_age`, la fecha de servicio protegida para callbacks NewGRF,
el enlace `next_shared` de la cadena de órdenes y las ventanas de salida
`depot_unbunching_*`/`round_trip_time`; la hidratación mantiene esos valores en
el modelo Rust sin convertirlos en defaults. También se preservan los campos
comunes `unitnumber`, `dest_tile`, `spritenum`, `acceleration` y `refit_cap`;
el destino operativo puede volver a proyectarse sobre la orden al importarlo.
En barcos, el subregistro
`SlVehicleShip` ya conserva los bits crudos de `state`, su `rotation`, el vector
`path` de `Trackdir` y la proyección de `TrackBits` usada por el controlador;
todavía faltan la semántica YAPF/wormhole completa y otros estados de navegación.
En carretera, `SlVehicleRoadVeh` conserva además `gv_flags`
y las dos formas nativas del caché `path` (`trackdir`/`tile`), aunque la
reconstrucción de rutas y la conducción completa siguen siendo best-effort. En
aeronaves, `crashed_counter`, `number_consecutive_turns`, `turn_counter` y
`flags` también se conservan en el subregistro FTA. Siguen pendientes el
path/tcache y la geometría completa de tren y barco, además del runtime FTA.

Desde 2026-09-05 el escritor común de tablas también fusiona cambios de campos
con schema y tamaño codificado idénticos sobre el cuerpo SAV importado, siempre
que las filas y sus índices permanezcan iguales. Esto conserva columnas futuras
y huecos en `STNN`, `CITY`, `INDY`, `ORDL`, `VEHS`, `CAPA`, `PATS`, `ECMY`,
`CAPY`, `GRPS`, `ERNW`, `NGRF`, `DATE` y `PLYR`; incluye strings, listas y
structs/campos anidados cuando no cambian su forma codificada; desde #426
también reencuadra scalars y listas escalares dentro de un struct de cantidad
estable, conservando subcampos desconocidos del SAV importado. El escritor
entrega el snapshot semántico a cada tabla reconstruida por esa fusión, de modo
que un campo compatible de un schema legacy puede cambiar sin insertar campos
modernos intactos; las regresiones directas cubren `PLYR` y `CITY`. El corte
[#371](parity/sav-rename-371.md) permite además renombrar strings raíz con otra
longitud sin perder columnas ajenas. [#372](parity/sav-vector-372.md) extiende
ese merge a listas raíz escalares: `CITY.psa_list` se contrastó en un SAV
nativo, conserva los demás bytes `CITY` y OpenTTD dedicado vuelve a guardar el
`PSAC` añadido. [#373](parity/sav-struct-373.md) extiende el mismo criterio a
un struct-list raíz con descriptor recursivamente idéntico: añadir un
`CITY.supplied` conserva sus campos hermanos y OpenTTD re-guarda sus 61
registros de historia cuando el contenedor declara SLV 358. El header no
distingue vector de array fijo, por lo que cada writer conserva los tamaños
nativos de sus arrays. [#374](parity/sav-indy-history-374.md) normaliza los
historiales representables de `INDY.accepted`/`produced` a 61 registros (o
cero para la historia aceptada aún nula) y los comprueba tras re-guardado
dedicado. Una lista de structs con longitud explícita puede ahora cambiar de
tamaño conservando los subcampos futuros de los elementos que permanecen; las
entradas nuevas sólo se fusionan cuando el descriptor es idéntico. Un subcampo
desconocido/incompatible sin defaults seguros para una entrada nueva, cambio de
forma, struct fijo, filas, índices o pools nativos no modelados sigue usando el
writer canónico; la agregación runtime completa de esos historiales pertenece a
#329/#330. Por eso #328/#329 continúan abiertos.

Los issues #275–#289 son entregas cerradas y no son backlog activo. #290 y
#291 también están cerrados: recuperaron CI/protección de `main` y endurecieron
la carga MAPS respectivamente. El inventario que valida este bloque está en
[`parity/active-backlog.json`](parity/active-backlog.json).

## Índice

- [Estado canónico](#estado-canónico-actual)
- [Tick](#tick-de-simulación)
- [Madurez road](#madurez-road--tick)
- [Madurez rail](#madurez-rail)
- [Mapeos](#mapeo-openttd-road)
- [Gaps](#gaps-desconocidos-road)
- [UI](#paridad-ventanas-ui)
- [Divergencias](#divergencias-encontradas)
- [Referencia / pin](#referencia-openttd-clonpin)
- [Snapshots / oráculos](#workflow-snapshot-oráculo)
- [PBS / Airport](#oráculo-pbs-externo)

---

## Tick de simulación

Fuente de verdad: [ADR 0003](adr/0003-tick-37hz-openttd.md) (`OTTD_MILLISECONDS_PER_TICK = 27`, `SIM_TICKS_PER_SECOND ≈ 37.04`). Complementa [ADR 0002](adr/0002-determinismo-tick-referencia.md). Código: `economy/time.rs`, `engine/physics.rs` (`REFERENCE_PROGRESS_STEP = 112`), cliente `simulation.rs` (`SIM_TICK_HZ`).

## Handoffs rail (cerrados)

Fases Rail 0–4 implementadas. Checklist histórico: [archive/RAIL_REVIEW_HANDOFF.md](archive/RAIL_REVIEW_HANDOFF.md), plan de debugging: [archive/rail_debugging_plan.md](archive/rail_debugging_plan.md). Principio vigente: extender `TickRecord`/`ParityEvent`, no duplicar trazas.

## Assets en `parity/`

- Manifiesto pin: [`parity/openttd-reference.json`](parity/openttd-reference.json)
- Screenshots: [`parity/screenshots/`](parity/screenshots/)
- Raster focalizado: [`parity/WORLD_SCREENSHOT_SCHEMA.md`](parity/WORLD_SCREENSHOT_SCHEMA.md)
- Trazas HTML (p. ej. PBS): archivos `parity/*.html`

## Madurez road / tick

<!-- fuente: parity/status.md -->

Fecha: 2026-07-16 · Fase 1 del sistema de paridad (trazas + runner headless +
comparador de primera divergencia + golden de tablas C++). Tick ~37 Hz y carga
gradual alineados con el código (#125); regenerar informes con
`./scripts/regenerate_parity_reports.sh`.

### Niveles de madurez

Cada subsistema se clasifica en cinco niveles acumulativos:

1. **Implementado** — existe código que cubre la funcionalidad.
2. **Probado** — tiene tests unitarios/integración propios.
3. **Validado contra OpenTTD** — hay un golden/test que compara contra tablas,
   constantes o comportamiento del código C++ de `OpenTTD/`.
4. **Visualmente parecido** — la comparación de videos/capturas no muestra
   diferencias evidentes.
5. **Realmente equivalente** — traza determinística equivalente a la de OpenTTD
   (mismo resultado tick a tick en las unidades acordadas). Se puede cerrar a
   este nivel un **escenario acotado**; ningún subsistema global alcanza aún
   esa condición.

### Tabla de estado

| Subsistema | Módulo Rust | Referencia OpenTTD | Nivel alcanzado | Evidencia | Riesgo divergencia |
|---|---|---|---|---|---|
| Aceleración carretera (`AM_ORIGINAL` / `AM_REALISTIC`) | `engine/physics.rs` (`update_road_vehicle_speed`) + `road_movement/controller.rs`; `PATS.vehicle.roadveh_acceleration_model` | `roadveh_cmd.cpp::RoadVehicle::UpdateSpeed`, `ground_vehicle.cpp::GetAcceleration` | 5 · equivalente en el fixture vial externo de 5 muestras | `mps_realistic_road_acceleration_matches_openttd_15_3_oracle`; `sav_pbs_runner`; `scripts/compare_pbs_traces.py --scope road` contra `mvp_openttd_rich.sav` | Medio fuera del fixture: fuerza de pendientes, articulados, NewGRF y tráfico complejo aún no tienen oráculo diferencial |
| Penalización de curva −25 % (AM_ORIGINAL) | `vehicle.rs` (`set_direction_with_curve_penalty`) | `roadveh_cmd.cpp:1481` (`cur_speed -= cur_speed >> 2`; también :1353 y :1426) | 3 · validado (Fase 2; el chequeo `curve_speed_penalty` del reporte quedó como regresión) | test `road_vehicle_loses_quarter_speed_on_turn`; `divergences_found.md` («no observada») | Bajo |
| Paso sub-tesela (`progress` 0–255) | `engine/physics.rs` (`progress_step_for_speed`), `vehicle` (`step`) | `vehicle_base.h:439-454` (`GetAdvanceSpeed`, `GetAdvanceDistance`) | 3 · validado (proporcional a `speed*3/4` con 192/256; `REFERENCE_PROGRESS_STEP=112`) | `tests/golden_roadveh.rs` | Bajo–medio: escala alineada a ~37 Hz |
| Tablas de trayectoria sub-tesela (render) | `road_movement.rs` (`STRAIGHT`, `CURVE_*`, `U_TURN_*`) | `src/table/roadveh_movement.h` | 3 · validado (golden compara data_0/2/3 punto a punto) | `tests/golden_roadveh.rs`, fixture `tests/fixtures/parity/roadveh_movement_golden.json` | Bajo en recta/curva; alto en bahías (`_rv_station_*` no portadas) |
| Entrada a playa de carga (bahía) | `station.rs` (`resolve_order_destination` → bahía, `is_connected_bay_road_stop`), `road_movement.rs` (`bay_station_table`, `bay_subtile`) | `roadveh_cmd.cpp:1496-1502`, `roadveh_movement.h:458-737` (`_rv_station_left_*`) y `:1087` (`_road_stop_stop_frame`) | 3 · validado (Fase 2: entra a la tesela, recorre el lazo `_rv_station_left_*` exacto, para en el stop frame y carga dentro; golden punto a punto) | `divergences_found.md` (`bay_stop_position` «no observada»); golden `bay_station_tables_match_rust_copies`; tests de `road_movement.rs` | Bajo: queda la dársena `near` sin usar (una sola dársena por bahía en la sim) |
| Carga/descarga | `sim_step/cargo_transfer.rs` + `load_unload_speed` | `economy.cpp:1609` (`LoadUnloadVehicle`) | 3 · validado (gradual por tick; regresión `instant_loading`; pagos negativos no desbordan contadores `u64`) | `divergences_found.md`, `tests/golden_roadveh.rs`, `negative_cargo_payment_does_not_wrap_income_counters` | Bajo en el fixture; medio para cargos/callbacks custom no mapeados |
| Órdenes (estación/full load/no unload/depósito/condicionales) | `vehicle.rs` (`VehicleOrder`) | `src/order_*.cpp` | 2 · probado | tests de `vehicle.rs`, `command/` | Medio |
| Pathfinding carretera | `pathfinder.rs` (A*) | `src/pathfinder/yapf` | 2 · probado (A* propio, no YAPF) | tests de `pathfinder.rs` | Medio: desempates pueden diferir |
| Giro de media vuelta en parada (`depart_turn`) | `vehicle.rs`, `road_movement.rs` (`U_TURN_*`) | `roadveh_cmd.cpp:1306-1330`, tablas 6/7/14/15 | 2 · probado | tests `road_movement.rs` | Medio |
| Interpolación visual entre ticks | `openttdrs-client/src/render/vehicles.rs` + `road_movement.rs` (`extrapolate_vehicle_pose`) | (OpenTTD no interpola; sim ~37 Hz) | 2 · probado (sprite usa pose extrapolada; traza CSV opt-in) | test `sprite_selection_uses_extrapolated_pose_not_logical_direction`; `OPENTTDRS_RENDER_TRACE` | Medio |
| Velocidad/subspeed persistidos | `vehicle.rs` (`cur_speed`, `subspeed`) | `Vehicle::cur_speed/subspeed` | 3 · validado (misma semántica de truncado a u8) | `engine` tests + golden | Bajo |
| Tick lógico | `economy/time.rs` + cliente `simulation.rs` (~37 Hz) | `timer_game_tick.h` (74 ticks/día, ~27 ms) | 3 · validado (mismas constantes; ADR 0003) | `PARIDAD.md` § tick, `divergences_found.md` (`tick_rate`) | Bajo |

### Infraestructura de paridad (Fase 1)

| Herramienta | Ruta | Estado |
|---|---|---|
| Traza por tick (JSONL) | `openttdrs-core/src/parity/` (`TickRecord`, `ParityTracer`) | Probado (`tests/parity_system.rs`) |
| Runner headless | `openttdrs-core/src/bin/parity_runner.rs` (`--scenario truck_bay|train_line|train_signal`, `--divergence-report`) | Probado |
| Comparador primera divergencia | `openttdrs-core/src/bin/parity_diff.rs` (`--vehicle`, `--subsystem`, exit code 1 si diverge) | Probado |
| Golden tablas C++ | `scripts/extract_roadveh_movement.py` + `tests/golden_roadveh.rs` | Verde |
| Traza de render | `openttdrs-client/src/render_trace.rs` (`OPENTTDRS_RENDER_TRACE=f.csv`) | Probado |

### Cómo regenerar la evidencia

```bash
## Traza del caso de los videos + reporte de divergencias conocidas
cargo run -p openttdrs-core --bin parity_runner -- \
    --scenario truck_bay --ticks 500 --out /tmp/truck_bay.jsonl \
    --divergence-report docs/parity/divergences_found.md

## Reporte ferroviario (escenario train_line, 600 ticks)
./scripts/regenerate_parity_reports.sh

## Comparar dos trazas (0 = idénticas, 1 = divergen)
cargo run -p openttdrs-core --bin parity_diff -- /tmp/a.jsonl /tmp/b.jsonl --vehicle 1

## Regenerar fixture golden desde el C++ (solo lectura de OpenTTD/)
python3 scripts/extract_roadveh_movement.py
```

### Paridad ferroviaria (Rail 0–4)

| Documento | Uso |
|-----------|-----|
| [RAIL_REVIEW_HANDOFF.md](archive/RAIL_REVIEW_HANDOFF.md) | Stub → archive; revisión post Rail 4 |
| [rail_debugging_plan.md](archive/rail_debugging_plan.md) | Stub → archive; fases 0–4 hechas |
| [rail_status.md](#madurez-rail) | Estado vivo por subsistema |
| [train_line_divergences.md](parity/train_line_divergences.md) | Reporte generado (`regenerate_parity_reports.sh`) |

## Madurez rail

<!-- fuente: parity/rail_status.md -->

Fecha: 2026-07-19 · Fases Rail 0–4 + **consist Fase 1** + física subtesela exacta. Usa los mismos niveles de
madurez que `status.md`:

1. **Implementado** — existe código que cubre la funcionalidad.
2. **Probado** — tiene tests unitarios/integración propios.
3. **Validado contra OpenTTD** — golden/test contra tablas, constantes o
   comportamiento del C++ de `OpenTTD/`.
4. **Visualmente parecido** — comparación de videos/capturas sin diferencias
   evidentes.
5. **Realmente equivalente** — traza determinística equivalente tick a tick.
   Hoy ningún subsistema ferroviario alcanza los niveles 4–5.

Modelo de tren: **consist** (`next_unit`/`prev_unit`, longitud en unidades de 8,
ocupación multi-tesela). Geometría de cola y PBS multi-unidad siguen siendo
aproximadas (Fases 2–3 del roadmap estructural).

### Infraestructura ferroviaria

| Subsistema | Módulo Rust | Referencia OpenTTD | Nivel alcanzado | Evidencia | Riesgo divergencia |
|---|---|---|---|---|---|
| Track bits (6 piezas X/Y/UPPER/LOWER/LEFT/RIGHT) | `command/transport/rail.rs` (`RAIL_TB_*`, autorail, merges, refresco de vecinos) | `rail_map.h:136-150` (`GetTrackBits`), `track_type.h:19-52` | 2 · probado (~20 tests de colocación/merge/cruces) | `command/tests/rail.rs` (`autorail_crossing_*`, `parallel_*`, `set_rail_bits_*`) | Bajo: misma semántica de bits en `m5` |
| Pendientes + fundaciones de vía | `map/rail_slope.rs` (`rail_trackbits_valid_on_slope`), `command/terraform.rs` (autoslope) | `rail_cmd.cpp` (foundations), `slope_func.h` | 3 · validado parcial (`computed_tileh_matches_openrtd_sw`) | tests de `map/rail_slope.rs` | Bajo |
| Señales — colocación y encoding | `rail_signals.rs` (`signal_placement_for_track`, `m2`/`m3`/`m3hi`) | `rail_map.h:287-526`, `signal_type.h` | 2 · probado (encoding compatible con saves OpenTTD) | tests de `rail_signals.rs` (`signal_placement_is_single_bit`, `cycle_signal_side_*`) | Medio: ENTRY/EXIT/COMBO implementados; falta validación amplia de topologías complejas |
| Señales — bloqueo | `rail_signals.rs` (`rail_block_ahead`, `train_blocked_by_signal`, `update_rail_signal_states`) + `sim_step.rs` | `signal.cpp:280-660` (`UpdateSignalsOnSegment`) | 3 · validado en escenarios acotados | tests de `rail_signals/presignal.rs`, `sim_train_waits_until_block_ahead_clears`, `signal_wait_events_emitted_with_two_trains` | Alto: políticas de reserva/espera y timing sin golden amplio contra OpenTTD |
| Reservas de camino (PBS) | `rail_pbs.rs` (TryReserve, `follow_train_reservation`, path signals, plataforma) | `pbs.cpp` (`TryReserveRailTrack`, `FollowTrainReservation`) | 5 · equivalente en fixtures PBS 15.3 acotados (2 trenes/500 ticks y consist de 3 unidades/500 ticks) | `pbs_openttd_oracle.rs`, `pbs_dual_curve_oracle.rs`, `consist_pbs_openttd_oracle.rs`, `golden_pbs.rs` | Medio fuera de esos escenarios: cruces/merge/opuestos adicionales, redes grandes y desempates YAPF aún sin golden externo |
| Estaciones rail (plataformas 1..=7, waypoints) | `command/transport/station.rs` (`place_rail_station_area`, `rail_station_layout`), `station.rs` | `station_cmd.cpp:1416-1433`, `CmdBuildRailStation` | 2 · probado (layout + flags catenaria m3 compatibles; entrada exige vía adyacente) | `place_rail_station_area_*`, `place_rail_waypoint_*`, `station_*catenary*` | Medio |
| Depósitos rail | `depot.rs` (`Has/SetDepotReservation`), `depot_leave.rs` (`CheckTrainStayInDepot` + `TryPathReserve` + `TicksToLeaveDepot`) | `rail_map.h:256-272`, `train_cmd.cpp:2354-2427`, `rail_cmd.cpp:2999-3044` | 4 · paridad PBS leave | `depot_leave::*`, `two_trains_leave_same_rail_depot_sequentially` | Medio: sin enum `Track` completo; `depot_leave_cleared` es el proxy |
| Túneles/puentes rail | `command/transport/bridge.rs` (compartido con road), `map/slope.rs` | `tunnelbridge_cmd.cpp:1959-2087` | 2 · probado | `tunnel_hides_train_matches_visibility_frame`, `train_on_wooden_bridge_is_speed_capped` | Medio: wormhole y validación externa de casos complejos siguen simplificados |
| Pathfinding rail | `pathfinder/yapf.rs` (trackdir + señales/reservas) | `pathfinder/yapf/yapf_rail.cpp`, `follow_track.hpp` | 2 · probado (+ golden rutas estáticas) | `yapf_*`, `golden_yapf.rs` | Medio: sin golden tick-a-tick vs OpenTTD; desempates difieren |
| Ocupación/anticolisión | `rail_signals.rs` (`train_blocked_by_traffic`) | (OpenTTD lo resuelve con reservas + señales) | 2 · probado (tile ocupado, frente a frente, tren parado delante) | `trains_block_head_on_without_signal` | Alto: modelo distinto al de OpenTTD (que usa PBS) |
| Railtypes / electrificación / conversión | `rail_type.rs` + `ConvertRail` + catenaria | `rail.h`, `elrail.cpp` / `elrail_data.h` | 2 · probado (Fase 5–6 + catenaria) | `convert_rail_*`, `collect_catenary_*`, `*_engine_requires_*` | Medio: wires PCP + postes PPP + estación/túnel/puente; TO_CATENARY persistente + env; tranvía = RoadType |
| Ownership por tile de vía | `m1` = compañía activa en `PlaceRail` / depósito / túnel / puente (`bridge.rs`, `rail.rs`) | `rail_map.h` (`GetTileOwner` / `MAPO`) | 2 · probado | `place_rail_and_road_write_active_company_owner_m1`, `place_rail_tunnel_and_bridge_write_active_company_owner_m1` | Bajo |
| Serialización (JSON v10, `.sav`, `.ottdmap`) | `save.rs` (migraciones de cruces), `sav/mod.rs`, `map/binary.rs` | formato de mapa OpenTTD | 2 · probado (roundtrip + carga de saves reales) | `tests/sav_load_rail_saves.rs` (`grinnway_sav_has_rail_network`) | Bajo |

### Trenes

| Subsistema | Módulo Rust | Referencia OpenTTD | Nivel alcanzado | Evidencia | Riesgo divergencia |
|---|---|---|---|---|---|
| Consist (loco + vagones, longitud) | `train_consist.rs` + campos en `vehicle.rs`; save JSON v12; import `.sav` conserva vagones | `train.h` (`Next()`, `tcache`), `train_cmd.cpp:110-254` (`ConsistChanged`) | 2 · probado | `attach_and_detach_wagon`, `consist_tile_span_grows_with_units`, `train_consist_*`, `decodes_front_vehicles_and_train_wagons` | Medio: sin insertar en medio ni golden longitud vs OpenTTD |
| Velocidad máxima por motor | `engine.rs` (`EngineDef::max_speed`, `speed_kmh` sin ÷2 para trenes) | `rail_vehicles` (engine info) | 2 · probado | tests de `engine.rs` | Bajo |
| Aceleración | `engine/physics.rs` (`AM_ORIGINAL` + `AM_REALISTIC`/`GetAcceleration`); SAV → Realistic | `train_cmd.cpp` `UpdateSpeed`, `ground_vehicle.cpp` `GetAcceleration` | 5 · equivalente (oráculo Ginzu A4) | `ginzu_realistic_accel_*`, `pbs_openttd_oracle.rs` | Bajo en llano; pendientes/maglev aún no |
| Límite de curva Realistic | `get_curve_speed_limit` + `cached_max_curve_speed` / tilt / `curve_speed_mod` | `train_cmd.cpp:312-381` (`GetCurveSpeedLimit`) | 3 · validado (función + techo) | `curve_speed_limit_*`, integración techo Realistic | Medio: dirs de vagón con lag; sin `railtype.curve_speed` |
| Frenado plataforma Realistic | `train_realistic_station_max_speed` | `train_cmd.cpp:394-415` | 2 · probado (MVP distancia en teselas) | `station_approach_max_speed_*` | Medio: sin píxeles de `GetTrainStopLocation` |
| Frenado por curva Original | `set_direction_with_curve_penalty` (`ACCEL_SLOWDOWN`); **omitido si Realistic** | `train_cmd.cpp:3147-3152`, `:3564-3568` (solo `AM_ORIGINAL`) | 3 · validado (Rail 3B) | `train_loses_speed_on_direction_change`, chequeo `train_no_curve_braking` | Bajo |
| Pendiente → velocidad | `slope_pixel_z` + `vehicle.rs::sync_train_slope_speed` (`z_pos`, progreso y cruce) | `ground_vehicle.hpp` (`UpdateInclination`), `train_cmd.cpp:3140-3152` | 2 · probado | `slope_pixel_z_combines_tile_z_and_partial`, `train_applies_z_change_while_progressing_on_inclined_tile`, climb/descend | Medio: sin bits GoingUp/Down ni paso por píxel de mapa |
| Paso sub-tesela rail | `progress` = remanente `DoUpdateSpeed`; `rail_pixel` 0..15; 2× loco/tick; umbral 192/256 | `ground_vehicle.hpp` `DoUpdateSpeed`, `vehicle_base.h` `GetAdvanceDistance`, `Train::Tick` | 5 · equivalente (oráculo 40 ticks) | `pbs_openttd_oracle.rs`, `axial_and_corner_advance_distances_*`, `pbs_fixture_first_tick_*` | Bajo en el fixture; carretera sigue en modelo 0–255 |
| Posición sub-tile / render | `(rail_pixel + progress/GetAdvanceDistance)/16` → visual 0..=255; track exacto de `anterior→actual→siguiente` | `vehicle.cpp:3359-3392` (`_vehicle_subcoord` por enterdir×track) | 4 · validado (proyección continua + empalmes) | `train_crosses_tile_boundary_without_visual_jump`, `train_render_follows_route_track_at_switch` | Parcial: segmentos de `_vehicle_subcoord` con extrapolación continua; falta comparar cada píxel y frame en recorridos completos |
| Reversa | `vehicle.rs::apply_immediate_train_turnaround` (instantánea) + comando `turn_around_vehicle` | `train_cmd.cpp` (`ReverseTrainDirection`, con chequeos y coste) | 2 · probado | `train_reverses_immediately_when_next_tile_opposite`, `turn_around_vehicle_reverses_train_heading` | Medio |
| Entrada/salida de estación | `station.rs::rail_station_stop_tile` + `resolve_order_destination` → plataforma; `vehicle_physically_at_station` en plataforma | `train_cmd.cpp:266-305` (`GetTrainStopLocation`), `station_cmd.cpp:3846-3881` (frenado sub-tile) | 3 · validado (Rail 3C) | `train_line_emits_rail_block_and_events`, `showcase_train_enters_rail_station_platform`, chequeo `train_platform_stop` | Bajo |
| Carga/descarga | `sim_step.rs` + `cargo_packet.rs` (gradual por tick, packets) | `economy.cpp:1609` (`LoadUnloadVehicle`, gradual) | 2 · probado (Fase 2; `instant_loading` cerrado) | `train_loads_freight_from_rail_station_waiting_cargo`, golden `instant_loading=false` | Medio: velocidades MVP, no tablas NewGRF |
| Entrada/salida de depósito | `depot_leave.rs` (37 ticks, bit `m5`, `try_path_reserve`, reentrada, stagger) + `refit` Hidden | `train_cmd.cpp:2354-2427`, `rail_cmd.cpp:2999-3044` | 4 · paridad leave | `train_waits_37_ticks_*`, `consist_followers_activate_*`, `same_depot_order_reenters_*` | Medio: activación por `TicksToLeaveDepot` aproximada con fractcoords/`rail_pixel` |
| Órdenes (estación/waypoint/depósito/condicionales) | `vehicle.rs` (`VehicleOrder`), waypoint solo trenes | `order_*.cpp` | 2 · probado | `train_order_through_waypoint_advances_without_full_stop` | Medio |
| Señales en movimiento / forzar paso | `sim_step.rs` (bloqueado → `cur_speed = 0`), `force_proceed` | `train_cmd.cpp:3454-3456` (señal roja: `cur_speed=0`, `progress=255`) | 2 · probado | `force_vehicle_proceed_sets_flag_on_train` | Alto (semántica de bloque simplificada) |
| Render/interpolación | `render/vehicles.rs` + `render_trace.rs`; interpola también el remanente físico entre `rail_pixel` | (no aplica: OpenTTD corre a ~33 Hz sin interpolar) | 4 · validado | `train_line_extrapolation_subtile_is_monotonic`, `train_motion_remainder_advances_between_rail_pixels`, `sprite_selection_uses_extrapolated_pose_for_train` | Bajo |

### Infraestructura de paridad ferroviaria

| Herramienta | Estado |
|---|---|
| Traza por tick para trenes | **Implementada (Fase Rail 1 + #54)** — bloque `rail` (partes, bloqueos, depósito, plataforma, `reserved_len` / `blocked_by_reservation` / `reservation_end`) + eventos `SignalWait*`, `DepotEntry/Exit`, `SignalStateChanged` |
| Escenario headless de tren | **Implementado (Fase Rail 1)** — `train_line` en `parity/scenario.rs` (depósito, L con curva, señal de bloque, 2 estaciones, órdenes A↔B) |
| Comparador con subsistemas rail | **Implementado (Fase Rail 2)** — subsistemas `rail_infrastructure`/`train_motion`/`consist_geometry`/`pathfinding`/`station_entry`/`loading`/`signaling`/`reservation`/`depot`, filtros `--tile`/`--event`, `--subtile-epsilon` (default 0.51) y `--json` |
| Golden de tablas C++ de tren | **Implementado (Fase Rail 3A)** — `extract_train_movement.py` + `train_movement_golden.json` + `golden_rail.rs` (11 tests) |
| Chequeos de divergencia rail en `parity/report.rs` | **Implementados (Rail 3B–3E)** — `train_road_acceleration`, `train_no_curve_braking`, `train_platform_stop`, `train_signal_wait`, `train_render_subtile_consistency`, `train_diagonal_subcoord_approximation` |
| Reporte `train_line_divergences.md` | **Implementado (Rail 4)** — `parity_runner --scenario train_line --divergence-report` |
| Escenarios headless | `truck_bay`, `train_line`, `train_signal`, `train_pbs`, … |
| Golden PBS / YAPF interno | **#54/#53 slices** — `train_pbs_golden.json`, `yapf_routes_golden.json` (no vs OpenTTD) |
| Oráculo PBS externo | Fixture `train_pbs_15_3.sav` + 40 ticks OpenTTD — [PBS_EXTERNAL_ORACLE.md](#oráculo-pbs-externo); cinemática + reservas alineadas (`rail_pixel` + `DoUpdateSpeed` + 2× loco) |

### Top 5 divergencias ferroviarias detectadas en la auditoría

1. ~~**Aceleración de tren usa la fórmula de carretera**~~ **Corregida (Rail 3B)** —
   `train_acceleration` + `accel·2` / freno `accel·4`.
2. ~~**Sin frenado por curva**~~ **Corregida (Rail 3B)** — `_accel_slowdown` en
   giros y reversas inmediatas.
3. ~~**El tren no entra a la plataforma**~~ **Corregida (Rail 3C)** —
   `rail_station_stop_tile` + carga con `at_platform: true`.
4. ~~**Sin consist**~~ **Mitigado (Fase 1 estructural)** — cadena
   loco+vagones, longitud cacheada, ocupación multi-tesela básica; falta
   paridad fina de geometría/PBS (Fase 3).
5. ~~**Sin PBS y salida de depósito instantánea**~~ **Superado en el corte
   cubierto** — hay PBS y espera/salida de depósito de 37 ticks. El residual
   vigente son políticas complejas de reserva/espera, costes y desempates YAPF
   y geometría fina fuera de los fixtures cubiertos.

### Cómo regenerar la evidencia

```bash
## Suite completa (tests ferroviarios + carretera)
./scripts/check.sh

## Reportes markdown de divergencias (carretera + ferrocarril)
./scripts/regenerate_parity_reports.sh
```

El reporte ferroviario queda en `docs/parity/train_line_divergences.md` (600
ticks de `train_line`). El de carretera en `docs/parity/divergences_found.md`.

### Revisión por IA avanzada (pendiente)

El plan Rail 0–4 está cerrado en código y tests, pero **debe revisarse** por
una IA avanzada con el checklist de
[`RAIL_REVIEW_HANDOFF.md`](archive/RAIL_REVIEW_HANDOFF.md) (stub → archive) antes de considerar la
paridad ferroviaria «auditada».

## Mapeo OpenTTD (road)

<!-- fuente: parity/openttd_mapping.md -->

Índice: [MAPPING.md](#). Complemento rail: [rail_openttd_mapping.md](#mapeo-openttd-rail).
Madurez: [status.md](#madurez-road--tick).

Correspondencia entre el código C++ de referencia (`OpenTTD/`, solo lectura) y
los módulos Rust, con el mecanismo de validación disponible para cada pieza.

### Movimiento de vehículos de carretera

| Concepto OpenTTD | Referencia C++ | Equivalente Rust | Validación |
|---|---|---|---|
| `RoadVehicle::UpdateSpeed` (`AM_ORIGINAL` / `AM_REALISTIC`) | `roadveh_cmd.cpp:742-748`, `ground_vehicle.cpp::GetAcceleration` | `engine/physics.rs::update_road_vehicle_speed`: `cur_speed / 2`, HP→W, masa/carga, TE=76, rozamiento/arrastre y `DoUpdateSpeed`; setting `PATS` llega al simulador | unidad MPS 15.3 + traza externa de 5 muestras (`scripts/compare_pbs_traces.py --scope road`) |
| `GroundVehicleBase::DoUpdateSpeed` (subspeed u8, tempmax) | `ground_vehicle.hpp` | `engine.rs::update_road_speed` (misma aritmética con truncado a u8) | tests `engine.rs` |
| `GetAdvanceSpeed = speed * 3 / 4` | `vehicle_base.h:439-442` | `engine.rs::progress_step_for_speed` (numerador/denominador 3/4) | golden |
| `GetAdvanceDistance` 192 diagonal / 256 cardinal | `vehicle_base.h:451-454` | `engine.rs::tile_progress_length` (`TILE_AXIAL_DISTANCE`/`TILE_CORNER_DISTANCE`) | golden |
| `frame` dentro de la tesela (índice de tabla) | `roadveh.h` (`RoadVehicle::frame`) | `Vehicle::frame` autoritativo; `progress` conserva solo el remanente de `GetAdvanceDistance` | tests `straight_tile_uses_real_road_frame` y traza `logical_road_frame` |
| Penalización de giro `cur_speed -= cur_speed >> 2` | `roadveh_cmd.cpp:1481` (también `:1353`, `:1426`) | `vehicle.rs::set_direction_with_curve_penalty` (Fase 2; bus/camión, no trenes) | test `road_vehicle_loses_quarter_speed_on_turn`; chequeo `curve_speed_penalty` como regresión |
| Tablas `_roadveh_drive_data_*` (trayectorias por tesela) | `table/roadveh_movement.h:10-1084` | `road_movement/drive_data.rs`; el controlador y el render consumen el mismo `frame` | golden compara data_0/2/3 punto a punto |
| `Direction` 0..7 (N=0 … NW=7) | `direction_type.h` | `vehicle.rs` (`DIR_N`..`DIR_NW`) | tests `vehicle.rs` |
| Lazo de retorno en parada (`RVSB_IN_ROAD_STOP`) | `roadveh_cmd.cpp:1306-1330` | estado `RVSB_IN_ROAD_STOP` sobre `_rv_station_left_*`; sin giro sintético separado | test `bay_exit_uses_same_table_without_synthetic_turn` |

### Estaciones y paradas

| Concepto OpenTTD | Referencia C++ | Equivalente Rust | Validación |
|---|---|---|---|
| Bahía (bay stop) bus/camión — el vehículo ENTRA a la tesela | `roadveh_cmd.cpp:1311-1330`, tablas `_rv_station_left_*` / `_rv_station_right_*` (`roadveh_movement.h:458-737`, punteros `:1052-1067`) | destino = tesela de bahía; estado `RVSB_IN_ROAD_STOP`, dársenas `far/near`, exclusión de boca y tablas por lado de conducción para entrada/salida | golden punto a punto; tests de llegada, asignación 2+1, salida y lado derecho |
| Frame exacto de parada en bahía | `_road_stop_stop_frame` (`roadveh_movement.h:1087-1093`, valores 11–20) + chequeo `roadveh_cmd.cpp:1496-1502` | `BayStationTable::stop` por tabla (copiado del upstream); el vehículo se detiene y carga en ese punto | golden verifica valor y que sea el vértice del lazo |
| `StationType` en `m6` (bits 3–6) | `station_map.h` | `station.rs::station_type_from_m6`, `stop_kind_from_m6` | tests `station.rs` |
| Orientación de la boca de la parada (`m5 & 3`) | `station_map.h` (`GetBayRoadStopDir`) | `command/transport/station.rs::road_stop_m5` + `road_stop_approach_tile` | tests de comandos |
| Carga/descarga gradual por tick | `economy.cpp:1609` (`LoadUnloadVehicle`) | `sim_step/cargo_transfer.rs` + `load_unload_speed` (gradual) | regresión `instant_loading` |
| Cobertura de estación (radio) | `station_cmd.cpp` (catchment) | `station.rs` (`STATION_COVERAGE_RADIUS = 4`, cuadrado) | tests `station.rs` |

### Tiempo

| Concepto OpenTTD | Referencia C++ | Equivalente Rust | Validación |
|---|---|---|---|
| 74 ticks/día, ~37 ticks/s (27 ms) | `timer/timer_game_tick.h` | `OTTD_MILLISECONDS_PER_TICK` / `SIM_TICKS_PER_SECOND` + cliente `SIM_TICK_HZ` | ADR 0003; `tick_rate` resuelto |
| `Vehicle::frame` avanza N pasos por tick según `GetAdvanceSpeed` | `roadveh_cmd.cpp` (`RoadVehController`) | `Vehicle::step` suma `progress_step` por tick (puede cruzar tesela en bucle) | tests `vehicle.rs` |

### Trazabilidad (nuevo en Fase 1)

| Pieza | Ruta |
|---|---|
| Esquema de traza (registros + eventos) | `openttdrs-core/src/parity/record.rs` |
| Tracer por diff de estado (cero hooks en la lógica) | `openttdrs-core/src/parity/tracer.rs`, único punto de enganche en `sim_step.rs` (última línea de `step`) |
| Escenario `truck_bay` | `openttdrs-core/src/parity/scenario.rs` |
| Comparador | `openttdrs-core/src/parity/diff.rs` + bin `parity_diff` |
| Divergencias conocidas | `openttdrs-core/src/parity/report.rs` → `docs/parity/divergences_found.md` |
| Traza de render por frame | `openttdrs-client/src/render_trace.rs` (`OPENTTDRS_RENDER_TRACE`) |

## Mapeo OpenTTD (rail)

<!-- fuente: parity/rail_openttd_mapping.md -->

Índice: [MAPPING.md](#). Complemento road: [openttd_mapping.md](#mapeo-openttd-road).
Madurez: [rail_status.md](#madurez-rail).

Correspondencia entre el código C++ de referencia (`OpenTTD/`, solo lectura) y
los módulos Rust ferroviarios, con el mecanismo de validación disponible para
cada pieza.

### Vías y mapa

| Concepto OpenTTD | Referencia C++ | Equivalente Rust | Validación |
|---|---|---|---|
| `TrackBits` 6 piezas (X/Y/Upper/Lower/Left/Right) en `m5[0:6]` | `track_type.h:43-52`, `rail_map.h:136-150` (`GetTrackBits`) | `command/transport/rail.rs` (`RAIL_TB_*`, mismos valores 0x01–0x20) y `map/rail_slope.rs` (`TRACK_BIT_*`) | tests de colocación (`command/tests/rail.rs`); falta golden piezas×lados |
| `RailTileType` (Normal=0, Signals=1, Depot=3) en `m5[6:2]` | `rail_map.h:23-40` | `map/types.rs` (`TileKind::Rail`/`RailDepot`; `RAIL_TILE_SIGNALS` en `rail_signals.rs`) | tests de mapeo binario (`map/mod.rs`) |
| Autorail / merges de piezas | `rail_cmd.cpp` (`CmdBuildSingleRail`) | `rail_trackbits_from_neighbors`, `merge_rail_trackbits`, `junction_merge_for_neighbor` (`command/transport/{rail,shared}.rs`) | `autorail_crossing_two_lines_yields_clean_x_y_cross` y afines |
| Fundaciones y vía en pendiente | `rail_cmd.cpp` (`CheckRailSlope`), `slope_func.h` | `map/rail_slope.rs` (`rail_trackbits_valid_on_slope`, `rail_foundation_for_trackbits`) + autoslope (`command/terraform.rs`) | `computed_tileh_matches_openrtd_sw` y tests de `rail_slope.rs` |
| `RailTypeInfo` (railtypes, `curve_speed`, electrificación, conversión) | `rail.h:26-525`, `CmdConvertRail` | `rail_type.rs` + `RailConvert`: rail/electric/monorail/maglev, compatibilidad, velocidad de curva y catenaria; NewGRF parcial | tests de `rail_type.rs`, conversión y consist |
| Ownership de tile de vía | `rail_map.h` / `tile_map.h` (`GetTileOwner` en `m1`) | `PlaceRail`, depósito, túnel y puente escriben la compañía activa en `m1` | `place_rail_and_road_write_active_company_owner_m1`, `place_rail_tunnel_and_bridge_write_active_company_owner_m1` |

### Movimiento de trenes

| Concepto OpenTTD | Referencia C++ | Equivalente Rust | Validación |
|---|---|---|---|
| `Train::UpdateSpeed` `AM_ORIGINAL` (`accel·2`, freno `accel·−4`) | `train_cmd.cpp:3080-3090` | **Paridad (Rail 3B)**: `engine.rs::accelerate_train_speed` / `decelerate_train_speed`; `vehicle.rs::update_movement_speed` rama `Train` | `kirby_acceleration_formula_matches_golden`, `train_line_divergences_are_absent_after_rail_3b` |
| `Train::UpdateAcceleration` = `Clamp(power/weight·4, 1, 255)` | `train_cmd.cpp:444-452` | **Paridad (Rail 3B)**: `engine.rs::train_acceleration` | `kirby_train_acceleration_matches_upstream` |
| Frenado por curva `_accel_slowdown` {64, 128, 64, 2} (`cur_speed -= x·cur_speed >> 8`) | `train_cmd.cpp:3147-3152` (tabla), `:3564-3568` (aplicación) | **Paridad (Rail 3B)**: `set_direction_with_curve_penalty` + `apply_immediate_train_turnaround` | `train_loses_speed_on_direction_change`, chequeo `train_no_curve_braking` |
| `GetCurveSpeedLimit` (61 / 88 / `232-(13-n)²`; solo AM_REALISTIC) | `train_cmd.cpp:312-381` | **Parcial**: `get_curve_speed_limit` + caché consist; lag de dirs en vagones | tests en `engine/physics.rs` (`curve_speed_limit_*`) |
| `GetCurrentMaxSpeed` estación (`st_max_speed`) | `train_cmd.cpp:394-415` | **MVP** en `train_realistic_station_max_speed` | `station_approach_max_speed_*` |
| `GetAdvanceSpeed = speed·3/4`, distancias 192/256 | `vehicle_base.h:439-454` | `engine.rs::progress_step_for_speed` + `tile_progress_length` (compartido con carretera) | golden `advance_constants_match_upstream` |
| Subcoordenadas por pieza `_vehicle_subcoord[enterdir][track]` | `vehicle.cpp:3359-3392` | **Evaluado (Rail 3E)**: golden 3A; render usa `train_straight_subtile` (centro); divergencia en piezas diagonales | `vehicle_subcoord_matches_rust_copy`, `train_diagonal_subcoord_approximation` |
| `TrainController` (bucle de avance del frente) | `train_cmd.cpp:3359-3656` | `Vehicle::step` + `advance_one_tile` (pasos cardinales entre teselas; curvas solo vía track bits del pathfinder) | tests de `vehicle.rs` |
| `ReverseTrainDirection` / dar la vuelta | `train_cmd.cpp` | `apply_immediate_train_turnaround` (automática) + `command/vehicles.rs::turn_around_vehicle` (manual) | `train_reverses_immediately_when_next_tile_opposite` |
| Consist: `Next()`, `ConsistChanged`, `cached_total_length` | `train.h:74-188`, `train_cmd.cpp:110-254` | `train_consist/`: cadena loco+vagones, longitud/potencia/peso cacheados, pose por unidad e import `.sav`; faltan algunas operaciones finas de composición | `train_consist::*`, `decodes_front_vehicles_and_train_wagons`, oráculo consist+PBS v2 |

### Señales y reservas

| Concepto OpenTTD | Referencia C++ | Equivalente Rust | Validación |
|---|---|---|---|
| Señales por track en `m2`/`m3`/`m3hi` (presencia, estado, tipo, variante) | `rail_map.h:287-526`, `signal_type.h` | `rail_signals.rs` (`signal_placement_for_track`, `signal_on_track_mask`, `signal_is_green`) — mismo encoding | tests de `rail_signals.rs` |
| `UpdateSignalsOnSegment` (propagación por segmento) | `signal.cpp:280-660` | `update_rail_signal_states` + estabilización de presignals por segmento; implementación acotada frente a la red completa de OpenTTD | tests de `rail_signals/presignal.rs`, `block_ahead_stops_at_next_signal`, `sim_train_waits_until_block_ahead_clears` |
| Semántica ENTRY/EXIT/COMBO (presignals) | `signal_type.h`, `signal.cpp` | ENTRY/EXIT/COMBO se evalúan y estabilizan; quedan políticas complejas de reserva/espera y validación en redes grandes | tests de `rail_signals/presignal.rs` y escenario `train_signal` |
| Señal roja detiene el tren (`cur_speed=0`, `progress=255`) | `train_cmd.cpp:3454-3456` | `sim_step.rs` (tren bloqueado → `cur_speed = 0`, no avanza) | tests de integración de `rail_signals.rs` |
| PBS: `TryReserveRailTrack`, `FollowTrainReservation`, señales `Path` | `pbs.cpp/h` | Implementación parcial en `pathfinder/yapf.rs`, reservas por track y señales path; no cubre toda la semántica/escala de OpenTTD | `pbs_openttd_oracle`, `pbs_dual_curve_oracle`, oráculo consist+PBS v2 |

### Estaciones, depósitos, túneles

| Concepto OpenTTD | Referencia C++ | Equivalente Rust | Validación |
|---|---|---|---|
| `CmdBuildRailStation` (plataformas × longitud, layout gfx) | `station_cmd.cpp:1447` | `command/transport/station.rs` (`place_rail_station_area`, `rail_station_layout`, 1..=7) | `place_rail_station_area_*` |
| Entrada del tren a plataforma + `GetTrainStopLocation` (OSL near/middle/far) | `train_cmd.cpp:266-305`, `order_type.h:97-102` | **Paridad (Rail 3C)**: `rail_station_stop_tile` (Middle por defecto); `resolve_order_destination` → plataforma | `showcase_train_enters_rail_station_platform`, `train_platform_stop` |
| Frenado y punto de parada en plataforma | `station_cmd.cpp:3846-3881`, `GetTrainStopLocation` | Implementación simplificada por distancia, longitud del consist y `OrderStopLocation`; no reproduce aún cada píxel del controlador C++ | `station::geometry` y tests `station_approach_max_speed_*` |
| Waypoints | `waypoint_cmd.cpp` | `place_rail_waypoint` (solo vía recta X/Y) + orden `Waypoint` sin parada completa | `train_order_through_waypoint_advances_without_full_stop` |
| Depósito: boca, reserva `m5` bit 4, frames leave | `rail_map.h:256-272`, `rail_cmd.cpp:2975-3044` (`TicksToLeaveDepot`) | `has/set_depot_reservation` + `ticks_to_leave_depot` + stagger de units | `depot_leave::*`, `depot_reservation_bit_roundtrips` |
| Espera en depósito (`CheckTrainStayInDepot`, ~37 ticks + PBS) | `train_cmd.cpp:2354-2427` | `tick_train_stay_in_depot` + `try_path_reserve` + reentrada/force | `train_waits_37_ticks_*`, `second_train_waits_while_depot_reserved` |
| Túnel/puente: wormhole, ocultamiento (`_tunnel_visibility_frame` {12,8,8,12}), límite de velocidad de puente | `tunnelbridge_cmd.cpp:1956-2087`, `train_cmd.cpp:427-429` | Colocación, tránsito, ocultamiento de sprite por frame y límite de velocidad por tipo; el wormhole sigue simplificado | `tunnel_hides_train_matches_visibility_frame`, `train_on_wooden_bridge_is_speed_capped` |

### Pathfinding

| Concepto OpenTTD | Referencia C++ | Equivalente Rust | Validación |
|---|---|---|---|
| YAPF rail (`CYapfRail`, reserva durante pathfind) | `pathfinder/yapf/yapf_rail.cpp:36-604` | `pathfinder/yapf.rs`: trackdir, penalizaciones y reservas parciales; desempates/costes no son todavía equivalentes en todos los mapas | `golden_yapf`, PBS externos y tests `yapf_*` |
| `CFollowTrackRail` (seguidor de vías) | `pathfinder/follow_track.hpp:27-507` | `rail_bit_for_sides`, `rail_bits_touching_side`, `rail_traversal_bits` (`pathfinder.rs:218-270`) | tests de conectividad; falta golden piezas×lados |
| Depósito solo por la boca; autoempalme local en openttdrs | `rail_cmd.cpp` (`CmdBuildTrainDepot`) + `rail_map.h` (`MakeRailDepot`; upstream no autoempalma) | `rail_depot_mouth`; `place_rail_depot_dir` agrega sólo las piezas necesarias en la tesela de salida, sin propagarlas a vecinos | `rail_depot_keeps_prebuilt_exit_junction_unchanged`, `rail_depot_connects_exit_without_touching_parallel_neighbors` |
| Estación no transitable salvo origen/destino | `yapf_rail.cpp` (penalización plataforma) | trenes no rutean a través de plataformas (`astar_rail_station_reaches_track_below_entrance`) | test citado |

### Trazabilidad (Fases Rail 1–4)

| Pieza | Estado |
|---|---|
| Bloque `rail` en `VehicleRecord` + eventos ferroviarios | **Implementado (Rail 1)** — `parity/tracer.rs`, `parity/record.rs` |
| Escenarios `train_line` / `train_signal` en `parity/scenario.rs` | **Implementados (Rail 1, 3D)** |
| Subsistemas rail en `parity_diff` | **Implementado (Rail 2)** |
| Golden `train_movement_golden.json` | **Implementado (Rail 3A)** |
| Chequeos rail en `parity/report.rs` | **Implementado (Rail 3B–3E)** → `train_line_divergences.md` vía `regenerate_parity_reports.sh` |
| Revisión independiente | **Pendiente** — ver [`RAIL_REVIEW_HANDOFF.md`](archive/RAIL_REVIEW_HANDOFF.md) (IA avanzada) |

## Gaps desconocidos (road)

El ancla se conserva por enlaces existentes; la lista vigente está aquí, no en
el inventario de Fase 1 que sigue plegado al final de la sección.

### Estado vigente

Ya existen circulación izquierda/derecha, seguimiento, adelantamiento,
colisiones de paso a nivel, paradas bahía y drive-through, semántica de parada,
límites de tramo/pendiente y reversa forzada. No deben abrirse tareas que
vuelvan a implementar esas capacidades sólo porque aparecen como ausentes en
la auditoría histórica.

**Residual activo:** equivalencia de tráfico compleja contra un oráculo externo,
costes y desempates YAPF, `AM_REALISTIC`, tablas/controlador de tranvías y
historial de ruta de articulados largos. También falta validar exhaustivamente
mapas grandes y las combinaciones de carril/parada poco frecuentes.

La evidencia de implementación vive en `road_movement/traffic.rs`,
`road_movement/overtake.rs`, `road_movement/controller.rs` y sus tests. Al
cambiar estos límites, actualizar esta síntesis y el reporte de divergencias;
no duplicarla en el roadmap ni en la guía de mapa.

<details>
<summary>Inventario histórico de Fase 1 — no es backlog vigente</summary>

<!-- fuente: parity/unknown_features.md -->

**Madurez canónica:** [status.md](#madurez-road--tick). Índice de mapeos: [MAPPING.md](#).
Rail: [rail_unknown_features.md](#gaps-desconocidos-rail).

Subsistemas y reglas del original detectados durante el análisis de paridad
(Fase 1) que hoy no tienen equivalente en la sim Rust. Priorizados por impacto
en el caso «camión entra a playa de carga» y en la paridad general de
vehículos de carretera. Muchos ítems ya están ~~tachados~~ (implementados).

### Prioridad alta (afectan el caso de los videos)

1. ~~**Penalización de velocidad en giros (−25 %)**~~ — `roadveh_cmd.cpp:1481`
   (`cur_speed -= cur_speed >> 2`, modelo AM_ORIGINAL). **IMPLEMENTADA en la
   Fase 2** (`vehicle.rs::set_direction_with_curve_penalty`, test
   `road_vehicle_loses_quarter_speed_on_turn`); el chequeo `curve_speed_penalty`
   del reporte quedó como test de regresión.
2. ~~**Entrada a la tesela de la bahía**~~ — **IMPLEMENTADA en la Fase 2**:
   `resolve_order_destination` apunta a la bahía, el pathfinder entra por la
   boca (`m3`) y el vehículo carga dentro (`bay_stop_position` «no observada»).
   Las tablas `_rv_station_left_*` y `_rv_station_right_*` están copiadas en
   `road_movement` y validadas punto a punto. El controlador usa las variantes
   `far/near` para ambos lados de conducción.
3. ~~**Frame de parada `_road_stop_stop_frame` exacto**~~ — **IMPLEMENTADO**:
   el controlador no inicia la carga al cruzar la tesela; espera el stop frame
   upstream (15–20 para las tablas left far/near) y el render usa ese mismo
   contador autoritativo.
4. **Retardo de un frame por dirección de giro** — `roadveh_cmd.cpp:1483-1487`:
   en curvas el vehículo «pierde» un frame extra por cada cambio de dirección
   (la curva corta de 8 frames pasa a 10). Afecta el timing en esquinas.
5. **Carga/descarga gradual (hecho)** — `economy.cpp:1609` (`LoadUnloadVehicle`):
   la sim ya transfiere por tick (`load_unload_speed` + packets). Queda afinar
   cantidades frente a tablas NewGRF del motor.

### Prioridad media

6. ~~**Ocupación/bloqueo de bahías (`RoadStop::Enter/Leave`)**~~ —
   **IMPLEMENTADA**: asignación `far` y luego `near`, exclusión de la boca al
   entrar/salir y espera del tercer vehículo en el acceso.
7. ~~**Adelantamiento (`overtaking`)**~~ — implementado para tráfico en recta;
   queda fidelidad exhaustiva frente a OpenTTD.
8. ~~**Colisión/seguimiento entre vehículos de carretera**~~ — implementado:
   seguimiento/frenado y casos de choque de paso a nivel. Falta oráculo externo
   exhaustivo de tráfico complejo.
9. ~~**`GetCurrentMaxSpeed` con límites por tramo**~~ — implementado para
   bahías, curvas y pendientes; quedan comprobaciones diferenciales amplias.
10. ~~**Drive-through stops**~~ — implementado con estado y frame de parada;
    quedan combinaciones poco frecuentes y equivalencia exacta.
11. ~~**`last_station_visited` / `ShouldStopAtStation`**~~ — semántica de
    parada implementada en el controlador actual; validar casos límite.

### Prioridad baja (para fases posteriores)

12. ~~**Averías (`HandleBreakdown`)** y humo/efectos asociados.~~ Implementadas;
    `vehicle_breakdowns` respeta normal/reducidas/ninguna y la UI permite ciclarlo.
13. ~~**`reverse_ctr` y giros en U forzados**~~ — reversa forzada implementada;
    quedan ajustes de fidelidad.
14. **Tranvías** (tablas `_roadveh_tram_turn_*`, `roadveh_movement.h:1095+`).
15. **Articulados** (`HasArticulatedPart`): **parcial implementado** — compra y
    autoreemplazo de trenes y vehículos road materializan trailers; el tick vial
    mueve sólo la cabeza, persiste el historial de ruta y sincroniza poses/estado
    de depósito incluso cuando la cadena cruza varias teselas; el renderer los
    dibuja como children y aplica la orientación espejo persistida al seleccionar
    la vista. Falta la cobertura diferencial de tráfico.
16. ~~**Aceleración realista (`AM_REALISTIC`)**~~ — **implementada y acreditada
    en llano** con potencia, peso, carga, TE, fricción y arrastre de
    `GroundVehicle::GetAcceleration`; `PATS` preserva el selector. Quedan
    pendiente/fuerza, articulados y oráculos de tráfico/vehículos NewGRF.
17. **Días económicos** (`TimerGameEconomy`, `vehicle.cpp:951`): procesamiento
    de vehículos escalonado por `index % DAY_TICKS` (edad, costes, fiabilidad).
18. **Pathfinder YAPF con penalizaciones** (curvas, slopes, drive-through):
    el A* propio no replica los desempates ni los costes de YAPF.

### Cómo detectar regresiones/omisiones nuevas

- Correr `parity_runner --divergence-report` tras cada cambio de la sim: las
  divergencias conocidas se re-verifican contra la traza.
- El test `golden_roadveh::known_divergences_are_confirmed_by_trace` falla si
  una divergencia documentada deja de existir (recordatorio de actualizar docs)
  o si las tablas copiadas dejan de coincidir con el C++.
- Para features de esta lista: al implementarlas, añadir el evento
  correspondiente a `parity/record.rs` y un chequeo en `parity/report.rs`.

</details>

## Gaps desconocidos (rail)

El ancla se conserva por enlaces existentes. Este es el estado vigente;
el inventario Rail 0 plegado abajo es evidencia histórica y no debe generar
trabajo nuevo sin contrastarlo con código y fixtures actuales.

### Estado vigente

ENTRY/EXIT/COMBO, PBS/TryReserve, YAPF y ocupación/posiciones por unidad del
consist están implementados y tienen fixtures puntuales. La diferencia actual
no es de ausencia: es de fidelidad y de cobertura frente a OpenTTD.

**Residual activo:** políticas complejas de reserva, elección y espera;
equivalencia demostrada en redes grandes y con múltiples trenes; costes y
desempates YAPF; geometría/píxel exacta; curvas por railtype; estaciones y
depósitos; y consist NewGRF articulado. Las matrices y oráculos externos siguen
siendo acotados, por lo que una prueba local no acredita paridad global.

Al cambiar ese estado, actualizar esta síntesis y el reporte ferroviario. Las
guías de formato de mapa sólo deben enlazarla.

<details>
<summary>Inventario histórico Rail 0–4 — no es backlog vigente</summary>

<!-- fuente: parity/rail_unknown_features.md -->

**Madurez canónica:** [rail_status.md](#madurez-rail). Índice: [MAPPING.md](#).
Road: [unknown_features.md](#gaps-desconocidos-road).

Subsistemas y reglas del original detectados durante la auditoría de la Fase
Rail 0. Priorizados por impacto en movimiento y estaciones. Muchos ítems ya
están ~~tachados~~ (implementados).

Supuesto histórico (Rail 0): tren puntual. **Fase 1 estructural** añadió consist
(`next_unit` / longitud / ocupación multi-tesela). Varios ítems abajo ya están
parcialmente resueltos; se mantienen tachados o anotados.

### Prioridad alta (afectan movimiento y estaciones)

1. ~~**Aceleración de tren `AM_ORIGINAL`**~~ — **Resuelto (Rail 3B)**.
   `engine.rs::train_acceleration` + `accelerate_train_speed` / `decelerate_train_speed`
   (Kirby: 300 HP / 47 t → `accel = 24`).
2. ~~**Frenado por curva `_accel_slowdown`**~~ — **Resuelto (Rail 3B)**.
   `set_direction_with_curve_penalty` y `apply_immediate_train_turnaround`.
3. ~~**Entrada a la plataforma + punto de parada**~~ — **Resuelto (Rail 3C)**.
   `rail_station_stop_tile` + `at_platform` en traza.
4. ~~**Carga/descarga gradual**~~ — **Resuelto (Fase 2 estructural)**:
   `cargo_packet.rs` + `load_unload_speed`; golden `instant_loading=false`.
5. ~~**Espera y frames de depósito**~~ ✅ `tick_train_stay_in_depot`
   (~37 ticks + chequeo de boca; `depot_leave_cleared`). Fractcoords de pose
   ya existían. Residual: `TicksToLeaveDepot` encadenado fino de vagones.
   → [#96](https://github.com/cavazquez/openttdrs/issues/96).

### Prioridad media

6. ~~**Consist: locomotora + vagones**~~ — **Resuelto (Fase 1 estructural)**:
   `train_consist.rs`, comandos de enganche, save v12, import `.sav` con
   vagones. Pendiente fino: articulados / dual-headed (ítem 17).
7. ~~**Reservas de camino (PBS)**~~ — **MVP (Fase 3 + #54)**:
   `rail_pbs.rs` + `follow_train_reservation` + traza/golden interno
   `train_pbs_golden.json`. Pendiente: golden tick-a-tick vs OpenTTD (ítem 11).
8. ~~**Semántica de presignals ENTRY/EXIT/COMBO**~~ — superado: se evalúan y
   estabilizan por segmento. El residual es paridad de políticas complejas de
   reserva/espera y topologías grandes; Path/PBS: ver ítem 7.
9. ~~**Túneles/puentes en tránsito**~~ ✅ Ocultamiento
   (`tunnel_hides_train_at_progress` + `vehicle_hidden_in_tunnel` / cliente) y
   tope de puente (`bridge_max_speed_for_tile` en `update_movement_speed`).
10. **Subcoordenadas por pieza `_vehicle_subcoord`** —
    `vehicle.cpp:3359-3392`: posición (x, y) y dirección exactas al entrar a
    cada track. La sim usa eje central en rectas (`train_straight_subtile`);
    **evaluado en Rail 3E** (`rail_render_evaluation.md`): alineado en X/Y,
    divergencia cosmética documentada en piezas diagonales puras.
    → no abrir issue salvo que se priorice estética diagonal.
11. ~~**Pathfinder YAPF con penalizaciones y reserva**~~ — **MVP (Fase 3 + #53 slice)**:
    `pathfinder/yapf.rs` + golden estático `yapf_routes_golden.json`.
    Golden tick-a-tick interno: `train_pbs_tick_golden.json` (`golden_pbs_tick`).
    Residual: captura binaria vs OpenTTD; caché de segmentos.
    → [#97](https://github.com/cavazquez/openttdrs/issues/97).
12. ~~**Reversa con coste/chequeos**~~ ✅ `TurnAroundVehicle` pone
    `cur_speed=0`, limpia PBS, reintenta reserva y news `PbsStuck` si aplica.
    → [#98](https://github.com/cavazquez/openttdrs/issues/98).

### Prioridad baja (dependen de decisiones estructurales o son cosméticas)

13. ~~**Railtypes** (normal/eléctrico + residual #99)~~ ✅ MVP Fase 5–6 +
    `ACCEL_SLOWDOWN` por railtype; pendientes tipadas mono/maglev. Nieve plana
    1037/1038 sin asset tipado (queda clásica).
    → [#99](https://github.com/cavazquez/openttdrs/issues/99).
14. ~~**Ownership por tile de vía**~~ ✅ `m1` = compañía activa en
    `PlaceRail` / depósito / túnel / puente.
15. ~~**AM_REALISTIC + `GetCurveSpeedLimit`**~~ — **Parcial (2026-07-19)**:
    `GetAcceleration` llano + oráculo PBS `train_pbs_15_3`; `GetCurveSpeedLimit`
    (61 / 88 / `232-(13-n)²`, tilt +20 %, `curve_speed_mod`) + techo en
    `train_do_update_speed`; en Realistic no se aplica `_accel_slowdown`.
    Residual: `RailTypeInfo::curve_speed`; geometría de consist (dirs por
    vagón) aún aproximada con lag de dirección.
16. ~~**Frenado anticipado en plataforma (AM_REALISTIC)**~~ — **MVP**:
    `st_max_speed` (`25·distance_to_go`, techo 120) al estar en plataforma
    con destino en la misma. Residual: `GetTrainStopLocation` exacto
    (ahead/length/stop_at en píxeles).
17. ~~**Multi-head / dual-headed**~~ ✅ Spawn de cabina trasera +
    `other_multiheaded_part` + potencia½ por cabina (vanilla). Residual:
    articulados NewGRF / Action0 `0x13`.
    → [#100](https://github.com/cavazquez/openttdrs/issues/100).
18. ~~**Pendientes que afectan velocidad (`z_up`/`z_down` de
    `_accel_slowdown`)**~~ ✅ `affect_speed_by_z_change` + `sync_train_slope_speed`
    con Z en píxeles (`slope_pixel_z` ≈ `GetSlopePixelZ`) al avanzar progreso o
    cruzar tesela.
19. ~~**Vagones en depósito / compra / refit**~~ ✅ Comandos + UI compra/refit
    + botón «Desenganchar». Residual: insertar en medio del consist.
    → [#101](https://github.com/cavazquez/openttdrs/issues/101).
20. ~~**Choques (`CheckTrainCollision`)**~~ ✅ MVP (`train_collision.rs`); averías ya parciales.

### Issues de seguimiento (jul 2026)

| Ítem | Issue | Notas |
|------|-------|--------|
| 5 | [#96](https://github.com/cavazquez/openttdrs/issues/96) | ✅ Espera ~37 ticks (+ residual `TicksToLeaveDepot`) |
| 11 (+7 residual) | [#97](https://github.com/cavazquez/openttdrs/issues/97) | ✅ Golden tick interno; residual vs OpenTTD |
| 12 | [#98](https://github.com/cavazquez/openttdrs/issues/98) | ✅ Reversa + PBS/news |
| 13 residual | [#99](https://github.com/cavazquez/openttdrs/issues/99) | ✅ Curvas + pendientes tipadas |
| 17 | [#100](https://github.com/cavazquez/openttdrs/issues/100) | ✅ Dual-headed vanilla |
| 19 | [#101](https://github.com/cavazquez/openttdrs/issues/101) | ✅ Compra/refit + desenganchar UI |

### Cómo detectar regresiones/omisiones nuevas

- Al implementar cualquier ítem: añadir el evento correspondiente a
  `parity/record.rs` y un chequeo en `parity/report.rs` (patrón de
  `curve_speed_penalty`/`bay_stop_position` de carretera: primero divergencia
  CONFIRMADA medida en la traza, después test de regresión).
- Los ítems 1–3 tienen hoy tests que **fijan el comportamiento divergente**
  (`train_keeps_speed_on_direction_change`,
  `showcase_train_stays_on_rail_not_station_platform`): al corregirlos hay que
  invertir esos tests, como se hizo con los de bahía en la Fase 2.
- Plan de fases (archivo): [`rail_debugging_plan.md`](archive/rail_debugging_plan.md);
  estado vivo en [`rail_status.md`](#madurez-rail).
- Tras Rail 4, auditar según
  [`RAIL_REVIEW_HANDOFF.md`](archive/RAIL_REVIEW_HANDOFF.md) (stub → archive) antes de
  abrir la siguiente oleada ferroviaria.

</details>

## Evaluación render rail

<!-- fuente: parity/rail_render_evaluation.md -->

Fecha: 2026-07-04 · Complementa `rail_status.md` y
[`rail_debugging_plan.md`](archive/rail_debugging_plan.md) (stub → archive).

### Objetivo

Comparar posición lógica (traza `train_line` / `parity_runner`) con lo que dibuja
el cliente (`OPENTTDRS_RENDER_TRACE`), medir saltos de interpolación y documentar
gaps frente a `_vehicle_subcoord` y `_tunnel_visibility_frame`.

### Hallazgos

| Aspecto | Traza lógica (`parity`) | Render (`vehicle_subtile` + cliente) | Estado |
|---|---|---|---|
| Sub-tesela en JSONL | `rail.parts[0].subtile_x/y` | Misma función `vehicle_subtile` a `tick_alpha=0` | **Alineado** — chequeo `train_render_subtile_consistency` |
| Interpolación entre ticks | Sim ~37 Hz; render extrapola | `extrapolate_vehicle_pose` usa `rail_pixel` + remanente físico + `tick_alpha` | **Continua incluso entre píxeles** (`train_motion_remainder_advances_between_rail_pixels`) |
| Sprite del tren | `dir` lógico | Capa según pose extrapolada | **Alineado** — `sprite_selection_uses_extrapolated_pose_for_train` |
| CSV de render | — | Columnas `logical_subtile_*` / `extrap_subtile_*` añadidas | **Listo** para diff manual vs JSONL |
| Track por pieza | Golden 3A (`vehicle_subcoord_matches_rust_copy`) | Reconstruye el track de la ruta y recorre los segmentos nativos de `_vehicle_subcoord` | **Alineado topológicamente** en empalmes; extrapolación continua y cobertura de recorridos completos pendiente |
| Ocultamiento en túnel | Constante `{12,8,8,12}` portada | `vehicle_hidden_in_tunnel` aplica el umbral al render | **Implementado** — `tunnel_hides_train_matches_visibility_frame`; falta diff visual externo amplio |

### Cómo reproducir

```bash
## Traza lógica
cargo run -p openttdrs-core --bin parity_runner -- \
    --scenario train_line --ticks 300 --out /tmp/train_line.jsonl

## Traza de render (cliente con escenario cargado o mapa propio)
OPENTTDRS_RENDER_TRACE=/tmp/render_trace.csv cargo run -p openttdrs-client
```

Comparar `rail.parts[0].subtile_*` del JSONL (por tick) con
`logical_subtile_*` del CSV en el mismo tick (columnas `tick` + `vehicle`).

Tolerancia recomendada: `0.51` (medio píxel), igual que `parity_diff --subtile-epsilon`.

### Decisiones (Rail 3E + corrección de continuidad)

1. Usar los lados exactos del `TrackBit` elegido por la ruta. Rectas y curvas
   terminan en el mismo borde donde comienza la tesela siguiente; se elimina el
   salto de 16 px y la selección visual arbitraria de una recta en empalmes.
2. ~~**Ocultamiento por `_tunnel_visibility_frame`**~~ ✅
   `tunnel_hides_train_at_progress` / `vehicle_hidden_in_tunnel` (ítem 9 cerrado).
3. La extrapolación ferroviaria usa su escala física propia (`GetAdvanceSpeed`,
   `GetAdvanceDistance`, dos handlers por tick), separada de carretera.

### Tests de regresión

- `train_render_subtile_consistency` en `parity/report.rs`
- `train_line_divergences_are_absent_after_rail_3b` (incluye consistencia render)
- `train_line_extrapolation_subtile_is_monotonic`
- `train_crosses_tile_boundary_without_visual_jump`
- `train_render_follows_route_track_at_switch`
- `sprite_selection_uses_extrapolated_pose_for_train`
- `tunnel_hides_train_matches_visibility_frame`

## Paridad ventanas UI

<!-- fuente: parity/ui_windows_parity.md -->

Fecha: 2026-07-09 · Actualizado tras Fase 1 consist (core + UI MVP).
Compara las ventanas/paneles del cliente Bevy (`openttdrs-client/src/ui/`)
contra las ventanas reales de OpenTTD (`depot_gui.cpp`, `vehicle_gui.cpp`,
`train_gui.cpp`, `order_gui.cpp`, `timetable_gui.cpp`, `build_vehicle_gui.cpp`,
`group_gui.cpp`).

> Este documento profundiza en flota y conserva un snapshot histórico.
> El roadmap global y su baseline actualizado están en
> [ROADMAP_PARIDAD_UI_GLOBAL.md](PLANIFICACION.md#paridad-ui-global).

### Clasificación de cercanía alcanzable

Para cada feature se indica qué tan cerca podemos llegar y qué lo limita:

- **✔** — ya hay paridad funcional (la acción existe y hace lo mismo, aunque
  el layout difiera).
- **A (solo UI)** — alcanzable únicamente tocando el cliente; el comando o el
  dato ya existen en `openttdrs-core`.
- **B (comando chico)** — requiere agregar un comando o campo pequeño en la
  sim, sin cambios estructurales.
- **C (bloqueado por la sim)** — depende de una carencia estructural
  (p. ej. PBS multi-tesela fina, averías/servicio, beneficio por vehículo).
  El **consist ya existe** en core (Fase 1); lo que falta es pulido de UI.

Conclusión: comandos de flota siguen cerca; depósito/compra ya enganchan
vagones (MVP). Falta matriz horizontal con sprites por unidad y drag nativo.

### 1. Ventana de depósito

OpenTTD: `DepotWindow` (`depot_gui.cpp:261-1166`). Cliente:
`ui/toolbar/depot_panel.rs` (ventana flotante `FloatingWindowId::Depot`,
abre con clic en tile `RoadDepot`/`RailDepot`).

| Feature OpenTTD | Estado en cliente | Cercanía |
|---|---|---|
| Matriz de vehículos con sprites (`WID_D_MATRIX`, `DrawTrainImage`) | Filas de texto (8 slots): nombre, grupo, edad, carga | **A** — dibujar el sprite del vehículo en la fila es solo UI |
| 1 fila = 1 consist (loco + vagones, scroll horizontal) | 1 fila = cabeza; label `[Nu]` unidades | **A** — falta scroll horizontal con sprites por vagón |
| **Drag & drop de vagones** (`MoveRailVehicle`, formar/partir trenes, Ctrl = cadena) | Drag sprites/filas + Ctrl=`move_chain`; clic A→B también | ✔ |
| Ctrl+soltar sobre sí mismo = `ReverseTrainDirection` en depósito | Botón «Dar la vuelta» en ventana de vehículo | ✔ funcional (gesto distinto) |
| Vender arrastrando a `WID_D_SELL` / vender cadena | Zonas drop «Vender»/«Cadena» + ✕ por fila; Ctrl en drop = cadena | ✔ |
| Vender todo (`DepotMassSell`) | Botón «Vender todo» (`SellAllVehiclesAtDepot`) | ✔ |
| Comprar (`WID_D_BUILD` → `BuildVehicleWindow`) | Botón «Nuevos vehículos» → `buy_window` | ✔ |
| Clonar (`CloneVehicle`, Ctrl = compartir órdenes) | Botones «Clonar» (`CloneVehicleAtDepot`) y «Compartir órdenes» separados | ✔ (la variante Ctrl es A) |
| Parar/arrancar todos (`MassStartStop`) | Botones «Parar todos»/«Arrancar todos» (`SetDepotVehiclesRunning`) | ✔ |
| Autoreemplazo masivo (`DepotMassAutoreplace`) | Botones autoreemplazo + regla + «solo viejos» | ✔ (el cliente incluso expone más que la ventana de depósito de OpenTTD) |
| Bandera start/stop por celda | ▶/■ por fila (`ToggleVehicleRunning`) | ✔ |
| Renombrar depósito (`RenameDepot`) | No existe | **B** — falta nombre de depósito en core |
| Tooltip de carga con clic derecho | No existe | A (bajo valor) |
| Lista de vehículos del depósito (`WID_D_VEHICLE_LIST`) | Las 8 filas cumplen ese rol | ✔ parcial (sin scroll: >8 vehículos quedan ocultos → **A**) |
| Ir al tile (`WID_D_LOCATION`) | Botón «Centrar» | ✔ |

Extras del cliente sin equivalente en la ventana de OpenTTD: reordenar slots
(↑/↓), «Copiar órdenes» por fila, ciclo de grupo. No son divergencias: son
azúcar propio.

### 2. Ventana de vehículo (vista)

OpenTTD: `VehicleViewWindow` (`vehicle_gui.cpp:3007-3503`). Cliente:
`ui/vehicle_window.rs` (flotante, abre con clic en el vehículo en el mapa).

| Feature OpenTTD | Estado en cliente | Cercanía |
|---|---|---|
| Viewport siguiendo al vehículo (`WID_VV_VIEWPORT`, zoom) | Cámara render-target 280×120 (preview real del mundo) | ✔ esencial (seguir con doble clic es A) |
| Barra de estado (`GetVehicleStatusString`): velocidad + destino + «parado» + averiado + atascado | Status corto bajo viewport (#174): estados y frases localizados (#488), conserva velocidad/destino/colores | ✔ esencial |
| Start/stop (`StartStopVehicle`) | Icono ▶/■ + tooltip (`ToggleVehicleRunning`) | ✔ |
| Toolbar de iconos (vista) | Fila de iconos + tooltips (#174); Horario/Detalles/Depósito/… | ✔ chrome; sprites GUI nativos OpenTTD opcionales |
| Ir a depósito (`SendVehicleToDepot`, Ctrl = servicio) | «Depósito» (`AppendGotoNearestDepot`) | ✔ funcional; core soporta servicio por intervalo y autoenvío road, pero falta exponer el modificador/acción completa en UI |
| Refit (`ShowVehicleRefitWindow`) | `RefitWindow` lista + coste/cap.; View y Details; parcial por unidad | ✔ (#178); chrome/cargas vanilla localizados (#487); `OrderRefit` sigue **B** |
| Clonar desde la ventana | Solo desde el depósito | **A** |
| Dar la vuelta (`ReverseTrainDirection`/`TurnRoadVehicle`) | «Dar la vuelta» (`TurnAroundVehicle`, solo tren) | ✔ tren; road es **B** |
| Forzar paso (`ForceTrainProceed`) | «Forzar paso» (`ForceVehicleProceed`, solo tren) | ✔ |
| Órdenes / horario (Ctrl) | Botones «Órdenes» y «Horario» separados | ✔ |
| Detalles (`ShowVehicleDetailsWindow`) | Ventana `VehicleDetails` (#173/#175); filas por unidad + sprites | ✔ |
| Ir al destino de la orden (`WID_VV_ORDER_LOCATION`) | Botón «Ir a orden» | ✔ |
| Renombrar (`RenameVehicle`) | Campo de renombrado inline | ✔ |

### 3. Ventana de detalles del vehículo

OpenTTD: `VehicleDetailsWindow` (`vehicle_gui.cpp:2436-3006`) +
`DrawTrainDetails` (`train_gui.cpp:359-471`). Cliente: `ui/vehicle_details_window/`
(`FloatingWindowId::VehicleDetails`, #173/#175) con tabs Info/Carga/Capacidad/Totales
y **una fila por unidad** (sprite lateral + texto según tab; scroll).

| Feature OpenTTD | Estado en cliente | Cercanía |
|---|---|---|
| Edad + vida útil | Filas Details (Info) + depósito; unidades de edad localizadas (#489) | **A** |
| Beneficio este año / anterior | Resumen tab Totales, etiquetas localizadas (#489) | ✔ (campo en vehículo) |
| Peso/potencia/esfuerzo tractor (TE) | Peso/potencia por unidad y consist, `CV`/`hp` según locale (#489) | **A** para peso/potencia; TE es **B** |
| Fiabilidad + nº de averías | Fiabilidad en fila Info (`fiab.`/`rel.`); averías no | Fiabilidad ✔; averías **C** |
| Intervalo de servicio (`ChangeServiceInterval`, dropdown días/%/min) | No hay editor UI | La sim soporta intervalo en días o porcentaje, revisión y autoenvío road; falta el comando/editor por vehículo y la opción minutos |
| **Lista de vagones con 4 pestañas** (cargo/info/capacidad/totales por vagón) | Filas con sprite + datos por tab (#175), chrome y métricas localizados (#489) | ✔ |

Con tren puntual, lo máximo alcanzable hoy es una ventana de detalles de
«una unidad»: edad, peso/potencia, coste, fiabilidad, carga — todo A/B.

### 4. Ventana de órdenes

OpenTTD: `OrdersWindow` (`order_gui.cpp:499-1755`). Cliente:
`ui/toolbar/order_panel/` como **ventana flotante** (`FloatingWindowId::Orders`, #176);
copia local editable + `SetVehicleOrderList`. Se abre desde View / estación /
picker; no ocupa el borde derecho de forma permanente.

| Feature OpenTTD | Estado en cliente | Cercanía |
|---|---|---|
| Lista de órdenes con orden activa | Sí (32 slots, resaltado, marcador `>`) | ✔ |
| Insertar por clic en mapa (`GetOrderCmdFromTile`) | Sí: picker de destino + clic en mapa + `destination_window` | ✔ |
| Skip / delete / reordenar (drag) | Saltar, Borrar, ↑/↓ + drag nativo (#194) | ✔ |
| Full load (variantes any/all) | UI alterna «Carga compl.» all; core y codec `.sav` distinguen all/any/no-load | ✔ básico; falta selector completo en UI |
| Unload / **transfer** / no unload | UI expone «No descargar»; core implementa transfer con feeder share y no-load/no-unload | Falta exponer transfer/no-load y unload forzado en UI |
| **Non-stop / go via** | Core y codec implementan `OrderNonStop`; no hay control UI | Semántica parcial de estaciones intermedias; falta selector y más escenarios oracle |
| Acción de depósito en orden (always/service/halt/unbunch) | UI alterna parada; core soporta servicio si hace falta | ✔ halt/service parcial; unbunch ausente |
| **Refit en orden** (`OrderRefit`) | Refit en orden de depósito (`refit_cargo`) y botón de ciclo | ✔ para depósito; faltan variantes/selección completa por unidad |
| Condicionales (variable+comparador+valor) | Sí, limitado (carga >50 %, salto fijo) | **B** para más variables/comparadores (el core ya tiene `Conditional`) |
| **Stop location de trenes (near/middle/far)** (`MOF_STOP_LOCATION`, doble clic) | Core y codec implementan near/middle/far; sin control UI | ✔ semántica simplificada; falta selector y oráculo por píxel |
| Órdenes compartidas (lista de vehículos, stop sharing) | Crear/desvincular desde depósito; sin lista de compartidos | **A** para la lista; la mecánica ya existe |
| Ir a depósito más cercano (dropdown GOTO) | `AppendGotoNearestDepot` desde ventana vehículo | ✔ |
| Waypoints en órdenes | Sí (solo trenes, sin parada completa) | ✔ |

Extras del cliente: tiempos de espera/viaje editables inline, «Poner en
hora», vaciar lista — equivalentes a piezas de la ventana de horarios de
OpenTTD.

### 5. Ventana de horarios (timetable)

OpenTTD: `TimetableWindow` (`timetable_gui.cpp:174-863`). Cliente:
`ui/timetable_window.rs` (**sí existe**, flotante).

| Feature OpenTTD | Estado en cliente | Cercanía |
|---|---|---|
| Tiempos de espera/viaje por orden | Sí (8 filas) | ✔ |
| Autofill | Sí | ✔ |
| Reset de retraso (`SetVehicleOnTime`) | «Poner en hora» | ✔ |
| Resumen retraso/adelanto | Sí | ✔ |
| **Velocidad máxima por tramo** | No existe | **B** (campo por orden + clamp en `update_movement_speed`) |
| Fecha de inicio (`SetTimetableStart`) | Core/Command implementados; no expuesto en la ventana | **A/B**: falta control UI y validación de calendario |
| Llegada/salida esperadas por orden | No existe | **A** (derivable de los tiempos) |

### 6. Ventana de refit

OpenTTD: `RefitWindow` (`vehicle_gui.cpp:753-1358`) con selección parcial del
consist por drag. Cliente: `ui/refit_window.rs` (`FloatingWindowId::Refit`).

| Feature OpenTTD | Estado en cliente | Cercanía |
|---|---|---|
| Lista de cargas con coste/capacidad | Filas `nombre · cap. N · gratis`; coste real **B** | ✔ UI (#178) |
| Abrir desde View / Details | Botón View + «Refit» en Details | ✔ |
| Selección parcial del consist | Toggle de unidades + `unit_ids` en `RefitVehicle` | ✔ (sin drag nativo) |
| Refit como orden (`OrderRefit`) | No existe | **B** (ver §4) |

### 7. Compra de vehículos

OpenTTD: `BuildVehicleWindow` (`build_vehicle_gui.cpp:1216+`). Cliente:
`ui/buy_window.rs`.

| Feature OpenTTD | Estado en cliente | Cercanía |
|---|---|---|
| Lista con orden asc/desc y ~11 criterios | Orden por nombre/precio/velocidad/año | ✔ básico; más criterios **A** |
| Matriz con sprite por fila | Sprite + nombre/precio por fila (#179) | ✔ chrome; preview grande sigue abajo |
| Filtro por cargo / texto / motores ocultos / badges | Filtro todos/buses/camiones (solo road); rail lista loco+vagón | **A** |
| Panel de detalle (coste, peso, velocidad, potencia, **TE**, running cost, refit) | Sí salvo TE; estadísticas, unidades y placeholder localizados (#490) | ✔ (TE es **B**) |
| **Comprar vagones** (`CcBuildWagon` acopla a la loco) | Compra `ENGINE_WAGON_*` + auto-`AttachWagonToConsist` | ✔ MVP |
| Ocultar/renombrar motor (`SetVehicleVisibility`, `RenameEngine`) | No existe | **B**, bajo valor |

### 8. Lista de vehículos y grupos

OpenTTD: `VehicleListWindow` (`vehicle_gui.cpp:1923-2319`) y
`VehicleGroupWindow` (`group_gui.cpp:208-1244`). Cliente: **`VehicleList`
existe** (UI-2, `vehicle_list.rs` / `FloatingWindowId::VehicleList`) con filtro
por tipo y acciones básicas. Grupos dedicados (`VehicleGroupWindow`) siguen
parciales (ciclo de grupo en depósito + HUD).

La lista global localiza ahora título por tipo y estación, filtros, orden,
acciones, estados de circulación, edad/unidad, grupo, inicio/parada y estados
vacíos al cambiar entre español e inglés (#491). Nombres de vehículos y grupos
(incluidos NewGRF/custom), IDs, coordenadas, filtros de datos, orden,
selección, sprites y comandos no se traducen ni se mutan; el cambio de locale
invalida la caché de filas. La ventana de grupos, las acciones masivas y el
resto de catálogos upstream siguen parciales.

- Ventana de lista de flota con ordenamiento y acciones masivas
  (`MassStartStop`, enviar todos a depósito): **A/B** — los comandos masivos
  por depósito ya existen; falta la vista global y un `SendAllToDepot`.
- Ventana de grupos (crear/renombrar/borrar, drag de vehículos): **B** — el
  core ya tiene `CreateVehicleGroup`/`AssignVehicleToGroup`; faltan renombrar
  y borrar grupo.

### 9. Auditoría layout entidad (#179)

Checklist OpenTTD vs openttdrs vs acción (epic UI-Layout #172).

| Superficie | OpenTTD | openttdrs | Acción |
|---|---|---|---|
| Estación | `station_gui` viewport + iconos | `FloatingWindowId::Station` + barra Ruta/Órd./Loc… (#183/#245) | ✔ chrome flotante; viewport **A** residual |
| Industria | `industry_gui` | `FloatingWindowId::Industry` + preview RT + Loc | ✔ chrome (#179); Authority/catchment **B/C** |
| Pueblo | `town_gui` viewport + iconos | Flotante; barra Loc/Pub/Fondos | ✔ chrome (#179); Authority completa **B** |
| Compra | matriz sprites | Filas con sprite + stats | ✔ chrome (#179); TE/ocultar motor **B** |
| Lista flota | sprites + mass actions | Filas con sprite + start/stop (#182) | ✔ chrome; grupos/mass **A/B** |

Parcial/OOS: callbacks NewGRF más allá del MVP CB24/CB31 (#228), cheats, multi-instance y UI completa de servicio/averías. El core ya modela fiabilidad, averías e intervalos.

### Resumen: qué tan cerca podemos llegar

| Categoría | Ítems | Veredicto |
|---|---|---|
| Ya en paridad funcional (✔) | start/stop, vender, vender todo, clonar, autoreemplazo, comprar, órdenes básicas + condicionales + skip + reorden, waypoints, horarios con autofill, reversa/forzar paso de tren, centrar/ir a destino, renombrar vehículo | La mecánica de comandos está prácticamente completa para vehículos puntuales |
| Alcanzable solo con UI (A) | sprites en filas de depósito, scroll >8 vehículos, string de estado con destino, edad/peso/potencia en detalles, ventana de refit con lista, lista de órdenes compartidas, drag para reordenar órdenes, llegada/salida esperadas, más criterios de orden en compra, clonar desde ventana de vehículo | Un paquete de trabajo de cliente sin tocar core |
| Comando chico en core (B) | unload forzado, más condicionales, velocidad máx. por tramo de horario, renombrar depósito/grupo, TE en `EngineDef`, dar la vuelta para road | Cambios acotados; transfer, full-load variants, refit de depósito y timetable-start ya existen en core |
| Requiere ampliar la sim (C) | PBS/reservas finas, unbunch y paradas intermedias avanzadas | Consist, servicio/averías y beneficio por vehículo ya no bloquean; falta profundidad y UI |

**El techo actual**: Fase 1 desbloqueó consist en core y un MVP de UI
(compra+enganche, reorden clic A→B, render de trailers, venta de cadena).
El salto siguiente es pulido A (matriz horizontal, drag nativo, pestañas por
vagón) más Fases 2–3 de sim (packets, PBS).

### Orden recomendado si se ataca la UI

1. Paquete A de depósito + vehículo (sprites en filas, scroll, string de
   estado, detalles con edad/peso/potencia) — máxima paridad visible sin
   tocar core.
2. Exponer en UI lo ya presente en core (full-load any/no-load, transfer,
   non-stop, stop-location y timetable-start) y completar unload forzado.
3. Ventana de flota + grupos — MVP integrado: filtro, creación, asignación,
   renombrado y start/stop masivo; queda ampliar acciones masivas avanzadas.
4. Afinar stop-location y consist contra oráculos más largos; la estructura
   base de ambos ya existe.

### Tests hoy y huecos

Cubierto: labels de órdenes (`order_row_labels_depots`), modos de carga y
descarga, paradas intermedias y posición de andén, sync del panel de órdenes,
pick de destino, añadir estación a ruta, conversión km/h, drag de ventanas
flotantes, acciones de `depot_panel` (compra, vagón, clonación, venta y
start/stop), filtros/compra de `buy_window`, ciclo de vida de
`destination_window`, `timetable_window` y `vehicle_window`. La suite cliente
queda en 792 tests verdes; el siguiente hueco funcional de UI es flota/grupos.

## Inventario rutas UI

<!-- fuente: parity/ui_route_inventory.md -->

Checklist versionado de superficies de UI. Los conteos deben coincidir con
`FloatingWindowId::ALL` / `BuildMenuAction::ALL` / etc. (test
`ui_enum_inventory_counts`).

**Fecha:** 2026-07-29 · **FloatingWindowId:** 62 · **BuildMenuAction:** 77 ·
**SaveMenuAction:** 25 · **ToolbarGroup:** 8

### Ventanas flotantes (`FloatingWindowId`)

| Id | Apertura típica | Notas |
|----|-----------------|-------|
| Town | clic pueblo / menú | Chrome compacto (#179); ficha localizada (título, acciones, metas, historial, crecimiento y demanda) (#484); Aut. → Authority (#269) |
| TownAuthority | Town → Aut. | Ocho acciones 15.3 operativas (#295): coste, disponibilidad, sin fondos, ratings por compañía y `DoTownAction` |
| TownDirectory | menú Info / `UiRoute` | |
| IndustryDirectory | menú Info | |
| Industry | clic industria | Viewport RT + Loc (#179); Prod → Production (#269) |
| IndustryProduction | Industry → Prod | Stub prod_level/rate (#269); plot residual |
| StationDirectory | menú Info | |
| Station | clic estación / directorio | FloatingWindow (#245); pool 2 slots stub (#269); chrome fino #240 |
| VehicleList | menú Info / flota | |
| SubsidyList | menú Economía | |
| Depot | clic depósito | |
| BuyVehicle | depósito → comprar | |
| Vehicle | clic vehículo / depósito | Vista (`VehicleView`) |
| VehicleDetails | View → Detalles | Tabs Info/Carga/Capacidad/Totales (#173) |
| RailStationPicker | herramienta estación rail | |
| AirportPicker | herramienta aeropuerto | |
| RoadStopPicker | herramienta bus / parada camión | NewGRF RoadStops |
| ObjectPicker | Landscape → Objeto | vanilla 0/1 + NewGRF 1×1 |
| DockPicker / BuoyPicker / DepotBuildPicker | agua / depósitos | MVP #270: chrome + lifecycle tool↔picker; residual rejillas sprite 15.3 |
| RailWaypointPicker / RoadWaypointPicker | waypoints | MVP #270 |
| TreePicker / TerraformPicker / SignPicker | landscaping | MVP #270; residual opciones avanzadas |
| BridgePicker | tras tramo de puente | |
| DestinationPicker | órdenes → destino | |
| NewsHistory | barra de noticias | |
| Finances | menú Economía | Resumen financiero, infraestructura y compañías localizado (#486) |
| CompanyView | menú Economía | Stub dinero/flota (#271); Livery/ManagerFace residual |
| NewsSettings | Ajustes | |
| PathfindingSettings | Ajustes | |
| CargoDistSettings | Ajustes | Manual / Asimétrica / Simétrica |
| AiSettings | Ajustes / Finanzas «IA…» | |
| NewGrf | Ajustes | |
| SoundMusic | toolbar audio | |
| Timetable | vehículo / F4 | |
| Orders | View → Órdenes / estación (#176) | Flotante; ya no dock fijo |
| Refit | depósito | Hint, capacidades/coste y cargas vanilla localizados (#487); nombres NewGRF/custom permanecen literales |
| SharedOrders | vehículo | |
| Autoreplace | depósito / flota | |
| GraphIncome | menú Economía → Ingresos | Clase 15.3 separada (#271); títulos y hints localizados (#485) |
| GraphOperatingProfit | menú Economía → Beneficio | Título, período y hint localizados (#485) |
| GraphCompanyValue | menú Economía → Valor | Título, período y hint localizados (#485) |
| CargoPaymentRates | menú Economía | |
| DisplayOptions | Ajustes | |
| ExtraViewport | Ajustes | |
| SignList | menú Info | |
| LinkGraphLegend | menú Economía | |
| SignalPicker | herramienta señales | |
| Help | Ajustes / F1 | |
| DevConsole | Ajustes / F3 | |
| TileInspector | Ajustes / F2 | |
| CheatWindow | Ajustes / Ctrl+Alt+C | |
| GenLand | Editor → Terreno | |
| Goals | menú Economía | |
| Story | menú Mundo | |
| League | menú Economía | |
| QueryString / ErrorDialog / OnScreenKeyboard | modales (#272) | Pila modal + Enter/Esc; OSK stub; snapshots → #240 |

### Paneles no flotantes (fijos)

| Superficie | Apertura |
|------------|----------|
| SaveWindow | Guardar/Cargar |
| Minimap | HUD |
| Build toolbar groups | barra superior |

### Toolbar

- **ToolbarGroup (8):** Rail, Road, Water, Air, Economy, Landscape, Info, Settings
- **BuildMenuAction (67):** ver `BuildMenuAction::ALL` en `toolbar/mod.rs`
- **SaveMenuAction (25):** ver `SaveMenuAction::ALL`

### Mantenimiento

1. Añadir variante al enum.
2. Actualizar `ALL` y este checklist.
3. Ajustar constantes en `ui_enum_inventory_test.rs`.
4. `cargo test -p openttdrs-client --bin openttdrs-client ui_enum_inventory`.

## Entrada vehículo–estación

<!-- fuente: parity/vehicle_station_entry.md -->

Contrasta la timeline generada por `parity_runner --scenario truck_bay` con las
observaciones de los videos de referencia:

- `openttd.webm` — comportamiento esperado (OpenTTD original).
- `opentddrs.webm` — estado actual del cliente Rust + Bevy.

### Observaciones de los videos

Del video de OpenTTD (camión aproximándose a una bahía de carga):

1. **Desaceleración por curvas**: la velocidad cae 48 → 33 → 31 km/h en las dos
   curvas de 90° previas a la bahía (penalización de −25 % por giro, dos giros
   próximos). Recupera al salir de cada curva.
2. **Detención DENTRO de la bahía**: el camión entra a la tesela de la estación
   y frena en el frame de parada (tabla `_road_stop_stop_frame`, frames 11–20),
   quedando visualmente dentro de la dársena.
3. **Movimiento continuo**: sin saltos; el sprite cambia de orientación en
   sincronía con la trayectoria curva pixel a pixel.

Del video de openttdrs anterior a esta corrección:

1. La velocidad NO baja en las curvas.
2. El camión se detiene en la carretera frente a la parada (nunca entra a la
   tesela de la estación).
3. El movimiento presenta tirones y la orientación del sprite cambia tarde
   respecto a la posición dibujada en las curvas.

### Timeline del runner (traza actual, 2000 ticks)

Camión id 1, motor MPS (velocidad interna máx. 96 = 48 km/h). Ruta con dos
curvas de 90° y bahías `TruckStop` en ambos extremos.

| Tick | Evento / estado | Detalle |
|---|---|---|
| 1 | `start` | arranca desde parado (aceleración AM_ORIGINAL) |
| 91 | primer `tile_crossed` | acelerando; a máxima velocidad tarda ≈43 ticks/tesela |
| 326, 582 | `direction_changed` (curvas 90°) | **velocidad 96→72** (−25 %) y recupera acelerando |
| 820 | `tile_crossed` | cruza a la tesela de la bahía, pero todavía no carga |
| 912 | `station_entry` | alcanza el stop frame real y se detiene dentro |
| 913–917 | `loading_started` … `loading_finished` | carga gradual 0→20 y avanza la orden |
| 918–1034 | salida por `_rv_station_left_*` | recorre el lazo; `depart_turn` permanece en 0 y vuelve a la carretera |
| 1934–1939 | segunda estación | alcanza stop frame, descarga y avanza la orden |

### Qué divergencia del reporte explica cada diferencia visual

| Diferencia visual (videos) | Divergencia (`docs/parity/divergences_found.md`) | Estado |
|---|---|---|
| No frena en las curvas (48 km/h constantes vs 48→33→31) | `curve_speed_penalty` | **CORREGIDA en Fase 2**: `Vehicle::set_direction_with_curve_penalty` aplica −25 % en cada giro (ticks 90/130/238/277 de la traza: 96→72) |
| Se detiene fuera de la dársena | `bay_stop_position` | **CORREGIDA en Fase 2**: el destino es la tesela de la bahía; carga con el camión en (4,5). El render sigue las tablas exactas `_rv_station_left_*` (entrada por la boca, lazo, parada en el stop frame 11–20 y salida), validadas punto a punto por el golden |
| La pausa de carga parece un frenazo inmediato | `instant_loading` — ya gradual por tick (`load_unload_speed`) | Resuelto (regresión en reportes) |
| Tirones / velocidad visual excesiva | el render trataba `progress` físico como avance lineal 0–255 | **Resuelto**: sim y render usan `Vehicle::frame`; `progress` solo interpola hacia el frame siguiente |
| Sprite gira tarde en las curvas | selector y posición no compartían el frame autoritativo | **Resuelto**: ambos muestrean `_road_drive_data`; test `sprite_selection_uses_extrapolated_pose_not_logical_direction` |

### Cómo verificar la parte visual (render vs sim)

```bash
OPENTTDRS_RENDER_TRACE=/tmp/render_trace.csv cargo run -p openttdrs-client
```

El CSV registra por frame: pose lógica, pose extrapolada, `tick_alpha`,
`sprite_dir` y `logical_road_frame`/`extrap_road_frame`. Estas dos últimas
columnas permiten verificar que la interpolación suaviza el mismo frame que
consume la simulación a ~37 Hz.

## Divergencias train line

Reporte regenerable: [`parity/train_line_divergences.md`](parity/train_line_divergences.md) (`./scripts/regenerate_parity_reports.sh`).


## Divergencias encontradas

Reporte regenerable: [`parity/divergences_found.md`](parity/divergences_found.md) (`./scripts/regenerate_parity_reports.sh`).


## CargoDist MCF

<!-- fuente: parity/cargodist_mcf_parity.md -->

**Estado:** implementado en `openttdrs-core::linkgraph_parity`  
**MVP previo:** #49 (Manual + stub `CapacityScaled`)  
**Seguimiento:** [#102](https://github.com/cavazquez/openttdrs/issues/102) ✅ cerrado  
**LGRP MVP:** load/save del grafo observado (`sav/linkgraph.rs`) ✅ — el
scheduler determinista ya respeta la latencia de `recalc_time` y conserva los
flows anteriores hasta la marca de join vencida ([#394](parity/sav-linkgraph-recalc-time-394.md)).
`LGRJ`/`LGRS` se preservan opacamente durante un roundtrip si el grafo no
cambia; al importar se decodifican sus snapshots y `LGRS.running` rehidrata la
cola ejecutable de `JoinNext`. Al mutar o integrar el grafo se descartan porque
los jobs quedan obsoletos. Threads, pausa multiplayer, compresión/merge y el
planificador completo de `schedule` siguen OOS; ver
[`sav-linkgraph-jobs-395.md`](parity/sav-linkgraph-jobs-395.md).
**Overlay mapa:** ✅ gizmos al abrir Link Graph o con «Overlay Link Graph» en Opciones de visualización.  
**Dumps C++ byte-igual (MCF):** fixtures JSON en `tests/fixtures/linkgraph/*.json` (`OPENTTD_DUMP_LINKGRAPH=1`).  
**Dumps C++ byte-igual (LGRP wire):** `lgrp_empty.bin` / `lgrp_two_node_goods.bin` (`OPENTTD_DUMP_LGRP=1`).

### Pipeline

1. **Ingesta** (`from_game`): nodos `supply` (waiting) / `demand` (acceptance); aristas `capacity` / `usage` / `travel_time` desde `LinkGraphStats`.
2. **DemandCalculator** — Asymmetric / Symmetric reales (geografía + supply; no espejo de aristas).
3. **MCF1** — Dijkstra `DistanceAnnotation` + `FlowMapper(false)` + eliminación de ciclos.
4. **MCF2** — Dijkstra `CapacityAnnotation` + `FlowMapper(true)` + scale mensual.
5. **GetVia** — `RandomRange` sobre shares con `Randomizer` alineado a OpenTTD (`core/random_func`).

El stub BFS en `mcf.rs` queda **legado** (solo tests de regresión). El camino de juego (`GameState::rebuild_station_flows`) usa el pipeline nuevo.

### Fixtures

`crates/openttdrs-core/tests/fixtures/linkgraph/`:

| Fixture | Escenario |
|---------|-----------|
| `asymmetric_two_node` | 1-hop Asymmetric |
| `symmetric_mirror_nodes` | Symmetric Demand |
| `three_node_linear` | 2-hop |
| `three_node_cycle` | ciclo dirigido |
| `express_vs_local` | express vs local (travel_time) |

Tests: `linkgraph_parity_fixtures` (demands + flows byte-igual; golden GetVia 16 draws + checksum 10k).

#### Oráculo C++

Harness Catch2: `OpenTTD/src/tests/linkgraph_parity_fixtures.cpp`.

```bash
cd OpenTTD/build
cmake .. -GNinja -DOPTION_DEDICATED=ON -DCMAKE_BUILD_TYPE=RelWithDebInfo
ninja openttd_test
OPENTTD_DUMP_LINKGRAPH=1 ./openttd_test "[linkgraph][parity]"
## Pegar cada bloque ===DUMP name=== en
## openttdrs/crates/openttdrs-core/tests/fixtures/linkgraph/<name>.json
```

Nota de paridad: `Path::GetCapacityRatio` en OpenTTD hace `(int * 16) / uint`; con `free < 0` el cociente se promociona a unsigned y el ratio queda enorme positivo. MCF2 usa eso al sobrecargar aristas (`express_vs_local`: via express 60 / local 40).

#### Oráculo LGRP (bytes del chunk)

Harness Catch2: `OpenTTD/src/tests/lgrp_byte_fixtures.cpp` (serializa el grafo en memoria con el layout de `GetLinkGraphDesc`).

```bash
cd OpenTTD/build
OPENTTD_DUMP_LGRP=1 ./openttd_test "[linkgraph][lgrp]"
## Guardar hex → tests/fixtures/linkgraph/lgrp_*.bin
```

Asserts en `sav/linkgraph.rs` (`lgrp_*_matches_openttd_dump`). `LGRJ`/`LGRS`
mantienen passthrough byte a byte cuando no mutan y tienen regresiones de
decodificación de snapshot/orden; los jobs se reanudan en la cola determinista
de `JoinNext` al importar SAV.

### Manual

`DistributionType::Manual` sigue resolviendo `next_hop` solo desde órdenes (sin MCF).

## Referencia OpenTTD (clon/pin)

<!-- fuente: parity/OPENTTD_REFERENCE.md -->

Fuente de verdad machine-readable: [`openttd-reference.json`](parity/openttd-reference.json).

La validación de entregas, los pagos y las tablas actuales usan el commit
fijado. Las herramientas instrumentadas de mapas, trazas y ventanas siguen
usando el [manifiesto histórico de 15.3](parity/openttd-reference-15.3.json).
El script `scripts/setup_openttd_oracle_fork.sh reference/openttd-15.3-oracle`
prepara esa copia por separado. El instalador de 16.0 se detiene si hay
cambios locales para conservar cualquier instrumentación previa.

### Uso

```bash
./scripts/fetch-openttd-reference.sh
git -C reference/openttd-upstream rev-parse HEAD   # debe == commit del manifiesto
```

El script imprime tag, SHA, URL y licencia. Overrides opcionales (solo depuración):

- `OPENTTD_UPSTREAM_URL`
- `OPENTTD_UPSTREAM_COMMIT` (debe ser SHA completo de 40 hex)

### Actualizar la referencia (deliberado)

1. Elegí un tag/release o SHA estable de [OpenTTD/OpenTTD](https://github.com/OpenTTD/OpenTTD).
2. Actualizá `commit`, `tag`, `savegame_version` y `pinned_at` en `openttd-reference.json`.
3. Corré `./scripts/fetch-openttd-reference.sh` y verificá el SHA.
4. Revisá impacto en docs/parity, extractores Python y citas `archivo:línea`.
5. Abrí un PR que mencione el SHA anterior → nuevo y el motivo (API upstream, bugfix, release).

No regenerar goldens “de pasada” sin documentar el cambio de referencia.

### Oráculo / fork auxiliar

`scripts/setup_openttd_oracle_fork.sh` usa el manifiesto histórico de 15.3 hasta migrar la instrumentación.

### Licencia

OpenTTD es **GPL-2.0-only** (`license_spdx` en el manifiesto). El clon vive en `reference/openttd-upstream/` (gitignored); no se vendoriza en este repo.

## Esquema snapshot oráculo

<!-- fuente: parity/SNAPSHOT_SCHEMA.md -->

Contrato compartido por:

- **Candidato:** `cargo run -p openttdrs-core --bin snapshot_dumper`
- **Oráculo:** export C++ en OpenTTD pin (#109) vía `OPENTTDRS_SNAPSHOT_OUT` ([`patches/openttd-15.3-snapshot-export/`](../../patches/openttd-15.3-snapshot-export/))

`schema_version`: **1**

### Campos

| Campo | Tipo | Notas |
|-------|------|--------|
| `schema_version` | int | Siempre `1` |
| `producer` | string | `"openttd"` (oráculo) o `"openttdrs"` (candidato) |
| `openttd_commit` | string | SHA del manifiesto (#109); oráculo lo rellena; candidato puede ir vacío |
| `source_path` | string | Path de entrada (`.sav` / `.ottdmap`) |
| `map.width` / `map.height` | int | Dimensiones |
| `map.tile_count` | int | `width * height` |
| `map.tile_kind_counts` | object | Conteos por nombre de `TileKind` |
| `map.min_height` / `max_height` | int | Extremos de altura |
| `hashes.*_fnv1a64` | string hex 16 | FNV-1a 64-bit, orden de tiles `(y,x)` fila-mayor |
| `extras.*` | int | Solo candidato `.ottdmap`; oráculo pone `0` |
| `components.industry_components` | int | Componentes 4-conectados `Industry` |
| `components.station_components` | int | Idem `Station` (no aeropuerto) |

### Hashes (orden de bytes)

Recorrido: `for y in 0..height { for x in 0..width }`

- `height`: 1 byte `TileHeight`
- `kind`: 1 byte código (ver `snapshot_dumper` / `KindCode` C++)
- `mapt`: 1 byte `tile.type()` completo (MAPT)
- `rail_bits` (solo kind Rail=4): `m5&0x3F`, `m3`, `m4` (= m3hi ottdmap)
- `road_bits` (solo kind Road=3): `m5&0x0F`, `m8` u16 LE

Offset FNV: `0xcbf29ce484222325`, prime `0x100000001b3`.

### Comparación

```bash
python3 scripts/compare_snapshots.py oracle.json candidate.json
```

Campos hard: dimensiones + 5 hashes + 2 component counts.  
`extras` **no** se comparan (el oráculo no tiene footers ottdmap).

## Primera divergencia snapshot

<!-- fuente: parity/SNAPSHOT_FIRST_DIVERGENCE.md -->

Fixture: `tests/fixtures/stationlist-test.sav`  
Oráculo: OpenTTD **15.3** (`14ec60f248547d4d062a1160f0fc26d742319888`) + [`patches/openttd-15.3-snapshot-export/`](../../patches/openttd-15.3-snapshot-export/)  
Candidato: `parse_sav.py` → `snapshot_dumper`  
Artefacto: [`crates/openttdrs-core/tests/fixtures/parity/stationlist_openttd_oracle.json`](../../crates/openttdrs-core/tests/fixtures/parity/stationlist_openttd_oracle.json)

```bash
./scripts/export_openttd_oracle_snapshot.sh \
  tests/fixtures/stationlist-test.sav \
  crates/openttdrs-core/tests/fixtures/parity/stationlist_openttd_oracle.json
python3 scripts/parse_sav.py tests/fixtures/stationlist-test.sav /tmp/cand.ottdmap
cargo run -p openttdrs-core --bin snapshot_dumper -- /tmp/cand.ottdmap /tmp/cand.json
python3 scripts/compare_snapshots.py \
  crates/openttdrs-core/tests/fixtures/parity/stationlist_openttd_oracle.json /tmp/cand.json
```

### Estado: resuelta

Tras aplicar en `parse_sav.py` / `sav::build` la migración `SLV_ROAD_TYPES` (save &lt; 214), el comparador reporta **OK** en campos hard.

| Campo | Valor |
|-------|--------|
| `map.width` / `height` | 256 × 256 |
| `hashes.height_hash_fnv1a64` | `491f3424ae6844b5` |
| `hashes.mapt_hash_fnv1a64` | `4298ad417a195769` |
| `hashes.kind_hash_fnv1a64` | (igual tras alinear KindCode a `ottd_tile_kind`) |
| `hashes.rail_bits_hash_fnv1a64` | `d0a3931867272a40` |
| `hashes.road_bits_hash_fnv1a64` | `cc1c08d5ec5b4d7f` |
| `components.industry_components` | 73 |
| `components.station_components` | 8 |

### Causa raíz (histórica)

**`hashes.road_bits_hash_fnv1a64`** divergía porque el oráculo hashea `m8` post-`AfterLoadGame` y el candidato copiaba `MAP8` crudo (todo 0 en este save v211).

En saves &lt; 214, OpenTTD mueve el RoadType desde bits 6–7 de `m7` a `m4` (road) y `m8` bits 6–11 (tram). Sin tram: `m8 = INVALID_ROADTYPE << 6` (`0xFC0`).

### Notas

- Export MVP (#226/#267): `MAPS` `CH_TABLE` + `CITY` (≥1) + `STNN` moderno + `VEHS`/`ORDL` (tren + ROAD + **ship** + aeronaves de ala fija o helicópteros con sombra/rotor y campos FTA básicos) + `INDY` + `ECMY` + `CAPY` (incluye pagos activos de descargas graduales) + DATE/PLYR; planos RIFF. Cargamentos nuevos siguen goods×64 vacíos en STNN. Fixtures smoke `validate_sav_openttd.sh`: `mvp_openttd_load.sav`, `mvp_openttd_stations.sav`, `mvp_openttd_train.sav`, `mvp_openttd_rich.sav`, `mvp_openttd_ship.sav` (#267), `demo_openttd.sav`. Round-trip OpenTTD→openttdrs: `scripts/roundtrip_sav_openttd.sh`. Residual: tranvía, contadores/flags FTA avanzados, **GSET completo** y ejecución NewGRF completa; `PLYR` ya conserva dinero/préstamo/límite individual (incluido el centinela de límite global)/meses de bancarrota/color/nombre/presidente/`face`/`face_style`/indicador AI, `settings.*`, las 23 libreas y el historial trimestral (`cur_economy` + hasta 24 `old_economy`, incluso `delivered_cargo`) por todo el pool de compañías. Siguen pendientes flags completos y algunos consumidores de librea fuera del renderer de vehículos; el renderer de vehículos ya aplica la librea por tipo y ambos canales. `NGRF` se reconstruye desde la configuración activa (archivo, GRFID, versión y parámetros); `PATS`/`OPTS`, `ENGN` y `SRND` continúan como passthrough o subconjunto; `OBJS`/`OBID` ya usan la ruta semántica y de fusión descrita abajo.
- V1-SAV [#588](https://github.com/cavazquez/openttdrs/issues/588) acota el
  round-trip a una edición pública de `ORDL` y comprueba luego de OpenTTD 15.3
  los IDs, enlace compartido, orden relativo, destino, tipo y flags; conserva
  los SAV, hashes, SHA candidato y logs como artefactos. Ver
  [`sav-ordl-v1.md`](parity/sav-ordl-v1.md).
- El renderer aplica los canales primario y secundario de las 23 libreas por
  esquema y la herencia de librea explícita de grupos; también materializa
  2CC/crash y mapas Action5 en vehículos. La invalidación visual completa
  fuera de esa caché sigue abierta en #329.
- En SAV, `OBJS` ya se importa como pool de instancias y sus filas base se
  reconstruyen al construir o demoler objetos; `OBID` conserva los mapeos
  `(GRFID, local, sustituto)` y puede reconstruirse desde el catálogo. Un save
  sin mutaciones conserva los payloads originales para no perder columnas
  futuras. El cargador de objetos usa ahora `OBID` para conservar el
  `ObjectType` asignado cuando el `(GRFID, local ID)` coincide. El renderer
  consume además `Object::town`, fecha, color, vista y `ObjectID` para resolver
  los scopes `0x42`, `0x47`, `0x48`, `0x60`–`0x64`; siguen pendientes mappings
  faltantes, callbacks de objeto adicionales y el merge estructural de
  columnas desconocidas.

El terraform de una huella de objeto existente ya consulta CB15D (`0x15D`)
después del preflight geométrico: sólo pendientes no empinadas con el mismo
`TileMaxZ` llegan al scope Object/Town. `CALLBACK_FAILED` o cero autorizan y
un resultado booleano no nulo rechaza sin mutar; referencias OBJS ausentes y
topologías no soportadas también se rechazan de forma conservadora. La
regresión de `raise_land`/`lower_land`/`level_land` cubre la atomicidad. CB15C
ya clasifica el texto adicional del selector (local, `StringID` en `0x100`,
ausente o inválido); el catálogo Action4 genérico resuelve el rango `0xD000`
y el `StringID` de `0x40F` por idioma con fallback genérico `0x7F`, inglés y
última variante, y
el selector muestra la cadena o `Action4 ausente`. Action13 ya puede
sobrescribir una cadena genérica válida para GRFID activo, usando idioma
explícito en GRF v8+ y `0x7F` genérico en versiones anteriores. Los códigos de
control y los Action4 específicos por feature todavía no se expanden. También siguen
pendientes el writeback `7C` propio y scopes/vecinos avanzados.
- Dedicated + `-g` dispara dos `AfterLoadGame` (new-game luego load); el export usa `OPENTTDRS_SNAPSHOT_MIN_CALL=2`.
- El oráculo **no** invoca `parse_sav.py` ni `snapshot_dumper`.

## Tablas generadas

<!-- fuente: parity/GENERATED_TABLES.md -->

Inventario y verificación de reproducibilidad de `*_generated.rs`.

### Fuente de verdad

| Artefacto | Rol |
|-----------|-----|
| [`scripts/generated_tables_manifest.json`](../../scripts/generated_tables_manifest.json) | Inventario + pilots + `output_sha256` |
| [`docs/parity/openttd-reference-15.3.json`](parity/openttd-reference-15.3.json) | Pin OpenTTD (#109) |
| [`scripts/check_generated_tables.py`](../../scripts/check_generated_tables.py) | Orquestador `--check` |

### Pilots (verificados en CI)

| id | Generador | Check |
|----|-----------|-------|
| `house_population` | `gen_house_population.py` | Regenera vs `town_land.h` del pin; si no hay upstream, `output_sha256` |
| `house_draw_data` | `gen_house_draw_data.py` | Solo `output_sha256` (OpenGFX no vendorizado) |
| `vehicle_gfx_data` | `gen_vehicle_gfx_data.py` | Solo `output_sha256`; `--check` local con PNG |
| `catenary_action5_gfx` | `extract_elrail_catenary.py` | Hash + `--check` local de los 36 recortes y anclas NFO Action5 |
| `tile_atlas` | `gen_tile_atlas.py` | CI valida `output_sha256` del `.rs`; localmente `--check` también compara las páginas PNG píxel a píxel sin escribir |

Los generadores OpenGFX tienen `--check` (exit 2 si faltan assets). Tras regenerar con el set local, actualizá `output_sha256` en el manifiesto (PR de datos de render).

Los PNG fuente de OpenGFX (`assets/opengfx/tiles/`) siguen sin versionarse; el
atlas derivado (`assets/opengfx/atlas/`) sí se distribuye con el checkout y el
cliente puede reconstruir `tiles/` localmente. CI no descarga OpenGFX para los
checks de tablas que sólo verifican hashes.

### Comandos

```bash
python3 scripts/check_generated_tables.py --list
./scripts/fetch-openttd-reference.sh   # para house_population regen
python3 scripts/check_generated_tables.py --check
python3 scripts/check_generated_tables.py --check --fetch-upstream   # CI

## Regenerar (escribe)
python3 scripts/gen_house_population.py
python3 scripts/gen_house_draw_data.py
python3 scripts/gen_vehicle_gfx_data.py
python3 scripts/extract_elrail_catenary.py
python3 scripts/gen_tile_atlas.py   # también reescribe assets/opengfx/atlas/*.png
```

Tras regenerar un piloto con `check: hash`, actualizá `output_sha256`:

```bash
sha256sum crates/openttdrs-client/src/sprites/<archivo>_generated.rs
```

### Licencia

Derivados de headers OpenTTD: **GPL-2.0-only** (ver pin). Offsets/PNG OpenGFX quedan fuera del árbol git.

### Extensión

Nuevas tablas: añadir al `inventory`; con `--check` + hash estable → `pilots`.

## Workflow snapshot oráculo

<!-- fuente: SNAPSHOT_ORACLE_WORKFLOW.md -->

Hay **dos productores independientes**:

| Rol | Productor | Entrada |
|-----|-----------|---------|
| **Oráculo** | OpenTTD C++ (commit pin [#109](parity/openttd-reference-15.3.json)) | `.sav` |
| **Candidato** | `parse_sav.py` + `snapshot_dumper` (openttdrs) | `.sav` → `.ottdmap` |

Esquema: [parity/SNAPSHOT_SCHEMA.md](#esquema-snapshot-oráculo).

> **No es oráculo** el flujo antiguo que envolvía `parse_sav.py` dentro de un “fork” OpenTTD: ambos lados usaban el parser bajo prueba. Ese script quedó reemplazado.

### 1) Oráculo (OpenTTD real)

```bash
./scripts/setup_openttd_oracle_fork.sh reference/openttd-15.3-oracle
cmake -B reference/openttd-15.3-oracle/build -S reference/openttd-15.3-oracle -DOPTION_DEDICATED=ON
cmake --build reference/openttd-15.3-oracle/build -j

./scripts/export_openttd_oracle_snapshot.sh \
  crates/openttdrs-core/tests/fixtures/rail_signals_mixed.sav \
  /tmp/openttd.oracle.json
```

El JSON debe tener `"producer": "openttd"`.

### 2) Candidato (openttdrs)

```bash
python3 scripts/parse_sav.py \
  crates/openttdrs-core/tests/fixtures/rail_signals_mixed.sav \
  /tmp/candidate.ottdmap
cargo run -p openttdrs-core --bin snapshot_dumper -- \
  /tmp/candidate.ottdmap /tmp/openttdrs.candidate.json
```

### 3) Comparación

```bash
python3 scripts/compare_snapshots.py \
  /tmp/openttd.oracle.json \
  /tmp/openttdrs.candidate.json
```

La primera divergencia se imprime y el exit code es `1`.  
Mutación sintética (CI local):

```bash
python3 scripts/test_compare_snapshots_mutation.py
```

### Spike / fixtures

- Save pequeño versionado: `crates/openttdrs-core/tests/fixtures/rail_signals_mixed.sav`
- Ottdmap 2×2 (solo candidato): `m3_road_tram_2x2.ottdmap`

Sin binario OpenTTD compilado el paso 1 no corre; el resto del tooling y el parche sí están versionados.

### Trazas PBS por tick

Este workflow compara snapshots de mapa al cargar un save. Las reservas PBS son
dinámicas y usan un productor separado: [PBS_EXTERNAL_ORACLE.md](#oráculo-pbs-externo).
El parche comparte integración, pero el export PBS emite JSONL post-tick y
finaliza automáticamente tras el número de filas solicitado.

## Oráculo PBS externo

<!-- fuente: PBS_EXTERNAL_ORACLE.md -->

El golden `train_pbs_golden.json` y la traza
`train_pbs_tick_golden.json` son regresiones **internas** de openttdrs. Este
documento define el segundo productor independiente: OpenTTD 15.3, fijado en
[`parity/openttd-reference-15.3.json`](parity/openttd-reference-15.3.json).

### Contrato JSONL v1

El parche `patches/openttd-15.3-snapshot-export/` añade un exportador que se
activa con:

```bash
OPENTTDRS_PBS_TRACE_OUT=/tmp/openttd-pbs.jsonl \
OPENTTDRS_PBS_TRACE_TICKS=40 \
./reference/openttd-15.3-oracle/build/openttd -D -g partida.sav
```

La primera fila es metadata (`producer: "openttd"`). Sigue una muestra
`initial` tras cargar el save y antes de avanzar; las filas `tick` se capturan
después de `StateGameLoop`:

```json
{"kind":"initial","tick":122,"trains":[{"vehicle":17,"x":2,"y":2,"progress":51,"speed":73,"subspeed":52,"direction":1}],"rail_reservations":[{"x":3,"y":2,"track_bits":1}]}
```

Los IDs de vehículo son locales a cada motor y el comparador no los usa. El
contrato compara la colección ordenada de `(x, y, progress, speed, subspeed,
direction)` de trenes y las reservas `(x, y, track_bits)` por muestra.
`track_bits` corresponde a
`GetRailReservationTrackBits` en OpenTTD y a la reserva `m2_hi` decodificada
en openttdrs.

### Contrato JSONL v2

`schema_version: 2` añade `units[]` por cabeza de tren (recorrido `Next()`),
sin romper fixtures v1: el comparador solo exige unidades cuando el oráculo
las declara.

Cada unidad exporta `index` (0 = cabeza), tile `x`/`y`, `rail_pixel` (misma
convención que `rail_pixel_from_openttd_pos` en Rust) y `direction`. La cabeza
conserva los campos v1 de velocidad/progreso.

```json
{"kind":"initial","tick":4685,"trains":[{"vehicle":2,"x":46,"y":37,"progress":51,"speed":73,"subspeed":52,"direction":1,"units":[{"index":0,"x":46,"y":37,"rail_pixel":5,"direction":1},{"index":1,"x":47,"y":37,"rail_pixel":13,"direction":1},{"index":2,"x":47,"y":37,"rail_pixel":5,"direction":1}]}],"rail_reservations":[{"x":43,"y":37,"track_bits":1}]}
```

El mismo schema v2 declara `road_vehicles[]`: `x`, `y`, `progress`, `speed`,
`subspeed`, `direction`, `state`, `frame`, `blocked_ctr`, `overtaking`,
`overtaking_ctr`, `crashed_ctr` y `reverse_ctr`. El exportador OpenTTD incluye
además cachés físicos de diagnóstico (masa, potencia, TE, rozamiento y
arrastre); no se comparan porque explican el oráculo, no son estado portable.
Para aislar la dinámica vial sin exigir que un save con rail pase una
comparación PBS todavía divergente, usar:

```bash
python3 scripts/compare_pbs_traces.py openttd.jsonl openttdrs.jsonl --scope road
```

El fixture `mvp_openttd_rich.sav` ya fue comparado contra el binario OpenTTD
15.3 en cinco muestras (la inicial y cuatro ticks) para la sección
`road_vehicles`, en `AM_ORIGINAL`: `speed`, `subspeed`, `progress`, dirección,
`state`, `frame`, `blocked_ctr`, adelantamiento y sus contadores coinciden
tick a tick. La misma corrida todavía no tiene paridad PBS global: el primer
tick ferroviario difiere en `subspeed` (`96` nativo frente a `64` Rust) y en
reservas, por lo que #330 permanece abierta. No extrapolar la evidencia vial a
pendientes, articulados, tráfico denso, tranvías o vehículos NewGRF.

### Generación reproducible

1. Obtener e integrar OpenTTD 15.3:

   ```bash
   ./scripts/setup_openttd_oracle_fork.sh reference/openttd-15.3-oracle
   cmake -B reference/openttd-15.3-oracle/build -S reference/openttd-15.3-oracle -DOPTION_DEDICATED=ON
   cmake --build reference/openttd-15.3-oracle/build -j
   ```

2. El fixture versionado
   `crates/openttdrs-core/tests/fixtures/train_pbs_15_3.sav` fue creado desde
   **OpenTTD 15.3**. Tiene un tren, una path signal eléctrica unidireccional,
   una recta y una estación de destino. No incluye NewGRF, cruces ni más
   vehículos. Para reemplazarlo, validar primero:

   ```bash
   ./scripts/validate_sav_openttd.sh crates/openttdrs-core/tests/fixtures/train_pbs_15_3.sav
   ```

3. Exportar el oráculo y el candidato desde **el mismo save**:

   ```bash
   ./scripts/export_openttd_pbs_trace.sh \
     crates/openttdrs-core/tests/fixtures/train_pbs_15_3.sav \
     crates/openttdrs-core/tests/fixtures/parity/train_pbs_15_3_openttd.jsonl 40

   cargo run -p openttdrs-core --bin sav_pbs_runner -- \
     crates/openttdrs-core/tests/fixtures/train_pbs_15_3.sav \
     --ticks 40 --out /tmp/train_pbs_openttdrs.jsonl
   python3 scripts/compare_pbs_traces.py \
     crates/openttdrs-core/tests/fixtures/parity/train_pbs_15_3_openttd.jsonl \
     /tmp/train_pbs_openttdrs.jsonl
   ```

### Viewer de traza (tiles + reservas + señal)

Para ver por dónde pasa el tren y qué reservas PBS hay en cada muestra:

```bash
## Oráculo corto (paridad, 40 ticks)
python3 scripts/view_pbs_trace.py \
  crates/openttdrs-core/tests/fixtures/parity/train_pbs_15_3_openttd.jsonl \
  /tmp/pbs_trace.html

## Recorrido completo del mismo save (oráculo PBS, 400 ticks)
python3 scripts/view_pbs_trace.py \
  crates/openttdrs-core/tests/fixtures/parity/train_pbs_15_3_400_openttd.jsonl \
  /tmp/pbs_trace_400.html
## HTML versionado: docs/parity/train_pbs_15_3_400_trace.html
```

Abre el HTML en el navegador: scrubber de muestras, mapa del corredor,
lista de tiles visitados y anotación de señal (`--signal X,Y,label`; el
fixture `train_pbs_15_3` usa por defecto la path signal en `(46,37)`).

La traza de **400 ticks** cubre el recorrido completo (`47,37 → … → 42,37`),
la reversa en el extremo de línea, la salida de la estación y la reserva PBS
frente a la `PathOneWay` en `(46,37)`. También se conserva el oráculo corto de
40 ticks como smoke test histórico.

### Estado

El exportador, normalizador, validador y comparador están implementados y el
exportador fue compilado contra el commit OpenTTD 15.3 fijado. El fixture y sus
oráculos de 40 y 400 ticks están versionados.

**Paridad cerrada** para este escenario (un tren, path signal, `AM_REALISTIC`):
`initial` y los 400 ticks coinciden en tesela, `progress` físico, `cur_speed`,
`subspeed`, dirección y reservas PBS (`tests/pbs_openttd_oracle.rs`). El test
largo cubre además la transición de carga a salida sin perder la ruta física.

#### Fixture dual (curva + PBS + plataformas)

- Save: `crates/openttdrs-core/tests/fixtures/train_dual_pbs_curve_15_3.sav`
- Oráculo: `tests/fixtures/parity/train_dual_pbs_curve_15_3_openttd.jsonl`
- Tests: `tests/pbs_dual_curve_oracle.rs`

Contenido: 2 trenes Ginzu A4, 2 estaciones duales, path / path-oneway, curva en
`(25–26, 8)`, depósito `(24, 9)`. **Paridad cerrada** (`initial` + 500 ticks:
cinemática y reservas PBS) en `tests/pbs_dual_curve_oracle.rs`. La ventana larga
incluye la espera frente a la ruta ocupada, la elección de plataforma alternativa,
el cruce por la curva y la recuperación del head-on; no se observan divergencias
en las 501 muestras post-iniciales.

#### Fixture multi-vagón (consist + PBS, schema v2)

- Save: `crates/openttdrs-core/tests/fixtures/train_consist_2wagon_pbs_15_3.sav`
- Oráculo: `tests/fixtures/parity/train_consist_2wagon_pbs_15_3_openttd.jsonl`
- Tests: `tests/consist_pbs_openttd_oracle.rs`

Contenido: locomotora Ginzu A4 + 2 Goods Van sobre la recta PBS de
`train_pbs_15_3`, sin NewGRF. La cola ocupa otra tesela/píxel que la cabeza;
el recorrido de 500 ticks atraviesa la estación, invierte ante la señal
PathOneWay opuesta en el extremo de línea y vuelve a reservar hasta la huella
completa del consist.
Regeneración:

```bash
./scripts/gen_consist_2wagon_fixture.sh 500
```

El generador engancha vagones en AfterLoad (`OPENTTDRS_FIXTURE_ATTACH_WAGONS`)
sobre `train_pbs_15_3.sav`, guarda el `.sav` materializado y exporta el JSONL
desde ese save (sin re-enganchar).

Contrato rail (solo trenes):

- `DoUpdateSpeed` devuelve distancia (`GetAdvanceSpeed` + remanente).
- Umbral `GetAdvanceDistance` (192 axial / 256 corner); sobrante en `progress`.
- Un tick de juego = 2× `TrainLocoHandler`; 16 pasos de píxel por tesela.
- En el extremo: el intercambio de poses ocurre antes del segundo handler y
  la reserva se reconstruye desde la nueva cabeza, incluyendo la huella física
  de la cola.
- Aceleración realista al importar `.sav` (`train_acceleration_model = Realistic`).
- Render: `(rail_pixel + progress/GetAdvanceDistance) / 16` → progreso visual
  0..=255; el remanente sólo suaviza el dibujo y no adelanta la física de Z.
- Import: no teletransportar vehículos ya sobre su red aunque YAPF falle (path signal).

## Oráculo Airport FTA

<!-- fuente: AIRPORT_FTA_ORACLE.md -->

Traza JSONL de aviones normales + bloques de aeropuerto, producida por
OpenTTD 15.3 parcheado (`patches/openttd-15.3-snapshot-export/`) y comparada
con `openttdrs-core`.

### Contrato JSONL v1

```bash
OPENTTDRS_AIRPORT_FTA_TRACE_OUT=/tmp/openttd-airport-fta.jsonl \
OPENTTDRS_AIRPORT_FTA_TRACE_TICKS=80 \
./reference/openttd-15.3-oracle/build/openttd -D -g partida.sav
```

Filas: `metadata` → `initial` → N× `tick`. Cada muestra lleva `aircraft[]`
(`pos`, `previous_pos`, `state`=heading, tile/pixel, `speed`, `progress`,
`subspeed`, `direction`, `running`) y `airports[]` (`type`, `blocks`,
footprint).

### Fixture Helidepot

- Save: `crates/openttdrs-core/tests/fixtures/helidepot_fta_cycle_15_3.sav`
- Oráculo: `tests/fixtures/parity/helidepot_fta_cycle_15_3_openttd.jsonl`
- Tests: `tests/airport_fta_openttd_oracle.rs`

2× Helidepot + 1 Tricario A↔B. El `initial` y las 80 muestras dinámicas
versionadas coinciden en `pos`, `previous_pos`, `state` y `z_pos` (altura
117→126). El import conserva `x_pos/y_pos` (696/744), `progress` (195), el
rotor (32) y la caché nativa de velocidad (320); `HELI_RAISE` ejecuta las dos
actualizaciones por tick del controlador nativo y salta a la entrada 4 del
aeropuerto destino.

La evidencia extendida reconstruida con el mismo save y el exportador nativo
recompilado cubre `initial` más 300 ticks. En esa ventana coinciden los campos
FTA vivos `pos`, `previous_pos`, `state`, `targetairport`, `speed`, `progress`,
`subspeed`, `direction`, `running`, `x_pos`, `y_pos` y `z_pos` en cada muestra.
El comparador JSONL automatiza ahora también las tres coordenadas físicas; sólo
deja fuera `x`/`y`, que OpenTTD congela como campos vestigiales durante FTA. La
regresión unitaria fija la acumulación fraccional de velocidad. Esto cierra el
tramo de vuelo libre de esta fixture, no la paridad global de aeronaves:
#330/#329 mantienen pendientes otros perfiles, cinemática aire/mar,
callbacks/runtime NewGRF y redes amplias.

La verificación extendida del 2026-09-15 amplió esta misma fixture a
`initial` más 1000 ticks (`1001` muestras). El comparador coincide en todas las
muestras para `pos`, `previous_pos`, `state`, `targetairport`, `speed`,
`progress`, `subspeed`, `direction`, `running`, `x_pos`, `y_pos` y `z_pos`.
Esta ventana cubre además el recorrido por los nodos de espera previos a la
arista de aterrizaje, la reserva del helipad y el descenso `HELI_LOWER`; no
implica paridad de otros perfiles ni cierre de #330/#329. Código publicado en
`a8c312e6`.

### Regenerar

```bash
./patches/openttd-15.3-snapshot-export/integrate.sh
cmake --build reference/openttd-15.3-oracle/build -j --target openttd

./scripts/export_openttd_airport_fta_trace.sh \
  crates/openttdrs-core/tests/fixtures/helidepot_fta_cycle_15_3.sav \
  crates/openttdrs-core/tests/fixtures/parity/helidepot_fta_cycle_15_3_openttd.jsonl \
  80

cargo run -p openttdrs-core --bin sav_airport_fta_runner -- \
  crates/openttdrs-core/tests/fixtures/helidepot_fta_cycle_15_3.sav \
  --ticks 80 --out /tmp/helidepot-openttdrs.jsonl

python3 scripts/compare_airport_fta_traces.py \
  crates/openttdrs-core/tests/fixtures/parity/helidepot_fta_cycle_15_3_openttd.jsonl \
  /tmp/helidepot-openttdrs.jsonl
```

Para repetir la ventana extendida sin reemplazar el oráculo versionado de 80
ticks:

```bash
OPENTTD_BIN="$PWD/reference/openttd-15.3-oracle/build/openttd" \
OPENTTDRS_AIRPORT_FTA_TRACE_TICKS=300 \
./scripts/export_openttd_airport_fta_trace.sh \
  crates/openttdrs-core/tests/fixtures/helidepot_fta_cycle_15_3.sav \
  /tmp/helidepot-openttd-native-300.jsonl 300

cargo run -p openttdrs-core --bin sav_airport_fta_runner -- \
  crates/openttdrs-core/tests/fixtures/helidepot_fta_cycle_15_3.sav \
  --ticks 300 --out /tmp/helidepot-openttdrs-300.jsonl

python3 scripts/compare_airport_fta_traces.py \
  /tmp/helidepot-openttd-native-300.jsonl \
  /tmp/helidepot-openttdrs-300.jsonl
```

Para repetir la ventana más reciente de 1000 ticks sin reemplazar el oráculo
versionado:

```bash
OPENTTD_BIN="$PWD/reference/openttd-15.3-oracle/build/openttd" \
OPENTTDRS_AIRPORT_FTA_TRACE_TICKS=1000 \
./scripts/export_openttd_airport_fta_trace.sh \
  crates/openttdrs-core/tests/fixtures/helidepot_fta_cycle_15_3.sav \
  /tmp/helidepot-openttd-native-1000.jsonl 1000

cargo run -p openttdrs-core --bin sav_airport_fta_runner -- \
  crates/openttdrs-core/tests/fixtures/helidepot_fta_cycle_15_3.sav \
  --ticks 1000 --out /tmp/helidepot-openttdrs-1000.jsonl

python3 scripts/compare_airport_fta_traces.py \
  /tmp/helidepot-openttd-native-1000.jsonl \
  /tmp/helidepot-openttdrs-1000.jsonl
```

Actualización #326/#564-AIRPORT-ROTATION-FOUNDATION (2026-09-10, `1c5cc49a`):
la regresión cliente `rotated_newgrf_airport_layout_selects_relative_runtime_and_action5_foundation`
verifica un aeropuerto NewGRF con `airport_layout=1` y rotación E (`2`). El
renderer conserva `AirportScope 0x40`, calcula la posición directa de
`AirportTileScope 0x43` sin transponer `(x,y)`, selecciona el ground runtime,
mantiene el BUILD como parent `TILE_SEQ` y adjunta el ground al cimiento custom
Action5 `0x06` (slot 58) cuando la foundation nivelada está activa. Las 28
pruebas aeroportuarias y Clippy pasan. Esto cubre un camino representativo,
no la matriz completa de foundations/rotaciones, paletas, sonidos ni el
framebuffer; #326, #329 y #564 permanecen abiertos.

Actualización #326/#565-TRAMTYPE-SURFACE-CATENARY (2026-09-10, `fe1c5913`):
la regresión `sloped_newgrf_tram_overlay_attaches_to_its_foundation_parent`
verifica que un tramtype NewGRF conserva su superficie custom como child de la
foundation en una tesela inclinada y resuelve sus grupos Action3 de catenaria
(selector trasero `5` y frontal `4`). El compositor mantiene tres recortes
traseros y un frontal, con los parents lógicos `6070/6042` para esa máscara;
las 50 pruebas de catenaria y Clippy pasan. #565 sigue abierto por la matriz
completa de superficies/pendientes, anclas, clipping, depósitos y framebuffer.

Actualización #326/#567-CANAL-FEATURE-SPRITES (2026-09-10, `9b68c2b1`): el
renderer consume ahora las vistas `CanalFeatureDef.newgrf_views` de Action1/3
para `CF_RIVER_SLOPE` y `CF_DIKES`, respetando el offset de la vista plana
cuando `CFF_HAS_FLAT_SPRITE` está activo. La ruta se usa tanto en agua del
mundo como en `DrawWaterDepot`; cada textura conserva ancho, alto y anclas NFO
y dispone de un namespace de caché separado de Action5 `0x08 Canals`. Si la
vista no existe, el fallback sigue siendo Action5 y luego OpenGFX vanilla. La
regresión focal cubre materialización y no colisión de handles; `CF_WATERSLOPE`,
`CF_RIVER_EDGE`, callbacks/offsets restantes y la matriz de framebuffer aún
quedan pendientes, por lo que #567 y #326 permanecen abiertos.

Actualización #326/#567-RIVER-EDGES-WATER-SLOPE (2026-09-10, `d75294cc`):
`DrawWaterEdges` ya comparte la tabla de conectividad entre Canal y River. Las
vistas `CF_RIVER_EDGE` se consumen en los bloques planos y de pendiente
(`0/12/24/36/48`) y `CF_WATERSLOPE`/`CF_RIVER_SLOPE` pueden aportar el ground
plano cuando declaran `CFF_HAS_FLAT_SPRITE`; todas las texturas raw mantienen
su geometría NFO y se separan de Action5 en la caché. El mundo y
`DrawWaterDepot` emiten el ground, bordes y diques en el orden correcto, con
fallback atómico a Action5/OpenGFX. Las 55 pruebas focales de agua y Clippy
pasan. Callbacks de offset, resolución Action2 completa, las combinaciones
restantes de deposito/costa y la comparación de framebuffer siguen pendientes;
#567 y #326 permanecen abiertos.

Actualización #326/#567-SHIP-DEPOT-FEATURE-GROUND (2026-09-10, `058b5758`):
la regresión `canal_ship_depot_consumes_feature_ground_and_dike_views` ejerce
la ruta real de `DrawWaterDepot` con `CF_WATERSLOPE` y `CF_DIKES` Action1/3.
Verifica el ground plano estático, sus anclas NFO y los ocho diques custom sin
perder las capas `TILE_SEQ` del depósito; los casos de Sea, River, Action5 y
vanilla continúan cubiertos. Esto cierra la evidencia focal del depósito, no
la matriz completa de eje/parte, costa, callbacks, clipping ni framebuffer;
#567 y #326 permanecen abiertos.

Actualización #326/#567-CANAL-ACTION2-TILE-CONTEXT (2026-09-10, `a61d0975`,
`4855b8c3`): el runtime de `CanalFeatureDef` conserva los grupos Action2 y
resuelve cada vista sin hacer wrap de índices inexistentes. El renderer de
agua y de `DrawWaterDepot` alimenta ahora el contexto por tesela con altura
`0x80`, terreno provisional `0x81=0`, conectividad `0x82`, random persistido
`0x83` y los parámetros del callback `0x147`; el fingerprint de caché impide
que la primera variante resuelta se filtre a otra tesela. Las 56 pruebas
focales de agua cubren tres contratos del núcleo y dos vistas dependientes de
altura con texturas separadas; el lint estricto pasa. La importación de terreno real,
todos los scopes/variables Action2, la matriz completa de callbacks, clipping,
orden global y framebuffer siguen pendientes, por lo que #567 y #326 no se
cierran.

Actualización #326/#567-RIVER-EDGE-RUNTIME-OFFSET (2026-09-10, `bfda87fc`):
la elección de los bloques River `0/12/24/36/48` ya consulta el slot base de
`CF_RIVER_SLOPE` con el contexto de la tesela, en vez de depender sólo de la
tabla de vistas precalculada. Así un grupo Action2 runtime conserva el bloque
de bordes correspondiente aunque no tenga preview estático; si el grupo no
resuelve, se mantiene el fallback sin bordes custom. La regresión runtime-only
y las 57 pruebas focales de agua pasan junto con Clippy. El terreno `0x81`
real, callbacks restantes, combinaciones de costa/eje/parte, clipping, orden
global y framebuffer siguen pendientes; #567 y #326 permanecen abiertos.

Actualización #326/#567-CANAL-TERRAIN-CONTEXT (2026-09-10, `c82d1de2`): el
contexto de render por tesela conserva ahora el clima efectivo y la línea de
nieve persistida del mundo. `CanalScopeResolver` recibe `TropicZone` desde el
nibble bajo de `mapt` en subtropical y clasifica la altura contra la línea de
nieve en subártico; temperate y Toyland mantienen su valor explícito mientras
no exista una fuente equivalente importada. La regresión cubre ambos climas y
el límite de nieve; las 58 pruebas focales de agua y Clippy estricto pasan.
Quedan pendientes las demás variables/scopes Action2, nieve variable de
NewGRF, combinaciones completas del depósito, clipping, orden global y
framebuffer, por lo que #567 y #326 permanecen abiertos.

Actualización #326/#567-CANAL-LOCK-HEIGHT (2026-09-10, `9c6111bc`): el
resolver de agua replica ahora el ajuste de `CanalScopeResolver::GetVariable`
para `LockPart::Upper`: `var 0x80` usa `tile_z - 1` sólo en esa parte de una
esclusa; depósitos navales y las partes Middle/Lower conservan su altura
original. La regresión cubre Upper y Lower, junto con las 59 pruebas focales
de agua y Clippy estricto. Aún quedan callbacks/variables Action2 restantes,
la matriz completa del depósito naval, clipping, orden global y framebuffer;
#567 y #326 permanecen abiertos.

Actualización #326/#567-SHIP-DEPOT-TRACE-OFFSETS (2026-09-10, `ccd8cd2d`): la
traza `world-draw` del depósito naval conserva ahora en cada draw los `dx/dy`
literales de `TILE_SEQ`, además de sus bounds, paleta y ordinal de inserción.
La prueba focal del depósito continúa en 6/6 y Clippy estricto pasa; esto
mejora la evidencia reproducible de posición y orden, pero no equivale aún a
un diff de framebuffer. La matriz completa de costa/eje/parte, callbacks,
clipping, orden global y framebuffer mantiene abiertos #567 y #326.

Actualización #326/#567-CANAL-LOCK-WATERSLOPE (2026-09-10, `faebea12`): la
ruta de `DrawWaterLock` consume ahora `CF_WATERSLOPE` para el ground de las
esclusas. Se conserva el orden vanilla `NE/SE/SW/NW` del tramo Middle, se
desplazan los cuatro slots cuando `CFF_HAS_FLAT_SPRITE` aporta el plano y las
partes Lower/Upper usan ese slot plano; catálogos legacy sin plano vuelven al
sprite vanilla sin dejar una textura parcial. La resolución reutiliza el
contexto Action2 por tesela, el callback de offset `0x147`, las anclas NFO y
el z del pase ground. La prueba de integración atraviesa
`push_water_tile_with_action5`, cubre el slot NE y la regresión focal de agua
queda en 61/61; Clippy estricto pasa. La matriz completa de partes/direcciones,
estructuras `CF_LOCKS`, costa, clipping, orden global y framebuffer sigue
pendiente, por lo que #567 y #326 permanecen abiertos.

Actualización #326/#567-CANAL-LOCK-STRUCTURES (2026-09-10, `2df1e9b2`): cuando
`CF_WATERSLOPE` reemplaza el ground compuesto de `DrawWaterLock`, el renderer
emite aparte las dos líneas `TILE_SEQ` de estructuras. Se generaron los 48
sprites vanilla Action5 de `SPR_CANALS_BASE + 4..51` con sus anclas NFO; la
resolución intenta `CF_LOCKS`, luego Action5 y finalmente OpenGFX, conservando
las cajas `M(...)`, el ordinal de inserción y el `zoffs +24` de Upper alto.
La regresión verifica ground más dos capas `CF_LOCKS` y la tabla de las cuatro
orientaciones; pasan 62 pruebas de agua, 6 de depósito naval y Clippy estricto.
Quedan pendientes la matriz completa de partes/ejes, interacción con costa y
barcos vecinos, clipping, orden global y comparación de framebuffer; #567 y
#326 permanecen abiertos.

Actualización #326/#567-SHIP-DEPOT-GROUND-TRACE (2026-09-10, `c4aa738f`): las
vistas planas custom de `CF_WATERSLOPE`/`CF_RIVER_SLOPE` que usa un depósito
naval se colocan ahora en la banda de `DrawGroundSprite`, igual que el ground
que precede a `DrawWaterTileStruct`, sin cambiar el sesgo de costa del agua
normal. La traza conserva el slot local resuelto (`SPR_CANALS_BASE + slot`) en
vez de informar siempre `SPR_FLAT_WATER_TILE`; la regresión de Canal verifica
la profundidad y siguen pasando 62 pruebas de agua, 6 de depósito naval y
Clippy estricto. Faltan la traza completa por Sea/Canal/River, la matriz de
vecinos/ejes/partes, clipping y framebuffer; #567 y #326 permanecen abiertos.

Actualización #326/#567-RIVER-FLAT-DEPOT-GROUND (2026-09-10, `c075a132`): la
regresión `river_ship_depot_consumes_flat_feature_ground_in_ground_pass`
comprueba la variante plana de `CF_RIVER_SLOPE` con `CFF_HAS_FLAT_SPRITE` en
la ruta real de `DrawWaterDepot`. El sprite custom conserva su ancla NFO y el
`ground_draw_z`, mientras River no agrega diques ni bordes; la cobertura
queda en 62 pruebas de agua, 7 de depósito naval y Clippy estricto. Sigue
pendiente la traza exportada completa por Sea/Canal/River, la matriz de
vecinos/ejes/partes, clipping y framebuffer; #567 y #326 permanecen abiertos.

Actualización #326/#567-WATER-TRACE-SLOTS (2026-09-10, `6106410e`): la traza
`world-draw` deja de informar `SPR_FLAT_WATER_TILE` para una vista custom ya
materializada. `CF_WATERSLOPE` y `CF_RIVER_SLOPE` conservan su slot local
resuelto, `CF_RIVER_EDGE` conserva además el bloque `0/12/24/36/48`, y
`CF_DIKES` usa la base `SPR_CANAL_DIKES_BASE`; los reemplazos Action5 siguen
reportando el mismo ID lógico que su slot vanilla. Las rutas de agua y
depósito naval siguen pasando 62 y 7 pruebas respectivamente, junto con
Clippy estricto. La exportación sobre un SAV real, clipping y comparación de
framebuffer siguen pendientes; #567 y #326 permanecen abiertos.

Actualización #326/#567-SHIP-DEPOT-TRACE-OFFSET-SEPARATION (2026-09-10,
`85adbb1a`): la traza del depósito naval ya no duplica el origen `dx/dy` de
`TILE_SEQ` en `offset`. Igual que `DrawCommonTileSeq` de OpenTTD, el origen
queda expresado una sola vez en `bounds.ox/oy`; `offset` permanece reservado
para un corrimiento de pantalla explícito. En la región real de Kale
`138,7..140,10`, la comparación pasa 22/22 selecciones, 10/10 geometrías
explícitas, 3/3 paletas y 22/22 órdenes; los 7 tests de depósito y Clippy
estricto también pasan. Esto corrige la evidencia focal de posición y orden,
pero no completa Sea/Canal/River, las cuatro combinaciones de eje/parte, los
vecinos, clipping ni framebuffer; #567 y #326 permanecen abiertos.

Actualización #326/#563-ROAD-STOP-DODRAW-EMPTY (2026-09-10, `08fd2d93`): la
resolución de `TileLayout` conserva la regla de `DrawCommonTileSeq` que salta
los children de un parent con sprite cero, incluido `DODRAW=0`, hasta el
siguiente parent. Un layout custom completo cuya secuencia BUILD queda vacía
se considera igualmente consumido: no reintroduce postes/edificios vanilla ni
crea children huérfanos; el ground `DODRAW=0` sigue suprimiendo sólo su capa.
Las regresiones cubren 13 casos de `TileLayout` en core y 3 rutas de parada o
waypoint en cliente; Clippy estricto pasa. El fallback de layouts no
materializables, el eje completo, catenaria directa, comparación raster y
framebuffer siguen pendientes, por lo que #563 y #326 permanecen abiertos.

Actualización #326/#563-ROAD-STOP-CACHE-SLOTS (2026-09-10, `2537aeaa`): las
texturas `Action1` de ground y BUILD de `TileLayout` vial dejan de compartir
namespace con las vistas simples y ya no calculan slots mediante saturación.
El renderer valida el bloque completo `spec * 64` y la longitud de la
secuencia antes de emitir cualquier entidad; si el rango no cabe en `u16`,
abandona el layout custom de forma atómica para activar el fallback sin
reutilizar la textura de otro spec. Las regresiones cubren el último bloque
válido, el primer overflow, secuencia vacía y longitudes fuera de rango; las
3 regresiones de road stop, 13 de core, formato y Clippy estricto pasan. Esto
corrige la identidad de caché, pero no aporta todavía evidencia raster ni
completa eje/parte, catenaria directa, trace global, vecinos, clipping o
framebuffer; #563 y #326 permanecen abiertos.

Actualización #326/#563-ROAD-STOP-Y-AXIS (2026-09-10, `324f1aa9`): la
regresión ECS de `TileLayout` vial se extiende al eje `RSV_DRIVE_THROUGH_Y`.
Además de conservar bounds, profundidad, ordinales 4–11 de catenaria y
parent/child BUILD desde 12, verifica la selección de sprites Y `6070/6042`
frente a `6071/6043` del eje X. El filtro completo de road stop pasa 4/4
(Bus X/Y, Truck y RoadWaypoint), junto con formato y Clippy estricto. Esto
cubre la bifurcación de orientación del productor, pero #563 sigue abierta por
las partes/callbacks restantes, catenaria directa, trace y compositor global,
evidencia raster, vecinos, clipping y framebuffer; #326 no se cierra.

Actualización #326/#563-ROAD-STOP-FALLBACK-SORT (2026-09-10, `9f55510c`): la
prueba de materialización y la decisión de reservar el stream global comparten
ahora la misma validación de capacidad de slots. Si un ground `Action1` o la
secuencia BUILD no cabe en el bloque `spec * 64`, el renderer no publica
parents custom ni ordinales globales para ese layout: vuelve de forma
coherente a las capas vanilla locales, evitando un fallback con catenaria
duplicada o parcialmente ordenada. La regresión de capacidad pasa y el filtro
road stop queda en 4/4, con formato y Clippy estricto verdes. #563 y #326
siguen abiertas por los gaps de raster, trace, vecinos, clipping y framebuffer.

Actualización #326/#563-ROAD-STOP-SIMPLE-CACHE (2026-09-10, `2c4c7521`): las
vistas Action3 simples de road stops dejan de calcular `spec * 6 + view` con
saturación. El renderer valida ambas operaciones y, si la clave no cabe en
`u16`, deja continuar el fallback vanilla en vez de aliasar la textura del
último spec. La regresión cubre el último slot representable y los dos
overflows; el filtro de road stops queda en 32/32, core en 13/13, formato y
Clippy estricto verdes. Esto cierra otro riesgo de identidad de caché, pero
#563 y #326 permanecen abiertos por la matriz de partes/callbacks, trace,
evidencia raster, vecinos, clipping y framebuffer.

Actualización #326/#565-TRAM-CATENARY-FALLBACK (2026-09-10, `431b0991`): la
selección de catenaria de road/tram ya resuelve primero los grupos Action3
`CATENARY_BACK` y `CATENARY_FRONT`. Igual que `GetCustomRoadSprite`, sólo
abandona ambos sprites vanilla cuando al menos un grupo devuelve un sprite
custom; si los grupos están declarados pero no producen una vista resoluble,
se recuperan ambos sprites vanilla sin dejar la calle sin cables. La prueba
de decisión y las regresiones de catenaria/tram pasan (5/5 y 1/1 focal,
respectivamente), junto con formato y Clippy estricto. #565 sigue abierto por
la matriz completa de superficies/pendientes, anclas, depósitos, clipping y
framebuffer.

Actualización #326/#565-TRAM-RUNTIME-ONLY (2026-09-10, `910dddc2`): las
superficies Action1/3 de road y tram ya no requieren una preview estática para
entrar al renderer. La vista se resuelve una sola vez desde Action2 runtime,
se conserva su ancla NFO y el caché usa el índice runtime solicitado; así dos
orientaciones de un tipo sin `newgrf_views` no reutilizan la primera textura.
Las regresiones nuevas de vista runtime y de superficie custom inclinada pasan
1/1 cada una, con formato y Clippy estricto verdes. #565 sigue abierto por la
matriz completa de superficies/pendientes, anclas, depósitos, clipping y
framebuffer.

Actualización #326/#567-SHIP-DEPOT-SHARED-EDGE (2026-09-10, `21d4c73a`): la
regresión de integración cubre ahora las dos partes contiguas de un depósito
naval sobre Canal (`m5=0x30/0x31`). La tabla de `DrawWaterEdges` conserva diez
diques exteriores, suprime los dos lados de la unión interna y mantiene las
tres capas `TILE_SEQ` de las fachadas. Esto confirma una interacción de vecinos
que no estaba ejercida por el caso aislado; no agrega todavía la matriz completa
Sea/Canal/River, costa, callbacks, clipping ni framebuffer, por lo que #567 y
#326 permanecen abiertos.

Actualización #326/#563/#565-ROAD-WAYPOINT-RUNTIME-ONLY (2026-09-10,
`39499b9c`): `RoadWaypoint` ya no exige `newgrf_views` o una preview estática
para sustituir el suelo de carretera y el overlay de tranvía. Cada grupo
Action2 se resuelve una sola vez con el contexto de la tesela; la misma vista
resuelta alimenta la geometría NFO y la caché, incluyendo tipos runtime-only.
La regresión integrada publica roadtype y tramtype custom sin vistas estáticas
y verifica que ambas texturas llegan al waypoint. Las 8 pruebas focales de
waypoint, formato y Clippy estricto pasan. #563 y #565 continúan abiertas por
la matriz completa de partes/pendientes, callbacks, anclas restantes, clipping,
orden global, vecinos y framebuffer; #326 tampoco se cierra.

Actualización #326/#563/#565-SPECIFIC-VIEW-CACHE (2026-09-10, `5a5b9790`):
puentes, depósitos y otros draw-procs que consumen `ROTSG_*` ya reutilizan la
vista Action2 específica que resolvió el compositor para generar la textura.
Antes `specific_sprite_for_tile` volvía a evaluar el grupo al llenar la caché;
ahora geometría NFO y bytes RGBA parten de la misma selección, preservando
anclas frente a random/vars de tesela. Las regresiones de grupos específicos,
waypoint y depósito naval pasan junto con Clippy estricto, formato y
`diff --check`. Esto elimina una divergencia de caché, pero #563, #565 y #326
siguen abiertas por la matriz completa de superficies, vecinos, callbacks,
clipping, orden global y framebuffer.

Actualización #326/#565-ROAD-OVERLAY-GROUP (2026-09-10, `7786f906`): la calle
normal reconoce ahora `RoadTypeInfo::UsesOverlay()` mediante la presencia de
`ROTSG_GROUND`. En ese contrato deja de usar la vista normal, pinta el suelo
desnudo y aplica `ROTSG_GROUND` seguido de `ROTSG_OVERLAY`, conservando metadata
NFO y relación con la foundation. La regresión integrada usa un roadtype
runtime-only sin vista default y verifica ambas capas custom; el fallback del
suelo base selecciona además la variante nieve/desierto. #565 continúa abierta
por el caso de tranvía puro, paradas/depósitos, pendientes completas, clipping
y framebuffer;
#326 permanece abierto por la matriz global.

Actualización #326/#565-TRAM-OVERLAY-GROUP (2026-09-10, `78f04bd7`): el caso
de tranvía puro reconoce `RoadTypeInfo::UsesOverlay()` cuando el tramtype
publica `ROTSG_GROUND`. La pasada de suelo deja el terreno base desnudo,
aplica el `GROUND` específico y la pasada de overlay aplica el `OVERLAY`,
evitando que el fallback de carretera vanilla tape la representación custom.
Con carretera presente se conserva la precedencia del roadtype y en
pendientes las capas siguen al parent de foundation. La regresión ECS usa un
tramtype runtime-only sin vistas default y verifica las dos capas custom;
también pasan las regresiones relacionadas de carretera, catenaria, pendientes,
waypoint y depósito naval. #565 continúa abierta por la matriz completa de
superficies, paradas/depósitos, pendientes, anclas, clipping y framebuffer;
#326 permanece abierta por la matriz global.

Actualización #326/#563/#565-ROAD-STOP-OVERLAY-GROUP (2026-09-10,
`697bc00d`): las paradas viales pasantes ya ejercen el contrato de
`DrawRoadOverlays`: un roadtype con `ROTSG_GROUND` aporta `GROUND` y el
`OVERLAY` opcional, el tramtype sólo aporta el underlay cuando no existe una
carretera válida, y en los demás casos se conserva el riel vanilla de Action5.
La spec de `RoadStops` respeta `ROADSTOP_DRAW_MODE_OVERLAY`; las capas custom
conservan metadata NFO, orden `GROUND → OVERLAY` y parent de foundation en
pendiente. Las regresiones ECS cubren roadtype custom y tranvía puro, junto con
la suite completa de 1341 tests del cliente, Clippy estricto, formato y
`diff --check`. #563 y #565 siguen abiertas por bahías (`ROTSG_ROADSTOP`),
matriz de partes/callbacks, anclas completas, clipping y framebuffer; #326
permanece abierta por la matriz global.

Actualización #326/#563-ROAD-STOP-BAY-GROUP (2026-09-10, `b6f0d461`): las
bahías viales consultan ahora `ROTSG_ROADSTOP` cuando el roadtype publica
`ROTSG_GROUND` (`UsesOverlay()`) y el modo de la parada permite dibujar la
carretera. La vista específica conserva sus offsets NFO, sustituye el ground
vanilla y, sobre una pendiente, queda como child de la fundación nivelada. Las
regresiones separan deliberadamente `GROUND` de `ROADSTOP` para detectar una
selección accidental del selector 2: pasan las variantes plana e inclinada,
las 32 pruebas focales de road stop, la suite completa del cliente (1343
pasadas, 2 ignoradas), Clippy estricto, formato y `diff --check`. #563 sigue
abierta por matriz de partes/callbacks, catenaria/trace, vecinos, clipping y
framebuffer; #326 permanece abierta por la matriz global.

Actualización #326/#567-INDUSTRY-WATER-BORDERS (2026-09-10, `62032575`):
`IsWateredTile` ya consulta el offset exacto de `TileOffsByDir(from)` para
suprimir bordes internos de industrias con el mismo `IndustryID` y de la
transición industria↔Oil Rig. La tabla conserva las ocho direcciones del mapa,
incluidos los cuatro lados y las cuatro esquinas; IDs distintos vuelven a
exponer el borde. Las 8 direcciones y ambos sentidos Oil Rig tienen regresión,
las 17 pruebas focales de agua pasan y la suite completa del cliente queda en
1345 pasadas y 2 ignoradas, con Clippy estricto, formato y `diff --check`
verdes. #567 sigue abierta por la matriz completa Sea/Canal/River, piezas y
callbacks del depósito, clipping, orden global y framebuffer; #326 permanece
abierta por la matriz global.

Actualización #326/#566-VIEWPORT-ASSET-EVENTS (2026-09-10, `8fe04466`): el
sorter preciso de Bevy consume `AssetEvent<Image>` y
`AssetEvent<TextureAtlasLayout>` filtrados por los handles usados por cada
parent. Si una textura o layout llega después del spawn, el parent se
reevalúa con el rectángulo real del PNG; los cambios de `Assets<T>` no
relacionados con caches no fuerzan sorts repetidos. La regresión cubre la
carga tardía de un parent fuera del bounds 3D, el filtro focal de viewport
pasa 14/14, la suite cliente queda en 1346 pasadas y 2 ignoradas, Clippy
estricto, formato y `diff --check` verdes. Esto corrige una subetapa de
clipping/culling, pero #566 sigue abierta por la matriz completa de pivotes,
clipping por familias y framebuffer; #567 permanece abierta por
Sea/Canal/River, vecinos, callbacks, orden global y framebuffer.

Actualización #326/#566-ATLAS-LAYOUT-EVENT (2026-09-10, `ec7d3bff`): se añade
regresión para un parent con `TextureAtlas` cuyo `TextureAtlasLayout` llega
después del spawn. El caso empieza usando el fallback de bounds 3D y verifica
que `AssetEvent<TextureAtlasLayout>` lo reincorpora al stream cuando se
materializa el rectángulo del atlas; el bloque focal del sorter pasa 15/15,
la suite cliente queda en 1347 pasadas y 2 ignoradas, Clippy estricto, formato
y `diff --check` verdes. Es cobertura adicional de la subetapa de
clipping/culling; #566 sigue abierta por pivotes, clipping por familias y
framebuffer, y #567 por Sea/Canal/River, vecinos, callbacks, orden global y
framebuffer.

Actualización #326/#567-SHIP-DEPOT-BOTH-AXES (2026-09-10, `0b808ace`): la
regresión de `DrawWaterEdges` para depósitos navales ejerce ahora las dos
orientaciones de `GetOtherShipDepotTile`: `AXIS_X` suprime los lados internos
0/2 y `AXIS_Y` los lados internos 1/3, conservando los ocho diques exteriores
por pareja y los conteos de ambos casos. Las 9 pruebas focales de depósito
naval pasan, la suite cliente queda en 1348 pasadas y 2 ignoradas, Clippy
estricto, formato y `diff --check` verdes. Es una ampliación del oráculo de
vecinos; #567 sigue abierta por la matriz completa Sea/Canal/River, callbacks,
clipping, orden global y framebuffer, y #326 por la composición global.

Actualización #326/#566-VIEWPORT-ASSET-LIFECYCLE (2026-09-10, `a9c15f24`):
la regresión del sorter preciso cubre también la descarga de una `Image` ya
usada por un parent. Tras `AssetEvent::Removed`, el sistema vuelve a ejecutar
el sort y retira del stream al parent cuyo rectángulo dejó de estar
materializado, evitando conservar una geometría precisa obsoleta. El bloque
focal del sorter pasa 15/15, la suite cliente queda en 1348 pasadas y 2
ignoradas, Clippy estricto, formato y `diff --check` verdes. Es cobertura del
ciclo de vida de assets dentro de #566; la issue sigue abierta por la matriz
completa de pivotes, clipping por familias y framebuffer, y #326 por la
composición global.

Actualización #326/#567-OBJECT-WATER-CLASS (2026-09-10, `4a0db637`): el
contrato raw de `MP_OBJECT` ya conserva `HasTileWaterClass`/`GetWaterClass`
desde `MAPT` y `M1`, aunque el modelo semántico use `TileKind::Unknown(10)`.
`IsWateredTile` usa esa clase para objetos: Sea, Canal y River suprimen el lado
compartido de un dique, mientras `Invalid` deja visible el borde. También se
actualizaron las regresiones Action2 para el byte de terreno `0x21` que
corresponde a un objeto de clase Sea. La nueva prueba focal, core completo
(2386 pasadas, 1 ignorada), cliente completo (1349 pasadas, 2 ignoradas),
Clippy estricto, formato y `diff --check` pasan. #567 sigue abierta por
túnel/puente acuático, matriz completa Sea/Canal/River, callbacks, clipping,
orden global y framebuffer; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-RIVER-EDGE-MATRIX (2026-09-10, `551e3a9a`):
la regresión integrada del depósito naval River se amplía a las cuatro
pendientes reales: `SE`, `NE`, `SW` y `NW`. Cada fixture verifica el sprite
de superficie y el bloque correspondiente de `CF_RIVER_EDGE` (offsets
12/24/36/48), con sus ocho bordes custom y las capas `TILE_SEQ` intactas. El
bloque focal conserva 13 pruebas y la suite cliente queda en 1355 pasadas y
2 ignoradas, con Clippy estricto, formato y `diff --check` verdes. #567 sigue
abierta por callbacks y vecinos restantes, costas/túneles/puentes, clipping,
orden global y framebuffer; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-RIVER-EDGE-BLOCK (2026-09-10, `032146e5`):
la regresión ECS de un depósito naval River inclinado verifica que el
dispatcher selecciona el bloque de ocho bordes específico de la pendiente
(`SLOPE_NE`, offsets 24..31), además del ground River y de las capas de
estructura `TILE_SEQ`. Los ocho sprites reciben identificadores distintos y
se comprueba que ninguno se pierde por la emisión del depósito; el bloque
focal queda en 13 pruebas y la suite cliente en 1355 pasadas y 2 ignoradas,
con Clippy estricto, formato y `diff --check` verdes. Esta cobertura confirma
un bloque de selección de River, pero #567 sigue abierta por las otras
pendientes con emisión integrada, callbacks y vecinos restantes, clipping,
orden global y framebuffer; #326 permanece abierta.

Actualización #326/#567-AQUEDUCT-RAMP-WATER (2026-09-10, `4bd0daba`):
`IsWateredTile` reconoce los extremos de acueducto almacenados como
`MP_TUNNELBRIDGE` y transporte agua. Sólo el lado opuesto a la dirección de
la rampa se considera mojado, reproduciendo `ReverseDiagDir` + `DirToDiagDir`;
los puentes de carretera/ferrocarril siguen secos. La regresión cubre los ocho
valores direccionales y el filtro de transporte; cliente completo queda en
1350 pasadas y 2 ignoradas, con Clippy estricto, formato y `diff --check`
verdes. #567 sigue abierta por la matriz completa Sea/Canal/River, costas,
callbacks, piezas restantes, clipping, orden global y framebuffer; #326
permanece abierta.

Actualización #329/#567-SHIP-CARGO-AGE-PERIOD (2026-09-11, `e231a0b4`): el
parser Action0 conserva la propiedad naval `0x1D` (`cargo_age_period`) en el
catálogo NewGRF, con `185` como default compatible y `0` como desactivación.
La economía deja de usar un múltiplo global fijo y aplica el contador nativo
por vehículo, actualizando también la caché cuando cambia el motor. Se
agregaron regresiones de propagación parser→catálogo, período personalizado y
desactivación explícita. Core queda en `2452 passed; 0 failed; 1 ignored` y
cliente en `1388 passed; 0 failed; 2 ignored`, con formato, `git diff
--check` y Clippy estricto limpios. #567/#329 siguen abiertas por las
propiedades de envejecimiento de los demás features, callbacks navales y
aceptación visual manual bajo Weston; #326 permanece abierta.

Actualización #329/#567-SHIP-BADGES (2026-09-11, `c5abead2`): la lista nativa
naval `Action0 0x26` ya no queda sólo en el catálogo interno: la ventana de
compra resuelve `EngineDef.badges` contra `GameState.badge_catalog`, muestra las
etiquetas en el orden declarado y descarta ids desconocidos sin romper la
ficha. La etiqueta se localiza como `Insignias`/`Badges` y la regresión cubre
ambos idiomas, orden y fallback. #329/#567 continúan abiertas por las
propiedades navales y callbacks restantes, además de la aceptación visual
manual bajo Weston; #326 permanece abierta.

Actualización #567-SHIP-REVERSE-TRACKDIR (2026-09-11, `6cde3fb8`): cuando el
siguiente tile deja de ser navegable, el controlador enumera los tres
`Trackdir` que pueden recibirse desde el lado de retorno, descarta las bocas
desconectadas y elige la salida con ruta acuática más corta hacia el destino;
si ninguna completa el camino, aplica un desempate estable por track. La
selección usa la misma tabla nativa de entrada/salida y conserva la rotación
gráfica separada mientras detiene, actualiza `ship_track`/`ship_state` y limpia
la caché. Se agregó una regresión donde la salida recta queda bloqueada y el
barco debe tomar un giro lateral conectado. Core queda en `2451 passed; 0
failed; 1 ignored` y cliente en `1388 passed; 0 failed; 2 ignored`, con
formato, `git diff --check` y Clippy estricto limpios. #567 sigue abierta por
callbacks navales, la equivalencia completa de YAPF/trackdirs y aceptación
visual manual bajo Weston; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-WATER-STRUCTURE-CLEAR (2026-09-11,
`6e46b15d`): el preview y la ejecución ya no sobrescriben una esclusa ni una
sección de depósito naval existente. Ambas son `MP_WATER` con `WaterClass`
válida y por eso pasan `HasTileWaterGround`, pero `ClearTile_Water | Auto` las
rechaza con `BUILDING_MUST_BE_DEMOLISHED`; el port replica ahora ese rechazo y
lo prueba en los cuatro ejes sin mutar huella, pool ni dinero. Core queda en
2410 pasadas y 1 ignorada; cliente en 1383 pasadas y 2 ignoradas, con Clippy
estricto y formato verdes. #567 sigue abierta por el auto-clear de objetos,
estaciones e industrias sobre agua, callbacks/vecinos y aceptación visual en
Weston; #326 permanece abierta.

Actualización #329/#567-VEHICLE-LENGTH-VERSION (2026-09-11, `1c042321`): la
longitud NewGRF ya respeta la frontera nativa de versión: GRF < 8 consulta
CB11, mientras GRF ≥ 8 consulta `PROP_TRAIN_SHORTEN_FACTOR`/`PROP_ROADVEH_SHORTEN_FACTOR`
mediante CB36 y vuelve a Action0 sin mezclar el callback antiguo. La
reconstrucción de `ConsistChanged` vuelve a evaluar las unidades NewGRF antes
de sumar longitud, corrigiendo también cadenas importadas que arrancaban con
el valor por defecto. Se agregaron regresiones para ambas versiones, el
fallback inválido de CB36 y la importación; core queda en `2470 passed; 0
failed; 1 ignored` y cliente en `1392 passed; 0 failed; 2 ignored`, con
Clippy estricto, formato y suites completas limpios. #329/#567 siguen abiertas
por callbacks avanzados, `NoNews`/`NoPreview`/`JoinPreview` y aceptación visual
manual bajo Weston; #326 permanece abierta.

Actualización #326/#567-OBJECT-WATER-GROUND (2026-09-10, `ad80376f`): el
renderer de objetos NewGRF ya interpreta `ObjectFlag::DrawWater` (bit 10) y el
ground directo `SPR_FLAT_WATER_TILE` como `DrawWaterClassGround` cuando
`MP_OBJECT` conserva una clase Sea/Canal/River válida en `M1`. La emisión
reutiliza la pasada acuática existente, incluidos superficie, diques/bordes y
reemplazos Action2/Action5; en tierra conserva el ground del layout y los
anclajes NFO. La regresión ECS de un objeto sobre Canal verifica una superficie
y ocho diques exteriores, y la suite cliente queda en 1351 pasadas y 2
ignoradas; Clippy estricto, formato y `diff --check` pasan. #567 sigue abierta
por la matriz completa de objetos en Sea/Canal/River, layouts directos y
pendientes, callbacks, clipping, orden global y framebuffer; #326 permanece
abierta.

Actualización #326/#567-SHIP-DEPOT-WATER-MATRIX (2026-09-10, `56ae6016`): la
regresión ECS del depósito naval ejerce explícitamente `DrawWaterClassGround`
para Sea, Canal y River plano: Sea no emite diques, Canal emite los ocho
bordes exteriores y River conserva el ground plano sin diques. Otra regresión
con alturas reales del mapa cubre las cuatro pendientes River (`SE`, `NE`, `SW`,
`NW`) y verifica que cada una selecciona su sprite estático correcto antes de
las capas `TILE_SEQ` del depósito. El bloque focal queda en 11 pruebas, la
suite cliente en 1353 pasadas y 2 ignoradas; Clippy estricto, formato y
`diff --check` pasan. La evidencia de callbacks/Action2 completos, vecinos
para toda la matriz, clipping, orden global y framebuffer sigue pendiente;
#567 y #326 permanecen abiertos.

Actualización #326/#567-SHIP-DEPOT-CANAL-CALLBACK (2026-09-10, `bdfeb8bf`): la
regresión ECS conecta un `CanalFeatureDef` runtime-only con
`CBID_CANALS_SPRITE_OFFSET` y verifica que el delta se aplica al ground plano
`CF_WATERSLOPE` y a cada uno de los ocho diques emitidos por un depósito Canal.
Las vistas seleccionadas por callback conservan sus bytes RGBA y pasan por la
caché compartida de imágenes, sin perder la estructura `TILE_SEQ`; el bloque
focal queda en 12 pruebas y la suite cliente continúa en 1353 pasadas y 2
ignoradas, con Clippy estricto, formato y `diff --check` verdes. #567 sigue
abierta por callbacks/scopes restantes, vecinos de toda la matriz, clipping,
orden global y framebuffer; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-RIVER-CALLBACK (2026-09-10, `993204cc`): la
regresión ECS conecta `CBID_CANALS_SPRITE_OFFSET` a `CF_RIVER_SLOPE` y
`CF_RIVER_EDGE` en un depósito River inclinado. El ground conserva el índice
de pendiente más el delta del callback y los ocho bordes conservan el bloque
River `24..31` antes de aplicar el mismo delta, sin perder las capas
`TILE_SEQ`. El bloque focal queda en 14 pruebas y la suite cliente queda en
1356 pasadas y 2 ignoradas, con Clippy estricto, formato y `diff --check`
verdes. #567 sigue abierta por variables/scopes y callbacks restantes,
costas/túneles/puentes, vecinos de toda la matriz, clipping, orden global y
framebuffer; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-RIVER-CONCAVE-EDGES (2026-09-10, `f1e5bb38`):
la regresión ECS agrega vecinos River a dos lados del depósito y una esquina
diagonal seca. Verifica que `DrawWaterEdges` suprime los lados compartidos,
conserva los slots exteriores y emite la esquina cóncava, aplicando el
callback de offset a cada slot sin alterar el ground ni la estructura
`TILE_SEQ`. El bloque focal queda en 15 pruebas y la suite cliente en 1357
pasadas y 2 ignoradas, con Clippy estricto, formato y `diff --check` verdes.
#567 sigue abierta por variables/scopes y callbacks restantes,
costas/túneles/puentes, vecinos de toda la matriz, clipping, orden global y
framebuffer; #326 permanece abierta.

Actualización #326/#567-OBJECT-WATER-CLASS-MATRIX (2026-09-10, `63599f24`):
la regresión ECS recorre un objeto NewGRF con `ObjectFlag::DrawWater` sobre
Sea, Canal y River. Cada clase conserva una superficie acuática; sólo Canal
emite los ocho diques exteriores y el ground rojo del layout no vuelve a
materializarse. El bloque focal de objetos de agua queda en 2 pruebas y la
suite cliente en 1358 pasadas y 2 ignoradas, con Clippy estricto, formato y
`diff --check` verdes. #567 sigue abierta por layouts directos y pendientes,
callbacks, vecinos, clipping, orden global y framebuffer; #326 permanece
abierta.

Actualización #326/#567-OBJECT-WATER-DIRECT-GROUND (2026-09-10, `5592e80c`):
la regresión ECS cubre el segundo contrato de `DrawNewObjectTile`: un layout
sin `ObjectFlag::DrawWater` cuyo ground directo es `SPR_FLAT_WATER_TILE`.
Sobre Sea, Canal y River emite una superficie; sólo Canal conserva los ocho
diques exteriores y el sprite de fallback rojo no se materializa. El bloque
focal de objetos de agua queda en 3 pruebas y la suite cliente en 1359
pasadas y 2 ignoradas, con Clippy estricto, formato y `diff --check` verdes.
#567 sigue abierta por layouts complejos, callbacks/scopes, vecinos, clipping,
orden global y framebuffer; #326 permanece abierta.

Actualización #326/#567-OBJECT-WATER-CANAL-CALLBACK (2026-09-10, `f3cfca8e`):
la regresión ECS conecta `CBID_CANALS_SPRITE_OFFSET` a un objeto NewGRF sobre
Canal y verifica el delta en `CF_WATERSLOPE` y `CF_DIKES`. La superficie usa
el slot seleccionado por callback, los ocho diques conservan sus slots, y el
ground Action1 rojo del objeto no reemplaza `DrawWaterClassGround`. El bloque
focal de objetos de agua queda en 4 pruebas y la suite cliente en 1360
pasadas y 2 ignoradas, con Clippy estricto, formato y `diff --check` verdes.
#567 sigue abierta por callbacks/scopes adicionales, layouts complejos,
vecinos, clipping, orden global y framebuffer; #326 permanece abierta.

Actualización #326/#567-OBJECT-WATER-RIVER-EDGE-CALLBACK (2026-09-10, `82cc74da`):
la regresión ECS conecta `CBID_CANALS_SPRITE_OFFSET` a un objeto NewGRF sobre
River plano y verifica `CF_RIVER_SLOPE` junto con `CF_RIVER_EDGE`. La superficie
custom conserva el delta del callback y los ocho bordes exteriores consumen
los slots River desplazados, sin materializar el ground Action1 rojo del
objeto. El bloque focal de objetos de agua queda en 5 pruebas y la suite
cliente en 1361 pasadas y 2 ignoradas, con Clippy estricto, formato y
`diff --check` verdes. #567 sigue abierta por variables/scopes adicionales,
layouts complejos, vecinos, clipping, orden global y framebuffer; #326
permanece abierta.

Actualización #326/#567-SHIP-DEPOT-GLOBAL-SORT-MATRIX (2026-09-10, `96731e50`):
la regresión ECS ejerce las cuatro combinaciones `Axis::X/Y` y parte
norte/sur del depósito naval. Las piezas `4072`, `4074+4070`, `4073` y
`4075+4071` conservan sus bounds `TILE_SEQ_LINE` (`16×1` o `1×16`),
`insertion_key` consecutivo y `source_depth` igual al transform antes del
sort global. El bloque focal de depósito naval queda en 16 pruebas y la suite
cliente en 1362 pasadas y 2 ignoradas, con Clippy estricto, formato y
`diff --check` verdes. #567 sigue abierta por aceptación visual/framebuffer,
vecinos y callbacks/variables restantes; #326 permanece abierta.

Actualización #326/#566-EMPTY-PARENT-CLIPPING (2026-09-10, `9857025a`): el
alcance preciso del viewport reconstruye los extremos exclusivos de los
prismas inclusivos antes de proyectarlos, igual que `AddSortableSpriteToDraw`
para `SPR_EMPTY_BOUNDING_BOX`. La regresión cubre una caja 1×1×1 que cruza el
borde y otra que sólo lo toca; también conserva el caso de extent cero y el
fallback 3D antes de materializar un asset. La suite cliente queda en 1362
pasadas y 2 ignoradas, con Clippy estricto, formato y `diff --check` verdes.
#566 sigue abierta por pivotes, clipping por familias y framebuffer; #567
continúa abierta por la aceptación visual del depósito naval y #326 por la
composición global completa.

Actualización #326/#563-ROAD-WAYPOINT-FALLBACK-ORDER (2026-09-10,
`5e183635`): cuando un `TileLayout` de waypoint vial no es materializable, la
ruta vanilla conserva ahora los ordinales locales `2/3` de sus dos líneas
`TILE_SEQ`, en vez de reutilizar `12/13`, que sólo corresponden al layout
custom unido al stream global después de la catenaria. La regresión ECS ejerce
el fallback con los sprites `6143/6144`, comprueba ambas `insertion_key` y
separa el suelo de carretera del suelo de una parada. La suite cliente queda
en 1363 pasadas y 2 ignoradas, con Clippy estricto, formato y `diff --check`
verdes. #563 sigue abierta por catenaria/trace, vecinos, clipping, matriz de
partes/callbacks, orden global completo y framebuffer; #326 permanece abierta.

Actualización #326/#563-ROAD-CATENARY-LOW-BRIDGE (2026-09-10, `caa95f0c`):
`DrawRoadTypeCatenary` ya descarta los cuatro recortes de catenaria vial bajo
un puente bajo cuando `deck_z <= GetTileMaxZ + 1`, incluyendo carreteras
normales, paradas y waypoints; el modo transparente conserva la excepción del
renderer C++. La regresión ECS usa una carretera electrificada bajo un puente
vial X y verifica que no se publiquen los parents `6071/6043`. La suite cliente
queda en 1364 pasadas y 2 ignoradas, con Clippy estricto, formato y
`diff --check` verdes. #563 sigue abierta por trace/catenaria restante,
vecinos, clipping, matriz de partes/callbacks, orden global completo y
framebuffer; #326 permanece abierta.

Actualización #326/#563-ROAD-CATENARY-MAY-HAVE-ROAD (2026-09-10,
`aef62b1c`): la selección de vecinos de `DrawRoadTypeCatenary` sigue ahora la
clasificación `MayHaveRoad` de OpenTTD: cuenta carreteras, depósitos, túneles y
puentes viales, pero sólo estaciones de carretera (bus, camión o waypoint),
en vez de tratar cualquier estación como brazo vial. La regresión de máscara
combina un vecino normal y un puente vial electrificado y verifica que el
cruce conserve exactamente esos dos brazos. La suite cliente queda en 1365
pasadas y 2 ignoradas, con Clippy estricto, formato y `diff --check` verdes.
#563 sigue abierta por trace/catenaria restante, callbacks, clipping, matriz
de partes, orden global completo y framebuffer; #326 permanece abierta.

Actualización #326/#563-ROAD-CATENARY-LEVEL-CROSSING (2026-09-10,
`7778e4a7`): la ruta vial vuelve a ejecutar `DrawRoadCatenary` para
`RoadTileType::Crossing`, después de que la fundación nivelada haya elegido el
suelo del cruce. La regresión ECS usa un cruce `ROAD_X` con roadtype
electrificado y verifica sus tres recortes traseros más el frente (`6071/6043`).
La suite cliente queda en 1366 pasadas y 2 ignoradas, con Clippy estricto,
formato y `diff --check` verdes. #563 sigue abierta por trace/catenaria
restante, callbacks, clipping, matriz de partes, orden global completo y
framebuffer; #326 permanece abierta.

Actualización #326/#563-ROAD-CATENARY-ROADWORKS (2026-09-10, `0637e32f`):
la carretera normal con `Roadside::GrassRoadWorks` o
`Roadside::PavedRoadWorks` ya corta la catenaria antes de emitirla, igual que
el retorno temprano de `DrawRoadBits` en OpenTTD. La regresión ECS verifica que
una carretera `ROAD_X` en obras no publique los parents `6071/6043`; el cruce
a nivel conserva su rama independiente. La suite cliente queda en 1367
pasadas y 2 ignoradas, con Clippy estricto, formato y `diff --check` verdes.
La textura de excavación `1414/1415` y su evidencia raster quedan como corte
separado; #563 y #326 permanecen abiertas.

Actualización #326/#563-ROAD-WORKS-EXCAVATION (2026-09-10, `a008c3d6`):
la ruta normal de `DrawRoadBits` emite ahora `SPR_EXCAVATION_X/Y` (`1414/1415`)
según la unión de roadbits y tram bits, después de los overlays y antes del
retorno temprano que evita catenaria y detalles de roadside. La posición usa
el metadato NFO `39×21, -18,5`, sigue al parent de la foundation y el atlas de
runtime/test precarga explícitamente ambos IDs. La regresión ECS verifica la
textura X junto con la ausencia de `6071/6043`; la suite cliente queda en 1368
pasadas y 2 ignoradas, con Clippy estricto, formato y `diff --check` verdes.
#563 y #326 permanecen abiertas por la matriz completa, callbacks, trace,
clipping, orden global y framebuffer.

Actualización #326/#563/#565-PURE-TRAM-UNDERLAY (2026-09-10, `724ccabd`): la
ruta `DrawRoadBits` distingue ahora el cero real de `GetRoadBits(RTT_ROAD)`
del fallback geométrico y calcula la fundación con `road | tram`. Cuando la
tesela conserva `INVALID_ROADTYPE`, el suelo base vuelve a césped y el trazado
usa `SPR_TRAMWAY_TRAM + GetRoadSpriteOffset`; `tram_flat_*` queda reservado al
overlay de carretera + tranvía. La regresión ECS cubre `ROAD_X`, anclas del
underlay y ausencia de ambos sprites equivocados; la suite cliente queda en
1369 pasadas y 2 ignoradas, con Clippy estricto, formato y `diff --check`
verdes. #563, #565 y #326 permanecen abiertas por pendientes completas,
callbacks, vecinos, clipping, orden global y framebuffer.

Actualización #326/#567-WATERED-TREE-EDGE (2026-09-10, `799b2f82`):
`IsWateredTile` ya conserva el `default` de OpenTTD para `MP_TREES`: una
tesela de bosque con `WaterClass` válida no suprime el lado ni la esquina del
`DrawWaterEdges` vecino. La regresión ejerce Sea/Canal/River junto a un
depósito Canal y verifica que el dique exterior permanezca visible. La suite
cliente queda en 1370 pasadas y 2 ignoradas, con formato y Clippy estricto
verdes; #567 y #326 siguen abiertas por costa, túneles/puentes, callbacks y
scopes restantes, clipping, orden global y framebuffer.

Actualización #326/#567-CANAL-RANDOM-WATER-SCOPE (2026-09-10, `4f47956b`):
`CanalScopeResolver` ya expone los bits aleatorios de `m4` sólo para las
teselas cuyo tipo nativo es `MP_WATER`; `ShipDepot` conserva ese origen,
mientras estaciones, industrias, objetos y bosques reciben cero en `0x83`.
La regresión recorre ambos casos y evita que una rama Action2 de agua
construida cambie por bytes residuales de otra familia. La suite cliente queda
en 1371 pasadas y 2 ignoradas, con formato y Clippy estricto verdes; #567 y
#326 siguen abiertas por variables/scopes y callbacks restantes, costa,
vecinos, clipping, orden global y framebuffer.

Actualización #326/#567-SHIP-DEPOT-RAW-CONTRACT (2026-09-10, `4a18ae25`):
la construcción de depósitos navales escribe ahora el contrato vigente de
OpenTTD: `MP_WATER` conserva el nibble climático de `MAPT`, `m5[4..=7]` queda
en `WaterTileType::Depot` (`0x30`) y los bits bajos mantienen la orientación.
El propietario activo se escribe en los cinco bits bajos de `m1` sin destruir
`WaterClass`; el resolver común de ownership también ignora esos bits altos.
Las regresiones cubren construcción con rival, Canal y zona climática, y la
suite core queda en 2388 pasadas y 1 ignorada. #567 sigue abierta por la
huella de dos teselas completa, vecinos/callbacks, clipping, orden global y
framebuffer; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-DIRECTION-ENCODING (2026-09-10, `d45899ef`):
la orientación de la boca ya se traduce al contrato `part/eje` de OpenTTD
mediante la tabla inversa de `XYNSToDiagDir`: `dir 0..3` escribe `m5` bajo
`0, 3, 1, 2`, respectivamente, manteniendo `WaterTileType::Depot` en
`0x30`. La regresión cubre los cuatro valores y la normalización de entradas
fuera de rango; la suite core queda en 2389 pasadas y 1 ignorada, con Clippy
estricto y formato verdes. #567 sigue abierta por la huella 2×1/1×2 completa,
vecinos/callbacks, clipping, orden global y framebuffer; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-FOOTPRINT (2026-09-10, `604f671c`): la
construcción de `CmdBuildShipDepot` ya materializa las dos partes contiguas de
la huella 2×1/1×2. La validación comprueba base, parte opuesta y boca antes de
mutar; cada tesela conserva su nibble climático y `WaterClass`, recibe el
`owner` activo y normaliza `m2/m3/m4/m6/m7/m8` como `MakeShipDepot`. Las
regresiones cubren los cuatro ejes, payload residual y rechazo atómico de una
segunda tesela ocupada. La suite core queda en 2391 pasadas y 1 ignorada, con
Clippy estricto, formato y `diff --check` verdes. #567 sigue abierta por
demolición de ambas partes, pool `DepotID`, vecinos/callbacks, preview,
clipping, orden global y framebuffer; #326 permanece abierta.

Actualización MENU-INTRO-SHOWCASE (2026-09-11, `76c41084`): el fondo de la
pantalla de inicio deja de depender de un mapa aleatorio escaso y reutiliza la
escena determinista 64×64 del showcase: ciudad, casas, cadena industrial,
carretera, estaciones, doble vía, puerto, aeropuertos y sus vehículos iniciales.
El renderer del menú materializa esa flota sin activar el reloj de simulación;
el tráfico decorativo animado añade buses, camiones, trenes, barcos, aviones y
una línea maglev aislada con railtype `Maglev`. Se redujo el paneo para mantener
la composición detrás del panel central. La suite cliente queda en 1373
pasadas y 2 ignoradas; Clippy estricto pasa. Es una mejora de presentación del
menú y no modifica la generación de partidas nuevas ni cierra #326/#567.

Actualización #326/#567-SHIP-DEPOT-CLEAR-CANONICAL (2026-09-11, `c794daf2`):
`ClearTile` ya trata el depósito naval como una huella indivisible: una orden
emitida sobre cualquiera de sus dos teselas valida ownership, ocupación y
vecindad, restaura ambas aguas conservando Sea/Canal/River y cobra
`PR_CLEAR_DEPOT_SHIP` (90). `DepotSpatialIndex`, la búsqueda Manhattan y el BFS
naval sólo exponen la sección norte canónica, evitando depósitos duplicados o
referencias a la mitad sur. Se agregó el error de vehículo ocupando la huella y
regresiones para las dos entradas y las clases de agua. La suite core queda en
2395 pasadas y 1 ignorada; la cliente en 1373 pasadas y 2 ignoradas, con Clippy
estricto del cliente verde. #567 sigue abierta por el pool `DepotID`, vecinos y
callbacks, preview, clipping, orden global y framebuffer; #326 permanece
abierta.

Actualización #326/#567-SHIP-DEPOT-PREVIEW-FOOTPRINT (2026-09-11, `b9c5c810`):
el preview de `ClearTile` reutiliza ahora la validación de `RemoveShipDepot`:
si el cursor cae en cualquiera de las dos secciones, el HUD comprueba ambas
propiedades y ambas ocupaciones antes de anunciar la acción. La regresión
confirma que un barco en la sección opuesta produce `VehicleInTheWay` tanto en
preview como en ejecución, sin mutar mapa ni dinero. Las pruebas focales y
Clippy estricto del cliente pasan. #567 sigue abierta por el pool `DepotID`,
vecinos/callbacks, preview visual, clipping, orden global y framebuffer; #326
permanece abierta.

Actualización #326/#567-SHIP-DEPOT-ID-POOL (2026-09-11, `d09d51da`): los
depósitos de carretera, ferrocarril y barcos asignan ahora el primer `DepotID`
libre del pool común nativo y lo escriben en los dos bytes de `MAP2`. Las dos
secciones de un depósito naval comparten la misma ID; la consulta deduplica la
huella y excluye correctamente los hangares de aeropuerto, que pertenecen a
estaciones. El preview comparte la comprobación de capacidad y la UI informa
el agotamiento del pool en ambos idiomas. La suite core queda en 2398 pasadas
y 1 ignorada; la cliente en 1373 pasadas y 2 ignoradas, con Clippy estricto
verde. #567 sigue abierta por el pool persistente/tabla `DEPT`, metadatos de
depósito, vecinos/callbacks, preview visual, clipping, orden global y
framebuffer; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-STATE-METADATA (2026-09-11, `00cb3476`):
el estado jugable ya conserva una instancia `SavDepot` por cada depósito de
carretera, ferrocarril o barco. La construcción registra `DepotID`,
`Depot::xy` y la fecha absoluta nativa; la demolición elimina la fila sólo
después de limpiar con éxito, incluida la huella completa de dos teselas del
depósito naval. El contrato JSON usa `#[serde(default)]` para migrar partidas
propias anteriores. La suite core queda en 2398 pasadas y 1 ignorada; la
cliente en 1373 pasadas y 2 ignoradas, con Clippy estricto verde. #567 sigue
abierta hasta conectar estas filas con la tabla `DEPT` de SAV y completar
nombre/pueblo/callbacks, preview visual, clipping, orden global y framebuffer;
#326 permanece abierta.

Actualización #329/#567-VEHICLE-REFIT-CAPACITY (2026-09-11, `428c2ef9`):
CB15 ya se trata como capacidad final cuando el cargo difiere del declarado por
Action0 o existe un subtipo activo. Su resultado tiene prioridad sobre CB36 en
`ConsistChanged`, autoreemplazo, piezas articuladas, refit manual y auto-refit
de estación; después de un refit se recalcula la capacidad agregada de la
cabeza del consist. `CALLBACK_FAILED` cae a Action0/CB36 y cero sigue siendo
válido. Core queda en `2472 passed; 0 failed; 1 ignored` y cliente en `1392
passed; 0 failed; 2 ignored`, con Clippy estricto, formato y `diff --check`
limpios. Falta `NoDefaultCargoMultiplier`, selección completa de subtipos,
capacidad secundaria de aeronaves, balanceo completo de consist, APIs legacy
sin catálogo y aceptación visual manual bajo Weston; #329/#567 siguen abiertas
y #326 permanece abierta.

Actualización #329/#567-SHIP-LONG-INTRO (2026-09-11, `48bfc684`): Action0
naval `0x1A` ya lee la fecha larga de introducción (`DWORD`, días desde la
época NewGRF), la convierte al año del catálogo y la conserva al aplicar el
GRF. La regresión verifica tanto el parser como el `EngineDef` resultante.
Core queda en `2455 passed; 0 failed; 1 ignored` y cliente en `1388 passed; 0
failed; 2 ignored`, con formato, `git diff --check` y Clippy estricto limpios.
#329/#567 siguen abiertas por callbacks y propiedades navales restantes, y por
aceptación visual manual bajo Weston; #326 permanece abierta.

Actualización #329/#567-SHIP-PURCHASE-ORDER (2026-09-11, `0982aacc`): Action0
naval `0x1B` ya conserva el `ExtendedByte` que indica el ID local delante del
que debe insertarse el barco. Las operaciones se aplican después de cargar
todo el stack, buscando por `(tipo, GRFID, ID local)` para que los destinos
posteriores también sean válidos. La regresión cruza dos barcos y verifica el
orden final del catálogo. Core queda en `2458 passed; 0 failed; 1 ignored` y
cliente mantiene `1388 passed; 0 failed; 2 ignored`, con formato, `git
diff --check` y Clippy estricto limpios. #329/#567 siguen abiertas por
callbacks y propiedades navales restantes, y por aceptación visual manual bajo
Weston; #326 permanece abierta.

Actualización #329/#567-SHIP-RETIRE-EARLY (2026-09-11, `4c18b55d`): Action0
naval `0x16` ya conserva los años de retiro anticipado. `engine_available_in_year`
los descuenta de la vida del modelo para la compra y el autoreemplazo, con
`0` como fallback compatible para saves/catálogos anteriores. La regresión
combina vida de modelo de 10 años con retiro de 3 y verifica el límite de
disponibilidad. Core queda en `2457 passed; 0 failed; 1 ignored`; cliente
mantiene `1388 passed; 0 failed; 2 ignored`, con formato, `git diff --check` y
Clippy estricto limpios. #329/#567 siguen abiertas por callbacks y
propiedades navales restantes, y por aceptación visual manual bajo Weston;
#326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-DEPT-PERSISTENCE (2026-09-11, `e5a44e76`):
las filas de `SavDepot` ya se cargan y escriben en la tabla nativa `DEPT`,
conservando el índice denso `DepotID`, `Depot::xy`, `REF_TOWN` moderno y
`town_index` legado, `town_cn`, nombre y `build_date`. Un round-trip sin
mutaciones reutiliza el chunk original para preservar columnas futuras; si el
estado cambia, el escritor reconstruye sólo las columnas semánticas y mezcla
las desconocidas. Estados JSON antiguos que sólo tienen `MAP2` obtienen filas
mínimas derivadas del mapa, sin perder la identidad del pool ni la huella
canónica del depósito naval. La suite core queda en 2401 pasadas y 1 ignorada;
la cliente en 1373 pasadas y 2 ignoradas, con Clippy estricto verde. #567 sigue
abierta por mutaciones/UI de nombre y pueblo generado, callbacks/vecinos,
preview visual, clipping, orden global y framebuffer; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-TOWN-ORDINAL (2026-09-11, `1ebceb02`):
la creación de depósitos ya replica la parte dinámica de `MakeDefaultName`:
elige el pueblo más cercano y el primer `town_cn` libre dentro de ese pueblo y
tipo de transporte. Dos depósitos viales cercanos reciben ordinales 0 y 1;
un depósito ferroviario o naval no consume esos ordinales. La demolición y la
tabla `DEPT` ya parten de la misma fila persistente. La suite core queda en
2402 pasadas y 1 ignorada, con Clippy estricto del cliente verde. #567 sigue
abierta por el comando de renombrado, resolución completa de callbacks y
vecinos, preview visual, clipping, orden global y framebuffer; #326 permanece
abierta.

Actualización #326/#567-SHIP-DEPOT-NATIVE-TITLE (2026-09-11, `2a731579`):
la ventana de depósito consulta el `DepotID` de `MAP2`, también al seleccionar
la mitad sur de un depósito naval. Si existe nombre custom lo muestra; si no,
resuelve `pueblo + tipo + ordinal` en el locale activo, y conserva el fallback
con coordenadas para estados antiguos sin fila `DEPT`. La suite cliente queda
en 1374 pasadas y 2 ignoradas; Clippy estricto y formato pasan. #567 sigue
abierta por renombrado interactivo, callbacks/vecinos y aceptación visual de
la huella naval, clipping, orden global y framebuffer; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-RENAME (2026-09-11, `ddf89531`): el nuevo
`Command::RenameDepot` replica `CmdRenameDepot`: valida propiedad, límite nativo
de 31 caracteres, nombres custom únicos y reset al nombre generado con el
ordinal libre correcto. La ventana de depósito incorpora el campo editable,
botones OK/No, Enter/Escape y funciona al seleccionar cualquiera de las dos
secciones de un depósito naval. La mutación queda en `SavDepot` y por tanto se
persiste por `DEPT`; también migra perezosamente depósitos de JSON antiguos que
sólo conservaban `MAP2`. Hay regresiones de núcleo y UI para nombre, duplicado,
límite, reset y huella naval. La suite core queda en 2404 pasadas y 1 ignorada;
la cliente en 1375 pasadas y 2 ignoradas, con Clippy estricto y formato verdes.
#567 sigue abierta por callbacks/vecinos, preview visual, clipping, orden global
y framebuffer; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-BUILD-PREVIEW (2026-09-11, `1545eb34`):
el preview de construcción naval dejó de usar el sprite fijo `ship_depot_ne`.
`PreviewPlan::ShipDepot` conserva la orientación del comando, calcula la
huella de dos teselas mediante `ship_depot_footprint` y valida ambas partes.
Las tres capas de cada depósito completo (una sección norte y dos de la boca)
usan los mismos anclajes, remap y extensiones `TILE_SEQ_LINE` que el renderer
del mapa, en las cuatro orientaciones; una sección fuera del mapa se omite
visualmente pero mantiene el preview inválido. La tabla de seis sprites y la
geometría quedan compartidas entre runtime y ghost para evitar divergencias de
clipping local. Core queda en 2405 pasadas y 1 ignorada; cliente en 1381
pasadas y 2 ignoradas, con Clippy estricto y formato verdes. #567 sigue abierta
por callbacks/vecinos, clipping de viewport, orden global y framebuffer;
#326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-PREVIEW-SORT (2026-09-11, `ad1d6b38`):
las capas del fantasma naval ahora entran en `ViewportSortableParent` con los
prismas `TILE_SEQ_LINE`, `viewport_insertion_key` y `viewport_source_depth`
del compositor global. Esto conserva el cruce correcto con edificios,
puentes y vías cercanas durante la construcción; la geometría de bounds se
regresiona contra las cuatro orientaciones y el runtime. La suite cliente
queda en 1382 pasadas y 2 ignoradas, con Clippy estricto y formato verdes.
#567 sigue abierta por callbacks/vecinos, clipping de viewport y framebuffer;
#326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-EDGE-CLIPPING (2026-09-11, `b104f9e1`):
runtime y preview naval ahora convierten `TILE_SEQ_LINE` mediante el mismo
helper de bounds inclusivos. Se agregó una regresión sobre las cuatro
orientaciones con huellas válidas que alcanzan los extremos este, norte, oeste
y sur de un mapa 16×16: las 12 capas se conservan y las 6 que tocan el límite
no se descartan por un `-1` de extensión o clipping. La suite cliente queda en
1383 pasadas y 2 ignoradas, con Clippy estricto y formato verdes. #567 sigue
abierta por callbacks/vecinos, validación visual en Weston, clipping integrado
con el framebuffer y la matriz completa de paridad; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-MAP-EDGE-ATOMIC (2026-09-11,
`9704a135`): el contrato de construcción naval ahora tiene regresión para las
cuatro orientaciones cuando la segunda tesela cae fuera de un mapa 4×4. El
preview y la ejecución devuelven `OutOfBounds` sin escribir la primera sección,
crear una fila de `DepotID` ni cobrar dinero. La suite core queda en 2406
pasadas y 1 ignorada; #567 sigue abierta por callbacks/vecinos restantes,
aceptación visual en Weston, clipping integrado con framebuffer y matriz
completa; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-WATER-FOOTPRINT-CONTRACT (2026-09-11,
`8e7ef38a`): se eliminó la condición no nativa que exigía una tercera tesela
de agua delante de la boca. La referencia `CmdBuildShipDepot` sólo valida agua
en las dos teselas de la huella; ahora preview y ejecución aceptan esa misma
configuración en los cuatro ejes, manteniendo el rechazo de tierra y bordes.
La suite core queda en 2407 pasadas y 1 ignorada; la cliente en 1383 pasadas y
2 ignoradas, con Clippy estricto y formato verdes. #567 sigue abierta por
callbacks/vecinos restantes, aceptación visual en Weston, clipping integrado
con framebuffer y matriz completa; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-SITE-CONTRACT (2026-09-11, `a5c88094`):
la validación de construcción naval ahora replica las fases de
`CmdBuildShipDepot`: después de comprobar agua en ambas partes, rechaza
`IsBridgeAbove` en cualquiera de ellas y exige `IsTileFlat` para las dos. El
preview y la ejecución comparten el mismo resultado y no mutan mapa, pool ni
dinero cuando fallan. Se agregaron mensajes ES/EN y regresiones para ambas
partes en los cuatro ejes. Core queda en 2409 pasadas y 1 ignorada; cliente en
1383 pasadas y 2 ignoradas, con Clippy estricto y formato verdes. #567 sigue
abierta por la semántica completa de `HasTileWaterGround`/auto-clear,
callbacks/vecinos, aceptación visual en Weston y matriz completa; #326
permanece abierta.

Actualización #326/#567-SHIP-DEPOT-WATER-OBJECT-CLEAR (2026-09-11,
`9028c101`): `CmdBuildShipDepot` ya acepta `MP_OBJECT` con
`HasTileWaterGround` cuando su spec declara `Autoremove`. El port comparte el
preflight con `command_would_fail`, deduplica una huella multitile y restaura
cada parte con su `WaterClass` antes de escribir el depósito; también corrige
la lectura de ownership ignorando los bits altos de `MAPO`. Objetos no
autoremovibles siguen devolviendo `ObjectInTheWay` sin mutar mapa, pool ni
dinero. Core queda en 2412 pasadas y 1 ignorada; cliente en 1383 pasadas y 2
ignoradas, con Clippy estricto y formato verdes. #567 sigue abierta por
estaciones/industrias acuáticas, callbacks/vecinos y aceptación visual en
Weston; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-WATER-STATION-CLEAR (2026-09-11,
`7a06dcdf`): la fase de auto-clear de `CmdBuildShipDepot` ahora interpreta el
`StationType` crudo de cada `MP_STATION` acuática. Una boya devuelve
`BuoyInTheWay`, un muelle `MustDemolishDockFirst` y una plataforma petrolera
`OilRigInTheWay`, como las rutas específicas de `ClearTile_Station(...,
Auto)`; otros tipos de estación conservan el bloqueo estructural. Preview y
ejecución usan la misma clasificación y no mutan mapa, pool ni dinero al
fallar. Se agregaron mensajes ES/EN y una regresión para ambas partes de la
huella. Core queda en 2413 pasadas y 1 ignorada; cliente en 1383 pasadas y 2
ignoradas, con Clippy estricto y formato verdes. #567 sigue abierta por
industrias acuáticas, callbacks/vecinos y aceptación visual en Weston; #326
permanece abierta.

Actualización #326/#567-SHIP-DEPOT-WATER-INDUSTRY-CLEAR (2026-09-11,
`e2f86f69`): `ClearTile_Industry(..., Auto)` queda representado en el port con
`IndustryInTheWay` cuando una industria ocupa una tesela de agua de la huella
naval. La previsualización y la ejecución comparten el rechazo, conservan la
tesela original y no cobran ni crean el depósito; se agregó cobertura para
ambas partes. Core queda en 2414 pasadas y 1 ignorada; cliente en 1383
pasadas y 2 ignoradas, con Clippy estricto y formato verdes. #567 sigue
abierta por callbacks/vecinos, contratos de plataforma petrolera y aceptación
visual en Weston; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-DOCKING-NEIGHBORS (2026-09-11,
`e54e29bc`): la construcción y la limpieza del depósito naval vuelven a
ejecutar el equivalente raw de `CheckForDockingTile` para sus dos secciones.
El bit `DockingTile` se recalcula en las cuatro orientaciones frente a la parte
acuática de un muelle, una tesela `MP_STATION` de oil rig o una industria cuyo
`IndustryID` tiene estación neutral enlazada; el resultado se prueba también
con el vecino presente al limpiar. No se altera todavía la selección completa
de destinos del pathfinder. Core queda en 2416 pasadas y 1 ignorada; cliente en
1383 pasadas y 2 ignoradas, con Clippy estricto y formato verdes. #567 sigue
abierta por consumo del estado de docking en navegación, callbacks restantes y
aceptación visual en Weston; #326 permanece abierta.

Actualización #326/#567-SHIP-DEPOT-DOCKING-DESTINATION (2026-09-11,
`c3f384e4`): las órdenes navales a un muelle u oil rig ahora prefieren, cuando
existe, la tesela de agua adyacente marcada `DockingTile`, igual que
`YapfShip::PfDetectDestinationTile`; la selección es determinista por
distancia a la unidad y las boyas conservan su destino directo. Los saves
legacy sin marcador mantienen el fallback al ancla de estación. Se agregaron
regresiones de selección y fallback. Core queda en 2418 pasadas y 1 ignorada;
cliente en 1383 pasadas y 2 ignoradas, con Clippy estricto y formato verdes.
#567 sigue abierta por identidad completa de estación en el pathfinder,
callbacks restantes y aceptación visual en Weston; #326 permanece abierta.

Actualización #326/#567-SHIP-DOCK-TWO-TILE-FOOTPRINT (2026-09-11,
`cc52ea2f`): `PlaceDock` ahora conserva la huella nativa de dos teselas:
una pieza de tierra (`StationGfx 0..3`) y una pieza acuática
(`StationGfx 4..5`) con el mismo `StationID` en MAP2. La red naval ya no
atraviesa la pieza de tierra; las órdenes y la carga prefieren una tesela de
amarre marcada junto a la parte acuática. La demolición desde cualquiera de
las dos piezas restaura tierra/agua, limpia los metadatos y recalcula vecinos;
los muelles legacy de una sola tesela conservan limpieza de compatibilidad.
Core queda en 2419 pasadas y 1 ignorada; cliente en 1383 pasadas y 2
ignoradas, con Clippy estricto y formato verdes. #567 sigue abierta por
pendientes de pendiente/auto-clear/join de `CmdBuildDock`, reconciliación
completa de identidad en saves importados, preview visual y aceptación en
Weston; #326 permanece abierta.

Actualización #326/#567-SHIP-DOCK-PREVIEW (2026-09-11, `4bf16be1`): el ghost
de construcción de muelles dejó de usar el sprite genérico 1×1. El plan Bevy
conserva origen, dirección y pieza acuática; el renderer de preview emite la
rampa de tierra y la plataforma de agua con las seis variantes `StationGfx`,
las mismas cajas `TILE_SEQ_LINE` y el mismo ordenamiento que el mapa runtime.
La tesela de aproximación queda libre y un muelle inválido mantiene el tint de
error en ambas piezas. Cliente queda en 1387 pasadas y 2 ignoradas, con Clippy
estricto y formato verdes. La aceptación visual manual bajo Weston sigue
pendiente, igual que pendiente/auto-clear/join de `CmdBuildDock` y la
reconciliación completa de identidad en saves importados; #567 y #326 siguen
abiertas.

Actualización #326/#567-SHIP-DOCK-SLOPE-CONTRACT (2026-09-11, código
`69e0e696`, fixture `6cf84239`):
`CmdBuildDock` ya no acepta una costa plana con una dirección arbitraria. La
tesela de tierra debe tener una pendiente inclinada y su dirección acuática
debe coincidir con `ReverseDiagDir(GetInclinedSlopeDirection(tile))`; las dos
teselas de agua continúan exigiendo planitud. El showcase de inicio usa ahora
dos costas inclinadas reales, por lo que mantiene los puertos visibles con la
misma geometría que el mapa nativo. Se cubren las cuatro orientaciones y el
rechazo de costa plana/dirección incompatible. Core queda en 2421 pasadas y 1
ignorada; cliente en 1387 pasadas y 2 ignoradas, con Clippy estricto y formato
verdes. #567 sigue abierta por auto-clear/join, reconciliación completa de
identidad en saves importados y aceptación visual manual bajo Weston; #326
permanece abierta.

Actualización #326/#567-SHIP-DOCK-AUTOCLEAR (2026-09-11, `0cec5a22`): el
preflight y la ejecución de `PlaceDock` comparten ahora un plan de limpieza
para las dos piezas de la huella. Los objetos `MP_OBJECT` con `Autoremove` se
eliminan una sola vez aunque crucen ambas piezas, conservan la clase de agua y
aplican su coste nativo; los objetos no removibles producen `ObjectInTheWay`
sin mutar mapa, pool ni dinero. El preview Bevy reutiliza la misma validación.
Core queda en 2423 pasadas y 1 ignorada; cliente en 1387 pasadas y 2
ignoradas, con Clippy estricto y formato verdes. #567 sigue abierta por join,
reconciliación completa de identidad en saves importados y aceptación visual
manual bajo Weston; #326 permanece abierta.

Actualización #326/#567-SHIP-DOCK-STATION-JOIN (2026-09-11, `01de28ee`): la
huella física completa de un muelle ahora se agrupa por su estación lógica:
la tierra y el agua comparten `StationID`, los muelles propios adyacentes
reutilizan esa identidad al construir y `JoinStations` puede fusionar dos
estaciones navales respetando su footprint. La fusión reescribe los MAP2 de
ambas piezas, órdenes y destinos compartidos; al demoler el ancla se promueve
otra pieza de tierra y se redirigen las órdenes locales, sin borrar la
estación restante. Se agregaron regresiones para construcción adyacente,
unión explícita y promoción tras demolición. Core queda en 2425 pasadas y 1
ignorada; cliente en 1387 pasadas y 2 ignoradas, con Clippy estricto y formato
verdes. #567 sigue abierta por la selección explícita `station_to_join`, la
reconciliación de estaciones mixtas y saves importados, el pathfinder naval y
la aceptación visual manual bajo Weston; #326 permanece abierta.

Actualización #326/#567-SHIP-DOCK-SAV-FOOTPRINT (2026-09-11, `6bd69913`): al
cargar un SAV se reconstruyen todas las piezas `MP_STATION` de muelles por su
`StationID` de `MAP2`, incluyendo varios muelles pertenecientes a la misma
estación lógica. La tierra y el agua quedan en `joined_tiles`, se conserva el
`m2_hi` de IDs nativos y las órdenes, cobertura, pathfinder y demolición ya
pueden consultar la huella importada completa. Se agregó una regresión con dos
muelles separados que comparten estación. Core queda en 2426 pasadas y 1
ignorada; cliente en 1387 pasadas y 2 ignoradas, con Clippy estricto y formato
verdes. #567 sigue abierta por la selección explícita `station_to_join`, la
reconciliación de estaciones mixtas, callbacks navales y la aceptación visual
manual bajo Weston; #326 permanece abierta.

Actualización #326/#567-SHIP-DOCK-STATEFUL-DESTINATION (2026-09-11,
`5e9a444e`): se agregó una resolución de destino naval que recibe el catálogo
lógico de estaciones y recorre todas las huellas de muelle unidas. La API
legacy conserva el comportamiento del ancla para callers sin `GameState`, y
una regresión confirma que un barco cercano al segundo muelle elige su tesela
de amarre, incluso cuando la orden apunta al primer ancla. Core queda en 2427
pasadas y 1 ignorada; cliente en 1387 pasadas y 2 ignoradas, con Clippy
estricto y formato verdes. #567 sigue abierta por la integración del
pathfinder naval completo, `station_to_join`, callbacks y aceptación visual
manual bajo Weston; #326 permanece abierta.

Actualización #326/#567-SHIP-DOCK-ROUTING-STATE (2026-09-11, `38b9cca8`):
`Vehicle` y la fase de routing del tick usan la resolución stateful al
sincronizar destinos. Esto conecta los muelles múltiples restaurados desde SAV
con la ruta efectiva de barcos activos sin cambiar trenes, carretera, aire ni
los callers legacy. Core queda en 2427 pasadas y 1 ignorada; cliente en 1387
pasadas y 2 ignoradas, con Clippy estricto y formato verdes. #567 sigue abierta
por los puntos de selección explícita y callbacks navales restantes, además de
la aceptación visual manual bajo Weston; #326 permanece abierta.

Actualización #326/#567-SHIP-DOCK-RESYNC-CALLERS (2026-09-11, `2d3a29aa`):
las resincronizaciones posteriores a descarga, reversión PBS, mantenimiento,
órdenes compartidas, comandos de flota y reconciliación de vehículos SAV ya no
pueden sobrescribir el destino multi-muelle con la API legacy cuando disponen
de `GameState`. La cobertura queda integrada en el core completo
(`2427 passed; 0 failed; 1 ignored`) y cliente (`1387 passed; 0 failed; 2
ignored`), con Clippy estricto, formato y diff limpios. #567 sigue abierta por
`station_to_join`, callbacks/pathfinding naval restantes y validación visual
manual bajo Weston; #326 permanece abierta.

Actualización #567-SHIP-DOCK-MIXED-SAV (2026-09-11, `e261921c`): el importador
ahora reconstruye la huella de muelles cuando una fila `STNN` combina
`FACIL_DOCK` con tren, bus o aeropuerto; `dock_station_tiles` filtra las
piezas raw `StationType::Dock` y ya no descarta esa geometría sólo porque
`StopKind` conserve otra facilidad principal. Oil Rig mantiene su tratamiento
especial y no se convierte en un muelle de dos piezas. Se agregó una regresión
SAV con ancla ferroviaria y dos muelles separados que comparten `MAP2 StationID`.
Core queda en `2428 passed; 0 failed; 1 ignored` y cliente en
`1387 passed; 0 failed; 2 ignored`, con Clippy estricto, formato y diff limpios.
#567 sigue abierta por la máscara de facilidades efectiva para servicio naval,
`station_to_join`, callbacks/pathfinding y aceptación visual manual bajo
Weston; #326 permanece abierta.

Actualización #567-SHIP-DOCK-FACILITY-SERVICE (2026-09-11, `bf334130`):
`Station` conserva ahora el byte nativo `STNN.facilities`; una fila importada
con tren + muelle puede aceptar trenes y barcos aunque `StopKind` mantenga la
facilidad principal ferroviaria. El escritor SAV vuelve a emitir la máscara
completa, mientras estaciones runtime y JSON legacy derivan el valor desde
`StopKind`. Se agregaron regresiones de importación y serialización. Core queda
en `2429 passed; 0 failed; 1 ignored` y cliente en
`1387 passed; 0 failed; 2 ignored`, con Clippy estricto, formato y diff limpios.
#567 sigue abierta por las comprobaciones físicas/carga multi-modal, selección
`station_to_join`, callbacks/pathfinding naval y aceptación visual manual bajo
Weston; #326 permanece abierta.

Actualización #567-SHIP-DOCK-PHYSICAL-SERVICE (2026-09-11, `a3a1be1e`): la
comprobación física de servicio naval recorre todas las piezas de agua de los
muelles unidos y la carga puede localizar un barco importado desde su tesela
de amarre aunque el índice cubra sólo `MP_STATION`. Las estaciones mixtas
aceptan también carga de pasajeros por su facilidad Dock; las órdenes y el
estado operacional resuelven la entidad por toda su cobertura. Se agregaron
regresiones para ambos muelles y para el fallback de SAV. Core queda en
`2431 passed; 0 failed; 1 ignored` y cliente en `1387 passed; 0 failed; 2
ignored`, con Clippy estricto, formato y diff limpios. #567 sigue abierta por
`station_to_join`, pathfinder/callbacks navales restantes y aceptación visual
manual bajo Weston; #326 permanece abierta.

Actualización #567-SHIP-DOCK-EXPLICIT-JOIN (2026-09-11, `f77aa520`): el
comando de muelle incorpora la variante reproducible
`PlaceDockAtStation { origin, dir, station_to_join }`, equivalente al
`CmdBuildDock` nativo con `station_to_join`. La validación resuelve el
`StationID` contra una estación propia que conserva una huella Dock real,
respeta `distant_join_stations` y rechaza IDs ambiguos o inexistentes antes de
limpiar objetos, modificar el mapa o cobrar. La búsqueda automática también
puede reutilizar una estación intermodal con facilidad naval. Se agregaron
regresiones para unión distante y rechazo atómico. Core queda en
`2433 passed; 0 failed; 1 ignored` y cliente en `1387 passed; 0 failed; 2
ignored`, con Clippy estricto, formato y diff limpios. #567 sigue abierta por
el selector de estación en toolbar/preview, callbacks y pathfinding navales y
la aceptación visual manual bajo Weston; #326 permanece abierta.

Actualización #567-SHIP-DOCK-EXPLICIT-JOIN-UI (2026-09-11, `8307a604`): el
panel Station View ofrece `Muelle+` sólo para estaciones que conservan
facility Dock y una huella física naval; fija el `StationID` nativo, cambia al
grupo Agua y emite `PlaceDockAtStation`. El preview Bevy consulta el mismo
comando, por lo que la validez visual refleja la regla de unión distante y no
vuelve a la asociación automática. Se agregó una regresión del constructor de
comandos. Core queda en `2433 passed; 0 failed; 1 ignored` y cliente en
`1388 passed; 0 failed; 2 ignored`, con Clippy estricto, formato y diff
limpios. #567 sigue abierta por callbacks/pathfinding navales y aceptación
visual manual bajo Weston; #326 permanece abierta.

Actualización #567-SHIP-DOCK-PATH-ALTERNATES (2026-09-11, `3e321177`): el
resolver expone todos los `DockingTile` físicos de una estación naval unida y
el routing prueba los amarres alternativos cuando el más cercano no tiene una
ruta navegable. Se elige la ruta alcanzable más corta con desempate estable por
distancia y coordenadas; una regresión cubre un amarre separado por altura sin
esclusa y un segundo muelle conectado. Core queda en
`2434 passed; 0 failed; 1 ignored` y cliente en `1388 passed; 0 failed; 2
ignored`, con Clippy estricto, formato y diff limpios. #567 sigue abierta por
callbacks navales y aceptación visual manual bajo Weston; #326 permanece
abierta.

Actualización #567-SHIP-DEPOT-AUTO-SERVICE (2026-09-11, `ceb7a450`): el
servicio automático naval ahora busca depósitos propios dentro de
`MAX_SHIP_DEPOT_SEARCH_DISTANCE = 80`, compara `DistanceSquare` con desempate
estable y exige una ruta navegable desde la cuenca actual. El barrido económico
inserta la orden `Depot { stop: false }` sólo para barcos primarios que necesitan
servicio y cuando la compañía tiene habilitado `servint_ships`; depósitos
rivales y cuencas aisladas quedan fuera. Se agregaron regresiones de propietario,
límite geométrico, conectividad y la inserción de la orden. Core queda en
`2437 passed; 0 failed; 1 ignored` y cliente en `1388 passed; 0 failed; 2
ignored`, con Clippy estricto, formato y diff limpios. La aceptación visual
manual bajo Weston sigue pendiente. #567 sigue abierta por callbacks navales
restantes y validación visual; #326 permanece abierta.

Actualización #567-SHIP-DOCK-ROUTING-COST (2026-09-11, `647b4502`): el
routing naval ya no conserva automáticamente el amarre geométricamente más
cercano cuando la estación tiene varios `DockingTile` elegibles. Evalúa las
rutas navegables de toda la huella física y selecciona la de menor longitud,
con desempate estable por distancia y coordenadas; para una estación con un
solo candidato conserva el camino genérico. Se agregó una regresión con un
amarre cercano alcanzable pero bloqueado por un rodeo más largo. Core queda en
`2438 passed; 0 failed; 1 ignored` y cliente en `1388 passed; 0 failed; 2
ignored`, con Clippy estricto, formato y diff limpios. #567 sigue abierta por
callbacks navales restantes y aceptación visual manual bajo Weston; #326
permanece abierta.

Actualización #567-SHIP-SERVICE-INTERVAL-DEFAULTS (2026-09-11, `64489b34`):
los defaults nativos de mantenimiento quedan diferenciados por clase:
trenes y carretera `150` días, aeronaves `100` y barcos `360`. Las compañías
nuevas reciben esos valores, los saves sin las claves antiguas los recuperan
mediante defaults de serde y un `0` explícito continúa desactivando el
servicio automático. `Vehicle::new` también inicializa el intervalo según su
tipo, evitando que aeronaves y barcos hereden siempre `150`. Se agregaron
regresiones de compañía, compatibilidad de carga y constructor por clase.
Core queda en `2441 passed; 0 failed; 1 ignored` y cliente en
`1388 passed; 0 failed; 2 ignored`, con Clippy estricto, formato y diff
limpios. #567 sigue abierta por callbacks navales restantes y aceptación
visual manual bajo Weston; #326 permanece abierta.

Actualización #567-SHIP-PHYSICAL-GRAPHICAL-HEADING (2026-09-11, `637ef813`):
la simulación naval separa el rumbo físico (`direction`) de la orientación
gráfica persistida (`ship_rotation`) como `ShipController`: un giro amplio
detiene el movimiento y avanza el sprite un paso de 45° cada 8 ticks. Las
curvas de hasta 45° sincronizan ambas orientaciones. `CmdBuildShip` normaliza
cualquier sección recibida a `GetShipDepotNorthTile`, inicializa rumbo,
rotación, centro subtesela y track; el render y el prisma global de Bevy usan
la rotación gráfica, evitando saltos de sprite durante el giro. Se agregaron
regresiones para los cuatro ejes de depósito, giro sobre el lugar y render de
orientación separada. Core queda en `2445 passed; 0 failed; 1 ignored` y
cliente en `1388 passed; 0 failed; 2 ignored`, con formato, Clippy estricto
de librería/binario y diff limpios. #567 sigue abierta por callbacks navales
restantes y aceptación visual manual bajo Weston; #326 permanece abierta.

Actualización #567-SHIP-DEPOT-RUNTIME-STATE (2026-09-11, `640bb8e9`): el
runtime naval mantiene el contrato raw de `Ship::state`: los barcos nuevos y
los que llegan al centro del depósito quedan en `TRACK_BIT_DEPOT`, al salir
recuperan el eje de navegación y el rumbo/orientación nativos, y cada avance
ordinario vuelve a persistir sus track bits. Los barcos importados con estado
antiguo `0` se normalizan de forma compatible; el comando Arrancar también
reconstruye el estado del depósito antes de despachar la ruta. Se agregaron
regresiones para las cuatro orientaciones de salida y para llegada, espera y
reanudación con la siguiente orden. Core queda en `2447 passed; 0 failed; 1
ignored` y cliente en `1388 passed; 0 failed; 2 ignored`, con formato,
Clippy estricto de librería/binario y diff limpios. #567 sigue abierta por
callbacks y pathfinding navales restantes y aceptación visual manual bajo
Weston; #326 permanece abierta.

Actualización #567-SHIP-DEPOT-MOUTH-OCCUPANCY (2026-09-11, `41fe30be`): la
salida de depósitos navales ahora replica la espera de `CheckShipStayInDepot`:
un barco que conserva `TRACK_BIT_DEPOT` no inicia su salida mientras otro
barco ocupa la misma huella canónica y tiene `cur_speed != 0`. La comprobación
acepta las dos secciones físicas del depósito, deja pasar barcos detenidos y
se ejecuta antes del controlador de movimiento para que el orden de la flota
sea determinista. Se agregó una regresión de espera, liberación y separación
de boca. Core queda en `2448 passed; 0 failed; 1 ignored` y cliente en
`1388 passed; 0 failed; 2 ignored`, con formato, Clippy estricto de
librería/binario y diff limpios. #567 sigue abierta por callbacks y
pathfinding navales restantes y aceptación visual manual bajo Weston; #326
permanece abierta.

Actualización #567-SHIP-DEPOT-OPPOSITE-EXIT (2026-09-11, `a3db8ce0`): la salida
naval del depósito consulta el primer tramo de la ruta antes de fijar el rumbo,
replicando la decisión de `YapfShip::CheckShipReverse` cuando el camino usa la
sección opuesta de la huella. En ese caso invierte `direction`,
`ship_rotation` y el eje raw antes de liberar el barco; la salida normal y los
barcos sin un primer tramo válido conservan la orientación de la boca. Se agregó
una regresión con una ruta que sólo puede comenzar por la sección opuesta. Core
queda en `2450 passed; 0 failed; 1 ignored` y cliente en `1388 passed; 0 failed;
2 ignored`, con formato, `diff --check` y Clippy estricto del binario cliente
limpios. El barrido `core --all-targets` sigue exponiendo 65 advertencias
preexistentes fuera de esta etapa. #567 sigue abierta por callbacks navales,
pathfinding de trackdirs y aceptación visual manual bajo Weston; #326 permanece
abierta.

Actualización #567-SHIP-REVERSE-BLOCKED-TRACK (2026-09-11, `4a8c36dd`): el
controlador naval replica el fallback de `ReverseShip` cuando la ruta deja de
ser navegable por una modificación del mapa, una conexión de agua inválida,
una ruta desfasada o una combinación de track sin subcoordenada válida. Invierte
el rumbo físico, detiene el barco, conserva `ship_rotation` para animar el
giro sobre el lugar y limpia la ruta para que el planificador la reconstruya.
Se agregó una regresión que transforma en tierra la siguiente tesela durante
el avance. Core queda en `2449 passed; 0 failed; 1 ignored` y cliente en
`1388 passed; 0 failed; 2 ignored`, con formato, Clippy estricto de
librería/binario y diff limpios. #567 sigue abierta por callbacks y
pathfinding navales restantes y aceptación visual manual bajo Weston; #326
permanece abierta.

Actualización #329/#567-SHIP-ACCELERATION (2026-09-11, `086e1c3c`): el parser
Action0 conserva la propiedad naval `0x24` (`ship_acceleration`) y el catálogo
la propaga a la compra de barcos. `ShipAccelerate` deja de usar siempre `+1` y
aplica la aceleración persistida, con `1` como fallback para saves antiguos.
Se agregaron regresiones de parser→catálogo y de movimiento con aceleración
personalizada. Core queda en `2453 passed; 0 failed; 1 ignored` y cliente en
`1388 passed; 0 failed; 2 ignored`, con formato, `git diff --check` y Clippy
estricto limpios. #329/#567 siguen abiertas por callbacks, propiedades
navales restantes y aceptación visual manual bajo Weston; #326 permanece
abierta.

Actualización #329/#567-SHIP-REFITTABLE (2026-09-11, `8b9a578c`): Action0
naval `0x09` deja de descartarse. El parser conserva el indicador de
refitabilidad, el catálogo lo propaga con `true` como compatibilidad para
vanilla/saves antiguos, y las APIs de refit ya no ofrecen cargos cuando el GRF
declara `0`. Se agregó una regresión parser→catálogo para las rutas con y sin
catálogo de cargos. Core queda en `2455 passed; 0 failed; 1 ignored` y cliente
en `1388 passed; 0 failed; 2 ignored`, con formato, `git diff --check` y
Clippy estricto limpios. #329/#567 siguen abiertas por callbacks y
propiedades navales restantes, y por aceptación visual manual bajo Weston;
#326 permanece abierta.

Actualización #329/#567-SHIP-LEGACY-REFIT-MASK (2026-09-11, `47a89b38`): el
parser Action0 conserva la máscara histórica naval `0x11` y la aplicación la
traduce desde los índices locales del GRF a la máscara global de cargos,
equivalente a `TranslateRefitMask` nativo, antes de combinarla con las clases
y las listas CTT. Se agregó una regresión que lleva los bits locales de Oil y
Goods hasta `EngineDef` y verifica los cargos refitables resultantes. Core
queda en `2454 passed; 0 failed; 1 ignored` y cliente en `1388 passed; 0
failed; 2 ignored`, con formato, `git diff --check` y Clippy estricto limpios.
#329/#567 siguen abiertas por callbacks y propiedades navales restantes, y
por aceptación visual manual bajo Weston; #326 permanece abierta.

Actualización #329/#567-SHIP-VARIANTS (2026-09-11, `3f99efd2`): Action0 naval
`0x20` ya conserva el ID local del motor padre, lo resuelve al ID global cuando
todo el stack está materializado y elimina enlaces que formen ciclos, igual que
`FinaliseEngineArray` nativo. La consulta del catálogo de compra mantiene cada
padre delante de sus variantes directas, respetando el orden elegido para los
hermanos. La regresión integra dos barcos del mismo GRF y verifica el enlace y
el orden final. Core queda en `2460 passed; 0 failed; 1 ignored` y cliente en
`1388 passed; 0 failed; 2 ignored`, con formato, `git diff --check`, checker de
paridad y Clippy estricto limpios. #329/#567 siguen abiertas por callbacks,
propiedades navales y aceptación visual manual bajo Weston; #326 permanece
abierta.

Actualización #329/#567-SHIP-EXTRA-FLAGS (2026-09-11, `e6ee4e0b`): Action0
naval `0x21` ya lee y conserva el `DWord` nativo en `ParsedVehicleMeta` y
`EngineDef.extra_flags`, incluyendo su propagación desde un GRF sintético
hasta el catálogo. Los flags `NoNews`, `NoPreview`, `JoinPreview` y
`SyncReliability` siguen sin consumidor local equivalente, por lo que esta
etapa preserva el contrato de datos y no simula efectos. Core queda en
`2461 passed; 0 failed; 1 ignored` y cliente en `1388 passed; 0 failed; 2
ignored`, con formato, diff, checker de paridad y Clippy estricto limpios.
#329/#567 continúan abiertas por la semántica runtime restante, callbacks y
aceptación visual manual bajo Weston; #326 permanece abierta.

Actualización #329/#567-SHIP-SPRITE-INDEX (2026-09-11, `09a15a73`): Action0
naval `0x08` ya normaliza el índice de sprite como OpenTTD, lo propaga al
catálogo y lo copia al `Vehicle::native_sprite_num` que ya participa del
round-trip SAV. La preview de compra y las capas fallback de Bevy seleccionan
el conjunto MPS/Oil/Coal/Ferry desde ese índice; `0xFF` conserva la marca
custom `0xFD` y cede prioridad a las vistas Action1/2 disponibles. El
fallback al `original_image_index` nativo cuando no existen vistas custom aún
no está modelado. Core queda en `2462 passed; 0 failed; 1 ignored` y cliente
en `1389 passed; 0 failed; 2 ignored`, con formato, diff y Clippy estricto
limpios. #329/#567 siguen abiertas por esa semántica restante, callbacks y
aceptación visual manual bajo Weston; #326 permanece abierta.

Actualización #329/#567-SHIP-SYNC-RELIABILITY (2026-09-11, `97b0e4d4`): el
consumidor naval de `Action0 0x21` ya aplica `SyncReliability` al resolver la
cadena `variant_parent_id`. La compra de barcos, sus piezas articuladas y el
autoreemplazo inicializan fiabilidad, decaimiento y vida útil desde el motor
padre, con fallback seguro para enlaces ausentes o cíclicos; los saves cargados
siguen conservando los valores persistidos. Se agregaron regresiones para el
padre sincronizado, enlace ausente y ciclo. Core queda en `2465 passed; 0
failed; 1 ignored`; Clippy estricto, formato y `diff --check` están limpios.
#329/#567 continúan abiertas por `NoNews`, `NoPreview`, `JoinPreview`, callbacks
navales, propiedades restantes y aceptación visual manual bajo Weston; #326
permanece abierta.

Actualización #329/#567-SHIP-SYNC-SERVICE (2026-09-11, `d5786d15`): el catálogo
activo ya acompaña la llegada y el cierre de carga de trenes, carretera y barcos,
además de las esperas tempranas de horario. El servicio en depósito vuelve a
resolver la fuente `variant_parent_id` cuando el motor tiene
`SyncReliability`, restaurando fiabilidad, decaimiento y vida útil del padre sin
perder el reset normal de averías; las APIs legacy sin catálogo mantienen el
fallback vanilla. Core queda en `2466 passed; 0 failed; 1 ignored` y cliente en
`1390 passed; 0 failed; 2 ignored`, con formato, `diff --check` y Clippy
estricto limpios. #329/#567 continúan abiertas por `NoNews`, `NoPreview`,
`JoinPreview`, callbacks navales, propiedades restantes y aceptación visual
manual bajo Weston; #326 permanece abierta.

Actualización #329/#567-SHIP-ORIGINAL-SPRITE-FALLBACK (2026-09-11, `d4998002`):
`EngineDef` conserva ahora `original_image_index`, calculado desde los once
slots navales vanilla que OpenTTD usa como base antes de aplicar Action0/1/2.
Cuando un barco custom `0xFD` no resuelve una vista Action1/2 o callback, el
renderer y la preview de compra de Bevy recuperan esa familia base en vez de
forzar MPS; índices inválidos siguen cayendo de forma determinista a MPS. Se
agregaron regresiones de tabla, materialización del catálogo y selección
visual. Core queda en `2468 passed; 0 failed; 1 ignored` y cliente en `1392
passed; 0 failed; 2 ignored`, con formato, `diff --check` y Clippy estricto
limpios. #329/#567 continúan abiertas por `NoNews`, `NoPreview`,
`JoinPreview`, callbacks navales restantes y aceptación visual manual bajo
Weston; #326 permanece abierta.

Actualización #329/#567-VEHICLE-NO-DEFAULT-CARGO-MULTIPLIER (2026-09-11,
`820174d8`): Action0 conserva el bit 5 de `EngineMiscFlag` para trenes,
carretera, barcos y aeronaves, lo propaga a `EngineDef` con default compatible
para JSON anterior y permite que CB15 controle también la capacidad del cargo
por defecto cuando `NoDefaultCargoMultiplier` está activo. La regresión cubre
parser y catálogo de las cuatro familias, además de la selección runtime de
CB15. Core queda en `2474 passed; 0 failed; 1 ignored` y cliente en `1392
passed; 0 failed; 2 ignored`, con Clippy estricto, formato y `diff --check`
limpios. #329/#567 siguen abiertas por subtipos completos, capacidad secundaria
de aeronaves, balanceo de consist, APIs legacy sin catálogo y aceptación visual
manual bajo Weston; #326 permanece abierta.

Actualización #329/#567-VEHICLE-ENGINE-FLAGS (2026-09-11, `54545c37`): las
propiedades DWORD de flags adicionales ya se leen y llegan al
catálogo para trenes (`0x30`), carretera (`0x27`), barcos y aeronaves (`0x21`).
La máscara misc separada conserva `NoBreakdownSmoke` (bit 6) en las cuatro
familias. El puente de eventos del cliente mantiene el sonido de avería y
suprime únicamente `EV_BREAKDOWN_SMOKE` cuando corresponde. La regresión cubre
parser, materialización del catálogo y el consumidor FX; `NoNews`, `NoPreview` y
`JoinPreview` siguen preservados sin efecto porque aún falta el ciclo runtime de
disponibilidad/previews. Core queda en `2477 passed; 0 failed; 1 ignored` y
cliente en `1393 passed; 0 failed; 2 ignored`, con Clippy de producción,
formato, `diff --check` y `parity-docs` limpios. #329/#567 siguen abiertas.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-CAPACITY (2026-09-11,
`ca8ce2c1`): la propiedad Action0 de aeronaves `0x11` (BYTE) ya se conserva
como `EngineDef.mail_capacity`, llega al catálogo NewGRF y se muestra junto a
la capacidad de pasajeros en la ventana de compra. El alcance no simula todavía
la unidad sombra/articulada de correo: faltan su creación al comprar, el
balanceo durante refit/autoreplace y su persistencia SAV. Core queda en `2478
passed; 0 failed; 1 ignored` y cliente en `1394 passed; 0 failed; 2 ignored`,
con Clippy de producción, formato, `diff --check` y `parity-docs` limpios.
#329/#567 siguen abiertas.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-SHADOW-SAV (2026-09-11,
`caa9ccb4`): el escritor `VEHS` ya reconstruye la unidad auxiliar que OpenTTD
espera detrás de cada aeronave. La sombra declara `CargoType::Mail` y recibe
`EngineDef.mail_capacity` en `cargo_cap`, sin mezclarlo con la capacidad de
pasajeros del primario; la cadena ala fija+sombra o helicóptero+sombra+rotor se
mantiene intacta. El modelo `Vehicle` todavía no simula una unidad secundaria,
por lo que siguen pendientes su creación al comprar, balanceo durante
refit/autoreplace y rehidratación de la sombra desde SAV. Core queda en `2478
passed; 0 failed; 1 ignored` y cliente en `1394 passed; 0 failed; 2 ignored`,
con Clippy de producción, formato y `diff --check` limpios. #329/#567 siguen
abiertas.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-STATE (2026-09-11,
`c76ef972`): la capacidad secundaria ahora queda asociada al primario como
metadata opcional compatible con JSON anterior. La compra y el autoreemplazo
la inicializan desde el motor efectivo; el parser SAV sigue `next` hasta la
fila `AIR_SHADOW` y la recupera, y el escritor la prioriza al reexportar. Esto
conserva el dato sin inventar una segunda entidad que alteraría órdenes, FTA o
el pool de carga. Continúan pendientes la unidad secundaria real, la carga y
el balanceo durante refit/autoreplace. Core queda en `2479 passed; 0 failed; 1
ignored` y cliente en `1394 passed; 0 failed; 2 ignored`, con Clippy de
producción, formato y `diff --check` limpios. #329/#567 siguen abiertas.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-REFIT (2026-09-11,
`d34a0e0e`): la capacidad secundaria de correo ahora se recalcula al comprar,
refitar en hangar o estación, aplicar un autorefit de orden y autoreemplazar.
La regla sigue `Engine::DetermineCapacity`: sólo los cargos de clase pasajeros
conservan la capacidad Action0 `0x11`; correo y las demás clases dejan la sombra
en cero, mientras que un cargo `NewGRF` con clase pasajeros conserva el valor.
También se consulta `CB36` para la propiedad `0x11` y el fallback SAV respeta el
tipo de cargo. La sombra continúa siendo metadata/exportación, no una segunda
`Vehicle` con pool de carga propio; #329/#567 siguen abiertas. Core queda en
`2480 passed; 0 failed; 1 ignored` y cliente en `1394 passed; 0 failed; 2
ignored`, con Clippy estricto, formato y `diff --check` limpios.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-REFIT-PERSISTENCE (2026-09-11,
`bfcbc187`): `sync_cargo_from_packets()` y `clear_cargo()` conservan ahora el
tipo de carga elegido por refit en aeronaves cuando no quedan paquetes. Así,
un avión refitado a correo no vuelve silenciosamente a pasajeros durante el
siguiente tick o después de descargar; la capacidad secundaria permanece en
cero para correo y vuelve a `0x11` al retornar a una carga de clase pasajeros.
La sombra sigue siendo metadata/exportación y no una segunda `Vehicle`; #329/#567
continúan abiertas. Core queda en `2481 passed; 0 failed; 1 ignored`, con
Clippy estricto, formato y `diff --check` limpios.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-CARGO-ROUNDTRIP (2026-09-11,
`0e094600`): el contador `cargo_count` de `AIR_SHADOW` ya se conserva junto a
`cargo_cap` al importar y exportar `VEHS`; el `next` del primario vuelve a
asociar ambos valores sin contaminar la carga principal. Los cuatro caminos de
refit (hangar, estación, autorefit y autoreemplazo) aplican la poda nativa del
correo a la nueva capacidad, evitando reexportar carga imposible después de un
refit a una clase no pasajera. Sigue pendiente materializar la segunda
`VehicleCargoList` y actualizar ese contador durante carga/descarga real.
Core queda en `2481 passed; 0 failed; 1 ignored` y cliente en `1394 passed;
0 failed; 2 ignored`, con Clippy estricto, formato y `diff --check` limpios;
#329/#567 continúan abiertas.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-PACKET-ROUNDTRIP (2026-09-11,
`bf7167cf`): el primario de aeronave conserva ahora una `VehicleCargoList`
separada para la carga de `AIR_SHADOW`. Sus paquetes se agregan al pool `CAPA`,
se enlazan desde `VEHS.common.cargo.packets` de la sombra y se rehidratan con
origen, ruta, edad y feeder al importar; el contador escalar queda derivado de
la lista cuando existe. El refit trunca esa lista conforme a la nueva
capacidad, igual que `Aircraft::Next()->cargo.Truncate()`. Sigue pendiente usar
esta lista en el ciclo de estación (carga, descarga, pagos y trasbordos) y
materializar la entidad FTA separada; #329/#567 continúan abiertas. Core queda
en `2481 passed; 0 failed; 1 ignored` y cliente en `1394 passed; 0 failed; 2
ignored`, con Clippy estricto, formato y `diff --check` limpios.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-STATION-LOAD (2026-09-11): la
lista secundaria de correo ya participa en la fase de carga de estación y en
el envejecimiento del reloj del avión. Respeta capacidad `0x11`, rating,
reservas y consumo de stock; conserva `NewCargo`, `CargoTaken`, next-hop y
contadores de carga sin tocar el hold primario de pasajeros. Sigue pendiente
la descarga con pagos/trasbordos y la entidad FTA separada; #329/#567 continúan
abiertas. Core queda en `2483 passed; 0 failed; 1 ignored` y cliente en `1394
passed; 0 failed; 2 ignored`, con Clippy estricto, formato y `diff --check`
limpios.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-STATION-UNLOAD (2026-09-11): la
lista secundaria de correo ya participa en la descarga gradual de estación.
Usa la aceptación y el `Stage` de correo, conserva next-hop, origen, edad y
feeder, liquida `CargoPayment` y la participación feeder, actualiza monitor,
ingresos y link graph, y reintroduce los paquetes transferidos en la cola de la
estación. La ventana de descarga sólo termina cuando sale el último slice de
`AIR_SHADOW`; la lista también participa en `Empty` y en la purga de pagos.
La entidad FTA separada, sus reservas/reparto nativos y la validación visual y
runtime restante siguen pendientes; #329/#567 continúan abiertas. Core queda
en `2485 passed; 0 failed; 1 ignored` y cliente en `1394 passed; 0 failed; 2
ignored`, con Clippy estricto, formato y `diff --check` limpios.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-STATION-TRANSFER (2026-09-11):
el correo secundario puede atravesar una estación con orden `Transfer`, volver
a la cola de `StationCargoList` sin ingreso final y conservar `first_station`
al recargarse en el avión. La regresión cubre el ciclo descarga → espera →
recarga sin mezclar el hold principal de pasajeros; la entidad FTA separada,
sus reservas/reparto nativos y la validación visual y runtime restante siguen
pendientes, por lo que #329/#567 continúan abiertas. Core queda en `2486
passed; 0 failed; 1 ignored` y cliente en `1394 passed; 0 failed; 2 ignored`,
con Clippy estricto, formato y `diff --check` limpios.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-AGE-PERIOD (2026-09-11): el
parser de aeronaves ya consume Action0 `0x1C` con el ancho nativo WORD y
propaga el período al catálogo `EngineDef`. La regresión cubre tanto la lectura
directa como la instalación de un motor NewGRF; la sombra todavía comparte el
reloj del primario y quedan pendientes su contador/período FTA independiente,
por lo que #329/#567 continúan abiertas. Core queda en `2486 passed; 0 failed;
1 ignored` y cliente en `1394 passed; 0 failed; 2 ignored`, con Clippy
estricto, formato y `diff --check` limpios.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-AGE-COUNTER (2026-09-11): el
correo de `AIR_SHADOW` mantiene ahora una cuenta atrás independiente de la
bodega primaria. Ambos relojes usan el período efectivo del motor como
fallback, pero una sombra cargada puede envejecer sin que envejezca el hold
principal. La cuenta se exporta en `AIR_SHADOW.common.cargo_age_counter` y se
recupera mediante `next` al importar SAV. Sigue pendiente resolver el período
específico de la sombra/FTA y materializar la entidad nativa separada; #329/#567
continúan abiertas. Core queda en `2487 passed; 0 failed; 1 ignored` y cliente
en `1394 passed; 0 failed; 2 ignored`, con Clippy estricto, formato y
`diff --check` limpios.

Actualización #329/#567-VEHICLE-AIRCRAFT-MAIL-AGE-PERIOD-CB36 (2026-09-11):
el período de envejecimiento de `AIR_SHADOW` ya se resuelve como en
`UpdateAircraftCache`: `CB36` consulta la propiedad `0x1C` sobre la vista de
correo de la sombra y su resultado se mantiene en un caché separado. El
período primario y el secundario pueden ser cero o distintos, y la evaluación
restaura la carga principal después del callback. La entidad FTA separada y
sus scopes/estado propios siguen pendientes; #329/#567 continúan abiertas.
Core queda en `2488 passed; 0 failed; 1 ignored` y cliente en `1394 passed; 0
failed; 2 ignored`, con Clippy estricto, formato y `diff --check` limpios.

Corrección #326/#567-BUOY-GLOBAL-SORT (2026-09-12): la boya ahora conserva
su producer `TILE_SEQ_LINE(4, -1, 0, 0, 0, 0, SPR_IMG_BUOY)` como parent
sortable del compositor Bevy. La caja de extensión cero y su clave de
inserción se traducen a coordenadas mundiales sin inflarla a una tesela,
por lo que un barco o una estructura vecina vuelve a poder taparla con el
mismo criterio que `ViewportSortParentSprites`. La regresión cubre la caja
literal y el spawn ECS junto con el suelo de agua. #326/#567 continúan
abiertas por los producers y callbacks navales restantes, clipping, framebuffer
y la aceptación raster completa.

Corrección #326/#567-BUOY-CANAL-FEATURE (2026-09-12): el producer de boya ya
recibe el catálogo de canales del estado y resuelve `CF_BUOY` mediante el
contexto Action2/variables de la tesela. Las vistas y callbacks de un Canal o
NewGRF pueden sustituir el sprite de `SPR_IMG_BUOY`; cuando no hay una vista
usable se conserva el fallback OpenGFX vanilla. La sustitución sólo cambia la
imagen y sus offsets NFO: el parent mantiene la línea `TILE_SEQ_LINE` de
extensión cero, su depth global y la clave de inserción. La regresión cubre el
override de catálogo y la caja sortable; #326/#567 continúan abiertas por los
producers navales restantes, clipping, framebuffer y la aceptación raster
completa.

Corrección #326-NEWGRF-OBJECT-FOUNDATIONS (2026-09-13): los objetos NewGRF
inclinados consultan ahora `ObjectFlag::HasNoFoundation`, aplican
`FlatteningFoundation` cuando corresponde y usan la cota nivelada para el
ground, las entradas `BUILD` y las vistas de fallback. El ground se vincula al
último parent de la fundación cuando OpenTTD lo deja activo; con
`HasNoFoundation` conserva la pendiente y no crea ese parent. La regresión ECS
cubre `SLOPE_W` en ambas variantes.

Corrección #326-NEWGRF-OBJECT-ACTION5-FOUNDATIONS (2026-09-13): la ruta
genérica de objetos NewGRF recibe ahora la tabla Action5 de fundaciones activa y
la caché compartida del runtime. Los bloques virtuales de
`FlatteningFoundation` se materializan con su slot, offsets y textura custom
cuando el save los provee; si falta el slot, el fallback queda explícito y
trazable. La regresión ECS usa el bloque 3 (`sprite_id` 5471, slot 58) sobre
una pendiente y comprueba la imagen materializada en el parent sortable. Siguen
pendientes callbacks/layouts/children dinámicos completos y la aceptación
raster sobre saves reales; #326 continúa abierta.

Corrección #326-NEWGRF-OBJECT-ORPHAN-CHILD-GROUND (2026-09-13): un child de
`TileLayout` que aparece antes de cualquier parent visible sigue ahora la
regla de `DrawCommonTileSeq`: conserva su ancla screen-space, pero entra al
ground pass de la tesela mediante `DrawGroundSprite`. Así no puede adelantarse
artificialmente a una fila diagonal por usar profundidad sortable. La regresión
ECS cubre un child huérfano y verifica su profundidad junto al ground; los
children posteriores a un parent mantienen el contrato sortable existente.

Corrección #326-CLEAR-GROUND-DENSITY (2026-09-13): el renderer deja de convertir
`m5 == 0` en césped denso. OpenTTD usa los dos bits bajos de `m5` literalmente
(`GetClearDensity`): una tesela clara cargada desde SAV con densidad cero emite
`SPR_FLAT_BARE_LAND` (`3924`), mientras que la generación de mundo inicializa
explícitamente densidad tres. La traza completa de
`mvp_openttd_ship.sav` (64×64) vuelve a coincidir en `(2,2)` y en las 4082
selecciones de `3924`; antes la candidata emitía `3981`. La preview sin tesela
mantiene el default visual de césped pleno. #326 sigue abierta por composición
global y aceptación raster de las familias restantes.

Evidencia #267/#326-SHIP-DEPOT-REAL-FIXTURE (2026-09-13):
`mvp_openttd_ship.sav` ahora contiene un `DEPT` y una huella naval real de dos
teselas creada por `PlaceShipDepotDir`, además del barco y el muelle que ya
ejercitaba. OpenTTD acepta el save; en la traza completa de 64×64 las 3 capas
`ship-depot`, sus 2 fondos de agua y sus IDs, geometrías, paletas y orden
relativo coinciden con la referencia. Esto cubre la evidencia que faltaba para
el depósito naval, pero no cierra #326: siguen pendientes la aceptación raster
amplia y otras familias/callbacks NewGRF.

Corrección #326-RAIL-FIXTURE-VALID-TYPE (2026-09-13): las fixtures visuales
derivadas de `tiny_state` ya no arrastran `m8=0x1234` en la tesela ferroviaria
de diagnóstico. Ese valor era válido para probar round-trip de bytes, pero
OpenTTD lo interpretaba como un `RailType` no definido (`0x34`) y producía el
sprite espurio `20` en `(10,20)`. Con RailType normal explícito, la traza
completa de `mvp_openttd_ship.sav` queda en 4104/4104 selecciones, 4104/4104
órdenes relativas y la familia `rail-track` pasa 2/2 con geometría exacta.
La diferencia anterior no era un fallo del renderer; #326 sigue abierta por
la cobertura raster y las familias aún no instrumentadas.

Corrección #326-CLEAN-VIEWPORT-SORT (2026-09-13): el sorter de parents ya no
reserva slots para cuerpos ni unidades de vehículos durante una captura
`OPENTTDRS_MAP_SHOT_CLEAN=1`. OpenTTD los omite antes de
`ViewportSortParentSprites`; ocultarlos después del sort podía desplazar la
profundidad de edificios e infraestructura aunque los sprites no llegaran al
framebuffer. El identificador reservado `0xFFFE0000` queda compartido entre
spawner y sorter, y una partida normal conserva el stream completo. En
`Kale_TitleGame.sav`, centro `(189,126)`, `1280×720`, `Normal`, la traza limpia
pasó de `1741` parents (`169` de vehículos) a `1572` (`0` de vehículos). Con
la misma referencia OpenTTD 8bpp y candidata WGPU RGBA, los píxeles distintos
bajaron de `97.102/921.600` (`10,536241319 %`) a `94.775/921.600`
(`10,283745660 %`) y el delta medio de canal de `3,746445` a `3,610982`.
Es una corrección acotada del contrato de captura limpia, no paridad de
framebuffer; #326 continúa abierta por composición global, clipping, pivotes,
familias y layouts restantes.

Corrección #326-CLEAN-FULL-ANIMATION (2026-09-13): el perfil de captura limpia
fuerza `full_animation = false`, equivalente a limpiar `DO_FULL_ANIMATION` en
`PrepareCleanWorldScreenshot`. Antes el valor del usuario podía quedar activo
durante la captura; la regresión parte de `true` y verifica que el perfil lo
desactive, mientras el guard restaura el valor original al finalizar. Es una
corrección del contrato determinista de captura; no cierra #326 ni cambia el
perfil persistido del usuario.

Evidencia #326-VIEWPORT-BANDS (2026-09-13): la traza del mismo raster limpio
de `Kale_TitleGame.sav`, centro `(189,126)`, `1280×720` y zoom `Normal`,
confirma que `LargeWorldCallback` de OpenTTD compone la vista en 15 bandas
verticales (`14×204 + 24` píxeles virtuales), con `2374` filas de parents
post-sort. El candidato conserva una única pasada global con `1572` parents;
la selección `world-draw` sigue contenida (`157142/157142`) y los sprites del
depósito naval real permanecen alineados. Las 7 promociones de primer sprite
de secuencias combinadas y las 4 cajas visibles sólo en una banda delimitan la
siguiente subetapa: clipping y composición por banda, no assets navales ni
una nueva issue de depósito. El raster candidato queda en `94775/921600`
píxeles distintos (`10,283745660 %`); #326 continúa abierta.

Corrección #326-RAIL-FENCE-BOUNDS-ORIGIN (2026-09-13): las cercas de vía
aplican ahora el `bounds.origin` de `DrawTrackFence` también a la posición
visual del PNG, igual que `AddSortableSpriteToDraw` antes de ejecutar
`RemapCoords`. Esto alinea las vallas SE/NW y las verticales con sus prismas
sortables; la regresión cubre los offsets `(0,15,0)` y `(8,8,0)`. En la
captura limpia de `Kale_TitleGame.sav` (`189,126`, `1280×720`, `Normal`) el
raster pasó de `94775/921600` a `77258/921600` píxeles distintos
(`10,283745660 %` → `8,383029514 %`) y el delta medio de canal bajó de
`3,610982` a `2,814533`. El trace dejó la caja de la valla presente y no
introdujo bounds candidatos fuera de la referencia; #326 continúa abierta.

Corrección #326-COMBINED-CLIPPING-PROMOTION (2026-09-13): los primeros
`AddCombinedSprite` que quedan fuera del recorte ya publican metadatos de
sprite, bounds, clave de inserción y ordinal de combinación. El sorter puede
promover el primer child visible a parent sin romper el vínculo ECS del resto
del bloque; la regresión conserva la caja `(2720,1968,12)-(2735,1983,59)` y
el orden de las capas. En Kale la cobertura global pasó de 1571 a 1572
parents y la caja del árbol `1649` dejó de faltar; el raster se mantuvo en
`77258/921600` porque la capa ya se rasterizaba con su profundidad histórica.
Las dos bocas ferroviarias que aparecen en bandas distintas siguen pendientes
de un compositor segmentado; no se cierra #326.

Corrección #326-SEGMENTED-TUNNEL-COMBINE (2026-09-14): el frente de túnel
ferroviario marca sus children combinados para separar el slot cuando el PNG
cruza una frontera de banda nativa que la catenaria no alcanza. El parent ECS
original conserva los demás children y el frente sólo se excluye de su ventana
cuando el sorter le asigna el slot independiente. En Kale el trace pasó de
`1572` a `1574` parents y de `2` a `0` cajas de referencia ausentes, incluyendo
las bocas `2370` y `2366`; la captura no cambió (`77258/921600`, delta medio
`2,814533`). #326 sigue abierta por el compositor segmentado general y las
familias de combines que aún no publican este contrato.

Corrección #326-SEGMENTED-BAND-SELECTOR (2026-09-14, `4867aaba`): el sorter
calcula ahora las bandas visibles que cada child combinado aporta por fuera
del parent original y elige el primer child por banda, permitiendo varias
promociones del mismo bloque cuando son necesarias. La selección se deduplica
de forma determinista y las bandas que sólo quedan fuera del viewport no
generan parents espurios. La captura Kale con el producer de túnel vigente
conserva `1574` parents y exactamente el mismo raster (`77258/921600`, delta
medio `2,814533`); la suite del cliente pasa `1532` tests, con 2 ignorados,
y Clippy queda verde. Al probar árboles, la traza alcanzó `1581` identidades
exactas, pero promover un `Sprite` Bevy completo alteró `1037` píxeles que
antes coincidían; se retiró ese producer hasta implementar clipping por banda
real. #326 continúa abierta.

Corrección #331-NEWS-AVAILABILITY-OPENING (2026-09-14, `1cab5140`): el cliente
localiza también las noticias generadas de disponibilidad de vehículos
(`Nuevo`, preview exclusiva y cuerpo con motor/ID) y la apertura de una nueva
industria, conservando literalmente nombres, IDs y coordenadas. Las plantillas
con fragmentos ambiguos o malformados no se traducen para no tocar datos de la
partida. La regresión cubre ambos locales, entidades creadas después del cambio
de idioma y el fallback seguro; #331 permanece abierta por catálogos upstream,
settings no modelados y las demás noticias generadas.

Corrección #331-NEWS-INDUSTRY-OPENING-LABEL (2026-09-14, `12cdb730`): la
categoría `Apertura de industria` de la ventana de preferencias de noticias
ya se registra en el catálogo inglés como `Industry opening`, manteniendo el
enum y la preferencia persistida sin cambios. La regresión del catálogo cubre
las diez categorías disponibles; #331 continúa abierta por los catálogos
upstream, settings no modelados y superficies pendientes.

Corrección #331-CARGO-UI-LOCALE (2026-09-14, `569ee55c`): el panel de estación
localiza ahora el nombre de cada carga vanilla en sus resúmenes dinámicos, y la
ventana de tarifas de carga localiza título, año, encabezados, cargos y nota
explicativa sin modificar importes ni reglas de pago. La regresión cubre ambos
locales en la fila de estación y en las 32 entradas vanilla de tarifas; la
suite completa del cliente queda en `1532` tests exitosos y `2` ignorados.
#331 continúa abierta por catálogos upstream, settings no modelados, cargos
custom/NewGRF y otras superficies generadas.

Corrección #331-SUBSIDY-ROW-LOCALE (2026-09-14, `2ed4ddab`): la lista de
subvenciones localiza el cargo y el nombre de la industria vanilla en las filas
dinámicas cuando el locale es inglés, preservando nombres custom/NewGRF,
compañías, coordenadas, IDs, importes y vencimientos. La regresión ejercita una
industria materializada y el fallback de estación en ambos locales; #331 sigue
abierta por catálogos upstream y superficies generadas pendientes.

Corrección #330-ROAD-TRACE-V2 (2026-09-14, `27e568dc`): la traza de paridad
expone ahora una proyección `road` opcional para las cabezas de bus, camión y
tranvía, con `state`, `frame`, bloqueos, adelantamiento, choque y reversa. El
normalizador convierte esa proyección al contrato externo `road_vehicles` v2 y
mantiene v1 cuando la traza sólo contiene trenes; el validador rechaza una
sección vial declarada bajo schema v1. La regresión compara una muestra vial
v2 sin IDs de pool, y la ejecución de `parity_runner --scenario truck_bay`
genera/valida ocho ticks v2; `sav_pbs_runner` valida además cuatro ticks de
`mvp_openttd_rich.sav` con tren y vehículos de carretera. La comparación
externa queda registrada en `#330-ROAD-ORACLE` abajo.

Corrección #330-ROAD-ORACLE (2026-09-14, `d4dcb249`): contra la traza
OpenTTD generada por `scripts/export_openttd_pbs_trace.sh` sobre el mismo
`mvp_openttd_rich.sav`, `scripts/compare_pbs_traces.py --scope road` pasa las
cinco muestras. La causa de la divergencia inicial era doble: el early return
nativo de `RoadVehFindCloseTo` durante `reverse_ctr` conserva `blocked_ctr`, y
`road_state` es autoritativo aunque no coincida con la dirección visual; Rust
ahora replica ambos contratos con regresiones focales. #330 sigue abierta por
la divergencia ferroviaria/PBS global, tráfico complejo, presignals, aire y
mar.

Corrección #330-TRAIN-PBS-ORACLE (2026-09-14, `71f445c1`): el replay externo
sobre `mvp_openttd_rich.sav` ya coincide en las cinco muestras iniciales de
tren, carretera y PBS. Se corrigieron dos contratos de carga: un tren sin
`movement_target` sigue acelerando dentro de `Train::UpdateSpeed` y no entra
artificialmente en frenado, y las reservas PBS importadas desde `MAP2` se
conservan hasta que el runtime conoce su propietario; además, un tren sin
ruta PBS ya no fabrica una reserva sobre su tesela física. Pasaron 31 tests
focalizados, 2735 tests del core (1 ignorado) y las herramientas externas de
trazas. Es evidencia de la primera ventana del escenario, no paridad global:
#330 continúa abierta por rutas ferroviarias multi-tick, tráfico complejo,
presignals, aire y mar.

Corrección #330-TRAIN-LINE-END-PROGRESS (2026-09-14, `fcecb8fb`): el handler
ferroviario conserva el `progress` intermedio entre sus dos llamadas por tick y
reproduce el intento de `TrainController` al alcanzar el borde de una tesela
sin ruta cacheada. En el fin de vía invierte dirección, detiene la velocidad,
transforma el `rail_pixel` y deja el remanente; el marcador `progress=255` de
una llegada a estación queda fuera de esa regla. El replay externo de
`mvp_openttd_rich.sav` pasa las 41 muestras de PBS, incluida la inversión del
tick 12374; la suite core pasa 2735 tests (1 ignorado). #330 sigue abierta por
la resolución de rutas multi-tick y los escenarios complejos restantes.

Corrección #330-ROAD-SLIDING-DIRECTION (2026-09-14, `efb63805`): los vehículos
viales importados conservan `RoadVehicle::x_pos/y_pos/z_pos` y el writer los
vuelve a emitir cuando son posiciones nativas válidas. El controlador ahora
aplica `RoadVehGetSlidingDirection` (`roadveh_cmd.cpp:751-775`) sobre la tabla
de movimiento: durante un giro cambia un paso de 45 grados y mantiene frame y
posición hasta que el siguiente intento sea compatible, igual que el early
return de `roadveh_cmd.cpp:1447-1491`. También reproduce el Z incremental de
`GroundVehicle::UpdateZPosition` y su `RoadZPosAffectSpeed` en los bits de
subida/bajada persistidos.

La evidencia es el mismo `mvp_openttd_rich.sav`, cuyo vehículo discrepante
comienza en `(x_pos,y_pos)=(208,264)` (posición local `(0,8)`), `state=8`,
`frame=6` y `overtaking=16`. La comparación reproducible
`python3 scripts/compare_pbs_traces.py /tmp/openttd-mvp-rich-40.jsonl /tmp/openttdrs-mvp-rich-40-roadpos-final.jsonl --scope road`
devuelve `OK: dinámica vial externa sin divergencias (41 ticks)`; la suite del
core queda en 2736 tests exitosos y 1 ignorado. #330 permanece abierta: faltan
resolución de rutas multi-tick, tráfico complejo, presignals y los oráculos de
aire/mar.

Corrección #330-ROAD-STANDALONE-ARRIVAL (2026-09-14, `13d9912e`): una orden
vial que ya está sobre una estación sin `movement_target` entra por la ruta de
llegada nativa. Se evita así que el vehículo quede esperando una transición de
pathfinding que no puede producirse; la regresión cubre esta llegada
standalone y la suite del core queda verde. El issue #330 sigue abierto por
los contratos de rutas multi-tick, tráfico complejo, presignals y los oráculos
de aire y mar.

Corrección #330-TRAIN-LINE-END-PIXEL (2026-09-14, `cdb2ca4c`): el fin de vía
físico transforma el `rail_pixel` con el complemento de 16 píxeles (`12 → 4`,
`15 → 1`), pero una reversa provocada por una señal unidireccional conserva el
caso nativo de borde `15 → 0`. La distinción reproduce la inversión del replay
rico en el tick `12465` sin romper el caso PBS que invierte en el borde de una
señal. El oráculo PBS valida el estado completo y la comparación externa de
`mvp_openttd_rich.sav` queda en `2001/2001` muestras de PBS y dinámica vial;
el core pasa `2752` tests, con 1 ignorado. Este bloque no cierra #330: aún
faltan rutas multi-tick, tráfico complejo, presignals y los oráculos de aire y
mar.

Corrección #567-SHIP-SUBTILE-POSITION (2026-09-14, `d4443076`):
`VEHS.common` conserva `Ship::x_pos/y_pos` cuando el barco tiene una posición
subtesela válida. Así un barco que transita o está en la boca de un depósito no
se reubica en el centro de la tesela al guardar y volver a abrir la partida;
los estados antiguos sin posición naval siguen usando el fallback centrado.
La regresión `vehs_preserves_ship_subtile_position` cubre ambos ejes y el core
queda en `2753` tests, con 1 ignorado. Esto no cierra #567: faltan el oráculo
dinámico externo, callbacks y la aceptación visual completa del depósito naval.

Corrección #330/#328/#567-SHIP-DYNAMIC-ORACLE (2026-09-14, `6ca76e2c`): el
runner de `VEHS` conserva ahora la posición subtesela, altura, velocidad,
`subspeed`, dirección, estado, rotación, ejecución, ruta y contador interno de
los barcos importados. El exportador nativo puede iniciar explícitamente la
nave de la fixture en movimiento (`OPENTTDRS_FIXTURE_START_SHIPS=1`) para
comparar el controlador real, sin alterar el save base. La traza
`mvp_openttd_ship.sav` coincide con OpenTTD 15.3 durante `initial` más 300
ticks (`301` muestras), incluyendo la salida del depósito, la llegada a la
boya, la selección de pista perdida y la navegación posterior. La ruta hacia
la boya se calcula una sola vez; una orden `Station` cuyo destino es una boya
conserva luego el estado nativo de ruta perdida y no vuelve a inyectar un path
genérico. La tabla de motores navales vanilla también se rehidrata y reemite
con sus slots globales y velocidades máximas. Esto cubre la ventana dinámica
de la fixture, no la semántica YAPF/wormhole completa, callbacks NewGRF ni la
aceptación raster amplia; #328/#330/#567 permanecen abiertas.

Corrección #326/#567-SHIP-DEPOT-BUOY-VISUAL (2026-09-14, `bdeefc14`): el
extractor de OpenGFX toma `SPR_IMG_BUOY` (693), el sprite visible de la boya,
en vez del slot base 4076, intencionalmente vacío de 1×1. El renderer conserva
la caja `TILE_SEQ_LINE`, aplica el `yrel=2` NFO con offset raster `+2,5`, y sólo
las boyas vanilla reciben los cuatro frames RGBA derivados de los índices de
paleta 239/240. En `mvp_openttd_ship.sav`, centrado en `32,32` a 512², la
geometría del depósito y la boya queda alineada sin traslación y la comparación
reduce la divergencia de 127 a un píxel (`3,814697265625e-6`), un estado
temporal rojo 20/128 de la referencia frente al perfil `CLEAN` congelado.
Pasaron `1534` tests del cliente (2 ignorados), formato y Clippy del binario.
#326/#567 permanecen abiertas por aceptación visual amplia, callbacks y el
resto de la semántica naval.

Corrección #326/#567-ROADSTOP-ACTION5-SOURCE (2026-09-14, `f41abd74`): el
generador de paradas drive-through interpreta el pseudo-sprite Action5 `05 11
FF 08` como encabezado y toma las ocho filas físicas siguientes (`2020..2027`),
en vez de las ocho filas anteriores que pertenecían a otro bloque de sprites.
Se regeneraron los ocho recortes bus/camión, la metadata NFO y el atlas
versionado. En `Kale_TitleGame.sav`, a 1280×720 y escala 1, la divergencia baja
de `77.258/921.600` (`8,3830 %`) a `72.446/921.600` (`7,8609 %`): −4.812
píxeles, −6,23 % del residuo previo, sin traslación global. El foco de paradas
pasantes recupera las estructuras azul/blanco de OpenTTD. Pasan la regresión
8bpp/32bpp, atlas byte-a-byte, `1534` tests del cliente y Clippy del binario.
Esto no cierra #326/#567: el framebuffer global, otras familias visuales y la
semántica naval restante siguen pendientes.

Corrección #330-INDUSTRY-IMPORTED-OUTPUTS (2026-09-15, `50b280db`): la
hidratación de `INDY` conserva la lista efectiva de `produced` como un estado
distinto del fallback de `IndustrySpec`; una lista vacía sigue siendo vacía y
no vuelve a inventar Coal ni consume RNG durante el cierre mensual. Cuando hay
salidas válidas, sus slots conservan el orden nativo y el segundo cargo ocupa
`secondary_stock`; las salidas desde el tercer slot continúan en el buffer
extra. La rehidratación con catálogo mantiene la misma lista y reconstruye las
tasas/stocks desde las filas serializadas.

El replay fresco de `mvp_openttd_rich.sav` queda en `11108/11108` muestras
coincidentes tanto para `scripts/compare_pbs_traces.py --scope road` como para
`--scope pbs`, incluido el cierre mensual de la industria y la pasada posterior
del tile loop. Pasan `2759` tests del core (1 ignorado), formato, Clippy de la
librería/binario, `git diff --check` y la compilación CMake del oráculo nativo.
Esto cubre una frontera de RNG/importación; #330 sigue abierta por rutas
multi-tick, tráfico complejo, presignals y los oráculos completos de aire y
mar.

Corrección #329/#567-SHIP-DEPOT-PARTIAL-ANCHOR (2026-09-15):
`ship_depot_north_tile` separa ahora la geometría de `GetShipDepotNorthTile`
de la validación de la segunda sección. OpenTTD calcula el índice opuesto y
toma el menor aunque un save legacy o parcial ya no conserve esa segunda
tesela; Rust reproducía antes la sección consultada porque exigía encontrar
también el vecino como depósito válido. La regresión
`ship_depot_north_tile_matches_native_partial_section_geometry` cubre una
sección `part=South` aislada y conserva `ship_depot_other_tile` estricto para
operaciones que necesitan la huella completa. Esto mejora la normalización de
órdenes/vehículos importados sin cerrar #329/#567: siguen pendientes
callbacks, pathfinding naval amplio y aceptación visual/framebuffer.

Corrección #329/#567-SHIP-LOST-ROUTE-RNG (2026-09-15, `d0ff0b45`): el
controlador naval distingue la reversa normal de la ruta perdida de una orden
`Station` cuyo destino legado es una boya. En el segundo caso replica la
elección de `CreateRandomPath`/`CheckShipReverse`: usa las salidas navales
disponibles de la tesela actual sin aplicar el filtro de vecino ni puntuar la
distancia al destino, y consume el draw del `Randomizer` global aunque el
desempate geométrico local sea determinista. El paso autoritativo de
`GameState` inyecta ese stream sólo en el controlador de barcos; las APIs
históricas aisladas conservan su comportamiento determinista.

La avería activa también conserva el incremento del contador interno de
`ShipController` en el tick que detiene el movimiento. El replay externo de
`mvp_openttd_ship.sav`, iniciado sin mutar el fixture, coincide en `1001/1001`
muestras (`initial` + 1000 ticks), incluyendo posiciones subteselares, rumbo,
estado, ruta, avería, contador y estado RNG. Pasan `2763` tests del core (1
ignorado), formato, `git diff --check` y Clippy de la librería con
`-D warnings`. Esta frontera queda validada, pero no cierra #329/#567: aún
faltan YAPF/wormholes navales amplios, callbacks/runtime NewGRF y la aceptación
visual/framebuffer completa.

Corrección #326-SORT-PRECISE-OUT2X (2026-09-15, `05ff7b1a`): el sorter de
viewport extiende el culling diagonal preciso hasta `Out2x` (`ortho_scale=2`) y
conserva el conjunto AABB desde `Out4x`, donde todavía no hay una matriz raster
equivalente validada. En `Kale_TitleGame.sav`, centrado en `189,126`, a 1280×720
y escala 2, la captura nativa reduce los parents considerados de `13.353` a
`4.695` y materializa `42` proxies locales; la divergencia bruta baja de
`759.517` a `759.439` píxeles y la alineada de `578.845` a `578.601`. La
regresión de límites verifica `Out2x` habilitado y `Out4x` conservador.

La comprobación naval en `mvp_openttd_ship.sav`, centrada en `32,32` a 512² y
escala 2, conserva el ghost y las capas visibles del depósito; su residuo sigue
dominado por la diferencia de fondo 8bpp y no justifica cerrar #326/#567. Pasan
los `1540` tests del cliente (2 ignorados), formato, `git diff --check` y
Clippy estricto del binario. La corrección reduce trabajo en `Out2x`, pero aún
quedan la matriz raster amplia, `Out4x`/`Out8x`, otras familias visuales y el
framebuffer global.

Extensión #326-SORT-PRECISE-OUT4X (2026-09-15, `5d62bfe5`): la misma banda
diagonal se habilita ahora hasta `Out4x`; `Out8x` conserva el AABB histórico.
En `Kale_TitleGame.sav`, a 1280×720 y centro `189,126`, el stream baja de
`28.757` parents AABB a `14.894` parents más `130` proxies locales (`15.024`
efectivos), frente a `14.470` parents del sorter nativo en 15 segmentos. La
comparación raster mejora levemente: `770.716`→`770.683` píxeles brutos y
`750.111`→`750.098` alineados.

La A/B adicional conserva exactamente el PNG del depósito naval de
`mvp_openttd_ship.sav` (8 parents) y de la fixture rica con estación, tren, bus
e industria (11 parents); no desaparecen ghost, boyas ni capas. Esto es una
reducción de trabajo validada en `Out4x`, no paridad visual completa: el trace
todavía deja 28 identidades nativas fuera y miles de bounds conservadores
adicionales, por lo que #326/#567 siguen abiertas para la matriz raster, otras
familias y `Out8x`.

Extensión #326-SORT-PRECISE-OUT8X (2026-09-15, `44e4f49d`): la banda diagonal
precisa cubre también el máximo `Out8x`. En `Kale_TitleGame.sav`, a 1280×720 y
centro `189,126`, el stream baja de `54.601` parents AABB a `36.968` parents
más `308` proxies locales (`37.276` efectivos), frente a `35.840` parents del
sorter nativo en 15 segmentos. El raster mejora levemente: `688.811`→`688.799`
píxeles brutos y `692.600`→`692.595` alineados.

La A/B de `Out8x` conserva exactamente el PNG y los diffs del depósito naval
(`8` parents) y de la fixture rica con estación, tren, bus e industria (`11`
parents), incluidos ghost, boyas y capas. Pasan los `1540` tests del cliente
(2 ignorados), formato, `git diff --check` y Clippy estricto del binario. Esto
cierra la subetapa de culling multizoom; #326/#567 permanecen abiertas por los
residuos de raster, las identidades nativas aún no cubiertas y otras familias
gráficas.

Corrección #326/#329-AIRPORT-FOUNDATION-SLOPE (2026-09-15, `8bf3c154`): el
renderer aplica `FOUNDATION_LEVELED` antes de dibujar aeropuertos inclinados
tanto en la ruta `MP_STATION/Airport` como en la representación importada
`TileKind::Airport`, igual que `DrawTile_Station`. El suelo de apron y sus
cercas queda como child de la fundación, las capas `BUILD` siguen siendo
parents globales con la altura efectiva y el callback CB150 continúa
controlando los `AirportTile` custom; los docks se mantienen fuera.

`sloped_airports_level_ground_for_station_and_imported_object_paths` verifica
ambos caminos con dos fundaciones, superficie sin césped inclinado, children
con profundidad fuente estable y las capas `StationGfx` sobre la superficie
nivelada. La suite queda en `1541` tests exitosos (2 ignorados), con Clippy
estricto del binario, formato y `git diff --check` en verde. La corrección no
cierra #326/#329/#567: aún falta la matriz amplia de pendientes, halftiles,
rotaciones, callbacks/layouts NewGRF y aceptación raster sobre saves reales.

Regresión de matriz #326/#329-AIRPORT-FOUNDATION-MATRIX (2026-09-15,
`325565b7`): `sloped_airport_foundation_matrix_keeps_blocks_and_surface_children`
recorre las cuatro esquinas altas en pendientes simples y las cuatro variantes
pronunciadas. En las ocho combinaciones conserva todos los bloques que devuelve
`foundation_draw_plan`, elimina el césped inclinado, mantiene el apron como
child de la fundación y deja `BUILD` sobre la superficie efectiva. La suite
cliente queda en `1542` tests exitosos (2 ignorados), con Clippy, formato y
`git diff --check` en verde. Es cobertura de contrato ECS; #326/#329/#567
siguen abiertas por la aceptación raster, halftiles y layouts/callbacks
NewGRF aún no cubiertos.

Diagnóstico #326/#561-RAIL-GLASS-AB (2026-09-15): una captura limpia de
`Kale_TitleGame.sav` en `132,2` (800×600, Normal) aisló el techo de estación.
La selección y el orden coinciden en `109/109` comandos, `32/32` capas y
`8/8` vidrios. La máscara temporal dio delta medio `0,382722` sin overlay,
`0,408451` con alpha `0,50`, `0,394033` con `0,25` y `0,536719` con `1,0`.
No se adopta el menor control: `PALETTE_TO_TRANSPARENT` del blitter 8bpp
remapea el color de destino y no equivale a un alpha uniforme; diferentes
regiones requieren distintas transformaciones. Se conserva el `0,50` calibrado
previamente y #326/#561 siguen abiertas por la composición dependiente del
framebuffer.

Corrección #329-STATION-AUTO-REFIT-NEXT-HOP (2026-09-15, `a1eb0246`): el
auto-refit de estación filtra la carga en espera por las próximas estaciones
posibles de la orden. `StationCargoList::has_cargo_for` conserva la semántica de
`HasCargoFor`: un `next_hop` explícito sólo es candidato para esa estación y un
hop nulo representa `StationID::Invalid`, válido para cualquier destino. La
cola se hidrata desde el stock agregado antes de seleccionar, manteniendo la
compatibilidad con saves antiguos. La regresión
`station_auto_refit_ignores_cargo_for_other_next_station` cubre el caso en que
el stock mayor está destinado a otra estación; la suite core termina en
`2765 passed; 0 failed; 1 ignored`. El balanceo de capacidad, las reservas y
los consist articulados heterogéneos siguen pendientes; #329 no se cierra.

Corrección #329-STATION-AUTO-REFIT-CONSIST-BALANCE (2026-09-15, `09a48750`):
el autorefit automático selecciona el cargo por unidad del consist usando la
capacidad efectiva de cada refit y el balance de capacidad restante, con el
stock de estación como desempate. La consulta de capacidad trabaja sobre una
copia para no ejecutar callbacks que alteren el vehículo antes de aceptar la
operación. El test
`station_auto_refit_balances_distinct_consist_cargo_types` cubre una cabeza y
un remolque con cargos iniciales diferentes, ejecuta el autorefit y verifica la
mutación de ambos. La suite core queda en `2766 passed; 0 failed; 1 ignored` y
clippy de la biblioteca en verde. Reservas, carga parcial y consist articulado
completo siguen pendientes; #329 permanece abierta.

Corrección #329-STATION-LOAD-NEXT-HOP (2026-09-15, `fb2814e5`): la carga
normal de estación y la carga secundaria de correo ya exponen sólo el stock
cuyo `next_hop` coincide con alguna próxima estación, además de los packets sin
destino explícito. La extracción route-aware preserva los packets destinados a
otras ramas y los packets que ya tenían ruta no se sobrescriben al cargarlos;
los packets legacy/sin hop siguen recibiendo la ruta calculada. La regresión
`station_loading_preserves_packet_next_hop_across_conditional_orders` cubre un
consist con dos destinos condicionales. Core queda en `2768 passed; 0 failed;
1 ignored`, clippy de producción y check del cliente en verde. Las reservas
nativas por vehículo, carga parcial/retorno y el modelo completo de
`HandleStationRefit` siguen pendientes; #329 permanece abierta.

Corrección #329-STATION-RESERVATION-ACCOUNTING (2026-09-15, `4c5d5094`): las
dos rutas de carga de estación ya consumen únicamente la cantidad de reserva
que obtuvieron en esa visita. Una reserva previa no se sobreconsume y una
extracción vacía libera la reserva nueva, evitando dejar el contador global en
un estado imposible. La regresión
`station_loading_consumes_only_its_new_reservation` reproduce una estación con
seis unidades reservadas y verifica que la visita carga sólo una y conserva las
seis anteriores. Core queda en `2769 passed; 0 failed; 1 ignored`, con clippy de
producción limpio. La reserva nativa por vehículo, la carga parcial entre ticks
y el retorno de reservas siguen pendientes; #329 permanece abierta.

Corrección #326-SORT-SEGMENT-COVERAGE (2026-09-15, `4b37e42a`):
`analyze_viewport_sort_bands.py` resume ahora la cobertura de identidades
`sprite_id + world_bounds` por cada segmento nativo y separa las repeticiones
que provienen de llamadas independientes del sorter. Su bloque
`order_comparison` marca `not_comparable` mientras la candidata sólo exponga un
vector global: `final_ordinal` se reinicia en cada `ViewportDoDraw` y concatenar
los segmentos produciría inversiones falsas. La traza real de Kale queda en
`8` segmentos y `1024` parents; la candidata conserva `4/8` segmentos con todas
las identidades únicas observadas, `10` identidades de referencia ausentes y
`0` repeticiones dentro de segmento. Esto mejora el diagnóstico y no certifica
paridad de compositor ni cierra #326.

Corrección #329-STATION-RESERVATION-BY-CARGO (2026-09-15, `f109c9b4`):
`StationCargoList` conserva ahora una tabla de reservas por `CargoType` además
del contador total legacy. La carga normal y el correo usan esa tabla para
reservar y consumir sólo su tipo de carga, evitando que una reserva de carbón
bloquee artificialmente el correo de la misma estación. Las reservas antiguas
sin tipo se mantienen como remanente conservador para no permitir doble
consumo al hidratar JSON/SAV. El test
`station_reservations_are_scoped_to_cargo_type` verifica ambos tipos en
paralelo; core queda en `2770 passed; 0 failed; 1 ignored`, con clippy, formato
y check del cliente en verde. La asociación nativa por vehículo, la carga
parcial entre ticks y el retorno de reservas siguen pendientes; #329 permanece
abierta.

Corrección #329-STATION-RESERVATION-SAV-ROUNDTRIP (2026-09-15, `e561d0bd`):
`STNN.goods[].cargo.reserved_count` se hidrata ahora por `CargoType` y el
writer exporta primero la reserva conocida al slot correcto; sólo el remanente
sin tipo usa la distribución legacy determinista. El round-trip con carbón y
correo comprueba que guardar/cargar no reasigne una reserva al cargo vecino.
La prueba focalizada de SAV, clippy, formato y check del cliente pasan. La
asociación nativa por vehículo, el retorno de packets reservados y la carga
parcial entre ticks siguen pendientes; #329 permanece abierta.

Corrección #329-VEHICLE-RESERVATION-LIFECYCLE (2026-09-15, `ff12ef9d`):
`VehicleCargoList` modela ahora el ciclo mínimo `MTA_LOAD`: separa carga
almacenada de reserva pendiente, promueve parcialmente la reserva y devuelve
los packets desde el extremo en orden FIFO, incluyendo splits. El test
`vehicle_reserved_packets_promote_and_return_fifo` cubre el ciclo y la
saturación. Core queda en `2771 passed; 0 failed; 1 ignored`, con clippy
estricto en verde. Este primitive aún no está conectado al barrido estación→
vehículo ni conserva la estación propietaria; #329 permanece abierta.

Corrección #329-STATION-VEHICLE-RESERVATION-PRIMITIVE (2026-09-15, `447889bb`):
`StationCargoList::reserve_for_vehicle` mueve packets elegibles al extremo
`MTA_LOAD` del vehículo y conserva estación/cargo de origen. `Load` y `Return`
actualizan por separado la reserva física y la virtual legacy, sin duplicar
stock; las regresiones cubren promoción parcial, devolución FIFO, rechazo de
otra estación y correo disponible mientras se reserva carbón. Core queda en
`2773 passed; 0 failed; 1 ignored`, con Clippy de producción y check del
cliente en verde. La integración en `load_vehicles` y la persistencia SAV de
la propiedad física siguen pendientes; #329 permanece abierta.

Corrección #329-VEHICLE-RESERVATION-SAV-ROUNDTRIP (2026-09-15, `ccf8c5e2`):
el importador conserva `MTA_LOAD` cuando los packets reservados ya no están en
la cola visible de la estación, recupera la estación desde
`last_loading_station` y reconstruye `reserved_physically_by_cargo`. El test
`export_roundtrip_preserves_physical_vehicle_reservation` comprueba que no se
pierdan ni dupliquen carbón, correo o contadores al exportar/importar. Core
queda en `2774 passed; 0 failed; 1 ignored`, con Clippy de producción y check
del cliente en verde. La integración en `load_vehicles` y la carga parcial
entre ticks siguen pendientes; #329 permanece abierta.

Corrección #329-VEHICLE-RESERVATION-RUNTIME-CONSUME (2026-09-15, `4a3111ce`):
`load_vehicles` consume primero una reserva `MTA_LOAD` ya asociada a la estación
visitada, aplica el límite de rating/velocidad y deja el remanente para los
ticks siguientes. La ruta queda aislada de industria, correo y stock inmediato;
`station_loading_consumes_existing_vehicle_reservation_first` comprueba la
carga parcial, la ausencia de duplicación y la correspondencia entre la reserva
de estación y `reserved_count`. Core queda en `2775 passed; 0 failed; 1 ignored`,
con Clippy de producción y check del cliente en verde. La creación de reservas
nuevas en el barrido, su devolución al cambiar de ruta y consistes articulados
siguen pendientes; #329 permanece abierta.

Corrección #329-VEHICLE-RESERVATION-RUNTIME-CREATE (2026-09-15, `6027ca3d`):
las órdenes `FullLoad` y `FullLoadAny` separan ahora físicamente la capacidad
libre desde la cola de la estación antes de la promoción parcial. El stock
agregado refleja sólo las unidades aún visibles, `first_station` se ancla para
packets sin origen y la reserva no se pierde en `Stage`. El test
`full_load_station_reserves_before_partial_promotion` valida varios ticks,
conservación de unidades y contadores estación↔vehículo. Core queda en
`2776 passed; 0 failed; 1 ignored`, con Clippy de producción y check del cliente
en verde. La devolución al cambiar órdenes y la integración completa de
consistes articulados siguen pendientes; #329 permanece abierta.

Corrección #329-VEHICLE-RESERVATION-RUNTIME-CANCEL (2026-09-15, `da85635c`):
`load_vehicles` devuelve al andén original sólo la sección `MTA_LOAD` cuando la
orden de su estación ya no forma parte de la ruta. Los packets promovidos no se
tocan; se reconstruyen `cargo_stock` y los contadores físicos, y el guard de
descarga evita que `Stage` destruya una reserva entre fases. La resolución del
siguiente salto ocurre al crear la reserva, de modo que la promoción parcial
conserva el destino de sus packets. La regresión
`full_load_reservation_returns_when_source_order_is_removed` comprueba la
conservación de unidades al eliminar la orden. Core queda en `2777 passed; 0
failed; 1 ignored`, con Clippy de producción y check del cliente en verde. La
coordinación de reservas con toda la formación articulada y otras cancelaciones
siguen pendientes; #329 permanece abierta.

Corrección #329-VEHICLE-RESERVATION-CONSIST-ORDER (2026-09-15, `94a6b58e`):
las unidades articuladas y los vagones de un consist consultan la orden de su
cabeza para `FullLoad`, `FullLoadAny`, `NoLoad`, siguiente estación y
cancelación de reservas. Cada unidad conserva sus propios packets `MTA_LOAD`;
la orden de la cabeza no avanza mientras otra unidad tenga una reserva o carga
pendiente y se promueve sólo cuando la formación termina. La regresión
`full_load_consist_uses_head_order_for_each_cargo_unit` cubre una cabeza y una
pieza articulada con capacidades distintas, carga parcial en varios ticks y
conservación del stock. El escenario ferroviario dual comprueba además el
retorno a A durante la ventana de simulación sin depender de una posición
accidental en el tick final. Core queda en `2778 passed; 0 failed; 1 ignored`,
con Clippy de producción y check del cliente en verde. La descarga de
consistes, las capacidades heterogéneas de tren por unidad y las reservas de
formaciones duales siguen pendientes; #329 permanece abierta.

Corrección #329-VEHICLE-UNLOAD-CONSIST-ORDER (2026-09-15, `c388cbb4`):
la descarga de vagones y articulados consulta ahora la orden de la cabeza para
`NoUnload`, `Unload`, `Transfer`, la estación actual y el siguiente salto. Una
unidad vacía ya no hace avanzar por sí sola la cabeza: durante una descarga
gradual la formación conserva la orden y sólo la cierra cuando todas sus
unidades quedaron vacías; también se conserva el estado de descarga de la
cabeza para impedir una carga prematura en el tick siguiente. Las regresiones
`unload_consist_uses_head_order_for_each_cargo_unit` y
`unload_consist_defers_head_order_until_all_units_are_empty` cubren ambos
contratos. Core queda en `2780 passed; 0 failed; 1 ignored`, con Clippy de
producción y check del cliente en verde. La capacidad agregada de la cabeza
frente a la capacidad local de cada unidad y las reservas de formaciones
duales siguen pendientes; #329 permanece abierta.

Corrección #329-VEHICLE-CONSIST-UNIT-CAPACITY (2026-09-15, `272060de`):
la carga y descarga ferroviaria usa ahora la capacidad local de cada unidad.
La cabeza ya no absorbe la capacidad agregada del consist al reservar stock,
limitar carga, calcular porcentajes o registrar capacidad del linkgraph. Las
decisiones `FullLoad`/`FullLoadAny` y el avance de la orden recorren el conjunto
`(tipo, carga, capacidad)` de todas las unidades; una locomotora sin bodega no
mantiene bloqueada la orden cuando sus vagones terminaron. Los probes de carga
y señales agregan el consist completo, como exige una formación cuya carga vive
en un vagón. El test
`full_load_train_consist_uses_each_unit_capacity` cubre locomotora sin bodega y
vagón de carbón de capacidad 30. Core queda en `2781 passed; 0 failed; 1
ignored`, con Clippy de producción y check del cliente en verde. La
rehidratación explícita de capacidades locales en casos SAV/EngineID no
catalogado y la cobertura de consistes duales/heterogéneos más complejos
siguen pendientes; #329 permanece abierta.

Corrección #329-VEHICLE-CONSIST-LOCAL-CAPACITY-SAV (2026-09-15, `fa758dab`):
la resolución de capacidad local se comparte entre carga/descarga runtime y
el writer SAV. La importación conserva `VEHS.common.cargo_cap` por unidad,
incluidos vagones con capacidades heterogéneas, y `ConsistChanged` ya no
reemplaza ese valor por el default del motor al recalcular la capacidad
agregada de la cabeza. Al reexportar, la cabeza serializa su capacidad local
en vez de la suma del consist. La regresión
`sav_roundtrip_preserves_local_capacity_for_heterogeneous_consist` cubre
capacidades 40/60, `cargo_cap` de locomotora cero y reimportación con suma 100.
Core queda en `2781 passed; 0 failed; 1 ignored`, con Clippy de producción y
check del cliente en verde. La capacidad exacta de una cabeza cuyo EngineID
custom no está catalogado y las formaciones duales todavía requieren una
fuente local persistente propia; #329 permanece abierta.

Corrección #329-VEHICLE-CONSIST-DUAL-SAV (2026-09-15, `18aba8bc`): el parser
conserva `GVSF_MULTIHEADED` y distingue la cabina trasera por la combinación
`MULTIHEADED` sin `FRONT` ni `ENGINE`; el writer reemite la pareja como
`0x29` (`FRONT|ENGINE|MULTIHEADED`) y `0x20` (`MULTIHEADED`), en lugar de
convertir la trasera en vagón. Al hidratar un SAV, `next/prev` y los flags
coincidentes reconstruyen `other_multiheaded_part`, conservando el motor, la
restricción de acoplamiento y la capacidad local de cada cabina. Las
regresiones `vehs_preserves_train_dual_head_subtypes` y
`sav_roundtrip_preserves_dual_headed_consist_identity` cubren subtipo nativo,
round-trip y capacidades agregada/local `76/38`. Core queda en `2782 passed; 0
failed; 1 ignored`, con Clippy de producción, formato y check del cliente en
verde. La carga/reserva dual durante la simulación y los EngineID custom sin
catálogo siguen pendientes; #329 permanece abierta.

Corrección #329-VEHICLE-CONSIST-UNKNOWN-CAPACITY-SAV (2026-09-15, `b7d54e09`):
cada vehículo ferroviario importado conserva su `VEHS.common.cargo_cap` local
en `native_cargo_capacity`, separado de `Vehicle::capacity`, que en la cabeza
puede ser la suma del consist. La importación ya no deja el Kirby vanilla que
instala `Vehicle::new` cuando el `EngineID` nativo es custom y no está
catalogado; la resolución de capacidad usa el valor persistido como fallback
exacto sólo para esa cabeza no resuelta. El writer vuelve a emitir la
capacidad local y la regresión
`sav_roundtrip_preserves_unknown_train_head_local_capacity` cubre `EngineID`
511, capacidades locales 7/30 y suma rehidratada 37. Core queda en `2782`
passed; `0` failed; `1` ignored, con Clippy, formato, documentación y check
del cliente en verde. #329 sigue abierta por la identidad/propiedades
completas, carga y reservas de formaciones duales, y comportamiento de
`EngineID` custom cuando el catálogo NewGRF sí está disponible.

Corrección #329-VEHICLE-CONSIST-ENGINE-REHYDRATE (2026-09-15, `0e59f3a9`):
después de reconstruir el catálogo Action0, los vehículos importados vuelven
a enlazar su `engine_type` nativo mediante `EIDS` (`GRFID` + ID local), con
validación de la clase de vehículo. Las formaciones ferroviarias afectadas
recalculan sus métricas contra el catálogo activo; la cabeza conserva su
`cargo_cap` local aunque el motor custom ya esté resuelto, y un GRF ausente no
se sustituye silenciosamente por el motor vanilla por defecto. La regresión
`rehydrates_imported_train_engine_and_recomputes_consist_capacity` cubre un
motor custom de capacidad de catálogo 55, capacidad SAV local 7 y vagón 30,
rehidratando la suma 37. Core queda en `2783 passed; 0 failed; 1 ignored`,
con Clippy de core, formato, documentación y check/Clippy del binario cliente
en verde. #329 sigue abierta por callbacks y propiedades de vehículo aún no
modelados, carga/reservas duales y otras rutas NewGRF sin correspondencia.

Corrección #329/#567-SHIP-DEPOT-VEHICLE-CACHE (2026-09-15, `f8a5b56f`): la
rehidratación SAV por `EIDS` vuelve a resolver las cachés derivadas de motores
NewGRF custom para todas las clases relevantes. Los barcos recomputan la
velocidad según la clase efectiva del depósito naval —incluida `Canal`— y las
aeronaves recuperan su límite de velocidad y período de envejecimiento de
correo; todas las unidades actualizan además el período de edad de carga. La
ruta de movimiento naval consulta la clase de agua del tile, por lo que el
depósito/estación no queda tratado como océano sólo porque no sea un tile
`Water`. Las regresiones
`rehydrates_imported_custom_ship_and_refreshes_depot_cache` y
`rehydrates_imported_custom_aircraft_and_refreshes_fta_cache` fijan el caso
observado con caché vanilla obsoleta. La validación publicada queda en
`f8a5b56f`: `2785 passed; 0 failed; 1 ignored` en la biblioteca core, carga y
round-trip SAV focalizados verdes, formato, Clippy de producción y check del
cliente verdes. El clippy global `--all-targets` aún contiene lints históricos
de tests/fixtures. #329/#567 continúan abiertos por callbacks/propiedades aún
no modelados, agua efectiva de túneles/puentes, cachés visuales y la paridad
completa del depósito naval.

Corrección #329/#567-SHIP-SPEED-FRACTION-SEMANTICS (2026-09-15, `e2f8a232`):
las propiedades Action0 `ocean_speed_frac` y `canal_speed_frac` se interpretan
como reducción nativa, no como multiplicador: el factor aplicado es
`256 - frac`, con `0` como “sin reducción”. La regresión
`ship_speed_properties_are_native_reductions` cubre los valores asimétricos
que el caso 128 no podía distinguir y el parser naval conserva ahora los
resultados 75/50 para una velocidad base 100 y reducciones 64/128. La
validación publicada queda en `e2f8a232`, con `2786 passed; 0 failed; 1
ignored` en la biblioteca core. #329/#567 siguen abiertos por agua efectiva en
túneles/puentes, YAPF/costes y propiedades/cachés NewGRF aún parciales.

Corrección #329/#567-SHIP-EFFECTIVE-WATER-CLASS (2026-09-15, `6b2bf6ea`): el
runtime naval replica `GetEffectiveWaterClass`: los tunnel/bridge de agua usan
`Canal`, los rail con `HalfTileWater` usan `Sea` y los ríos usan la fracción de
canal. La decisión se comparte entre movimiento y refresco de cachés al
rehidratar un SAV, y queda cubierta por
`effective_ship_water_class_matches_tunnelbridge_and_half_tile_rail` y
`ship_max_speed_uses_canal_fraction_for_river_and_water_tunnelbridge`. Core
queda en `2788 passed; 0 failed; 1 ignored`; #329/#567 permanecen abiertos por
YAPF/costes navales, callbacks y cachés visuales NewGRF restantes.

Corrección #329/#567-SHIP-YAPF-WATER-COST (2026-09-15, `4469a5cf`): la ruta
naval runtime pondera cada tile con la reducción `ocean_speed_frac` /
`canal_speed_frac` de `YapfShip`, usando la clase efectiva (mar frente a
canal-río) y comparando el coste acumulado al elegir entre varios muelles. La
caché de rutas incluye ambas propiedades y separa explícitamente las rutas
navales de las genéricas, evitando reutilizar el camino de otro motor. La
regresión `ship_yapf_cost_prefers_sea_detour_over_slow_canal` fuerza un desvío
por mar cuando el canal corto tiene reducción 128. Validación: `2789 passed; 0
failed; 1 ignored` en la biblioteca core, Clippy estricto de core y del binario
cliente, `cargo check` del cliente y formato verdes. #329/#567 siguen abiertos
por curvas/trackdirs navales, ocupación de muelles, locks, callbacks y cachés
visuales NewGRF restantes.

Corrección #329/#567-SHIP-YAPF-LOCK-COST (2026-09-15, `ac786ee0`): el coste
naval suma la penalización nativa del centro de una esclusa
(`TILE_HEIGHT * YAPF_TILE_LENGTH * canal_speed / 128`), usando la velocidad
estática del motor y reconociendo sólo `LockPart::Middle`. La clave de caché
incluye también esa velocidad para no cruzar perfiles incompatibles. La
regresión `ship_yapf_cost_prefers_sea_detour_over_slow_canal` verifica que el
barco rodee una esclusa cuando el coste de detenerse supera el desvío. La
validación queda en `2789 passed; 0 failed; 1 ignored` en core, Clippy estricto
de core/binario cliente, `cargo check` del cliente y formato verdes. #329/#567
siguen abiertos por curvas/trackdirs, ocupación dinámica de muelles, aqueductos,
callbacks y cachés visuales NewGRF.

Corrección #329/#567-SHIP-YAPF-DOCK-OCCUPANCY (2026-09-15, `797d450e`): la
selección de `DockingTile` suma la penalización nativa de `YapfShip` de
`3 * YAPF_TILE_LENGTH` por barco visible que ocupa el amarre, excluyendo el
propio vehículo y barcos con estado de depósito. La regresión
`ship_docking_occupancy_matches_yapf_and_ignores_depot_ships` fija ese contrato
sin alterar el coste de barcos que no están resolviendo una estación. La
validación queda en `2790 passed; 0 failed; 1 ignored` en core, con Clippy
estricto, check del cliente y formato verdes. #329/#567 siguen abiertos por
curvas/trackdirs, aqueductos, callbacks y cachés visuales NewGRF.

Corrección #329/#567-SHIP-YAPF-AQUEDUCT (2026-09-15, `2a98ae86`): las rampas
navales de `MP_TUNNELBRIDGE` se resuelven como un wormhole entre extremos del
acueducto, respetando dirección y bits de transporte. El pathfinder ya no
recorre el terreno subyacente: cobra el coste de las teselas del vano y
rechaza la entrada lateral; el controlador salta físicamente a la rampa
opuesta y conserva el siguiente muelle de la ruta. Las regresiones
`ship_path_jumps_aqueduct_and_rejects_inner_ramp_side` y
`ship_controller_jumps_aqueduct_span_at_inner_ramp` cubren topología, coste y
movimiento. Validación: `2792 passed; 0 failed; 1 ignored` en la biblioteca
core, Clippy estricto de producción, formato y `git diff --check` verdes. #329
/#567 siguen abiertos por curvas/trackdirs, dirección preferida, callbacks y
cachés visuales NewGRF restantes.

Corrección #329/#567-SHIP-YAPF-CURVE-TRACKDIR (2026-09-15, `98636d13`): el
pathfinder naval conserva estados `(tile, trackdir)` en lugar de fusionar
llegadas sólo por coordenada. Así `YapfShip::CurveCost` aplica las penalizaciones
vanilla de 45° (`1 * YAPF_TILE_LENGTH`) y 90° (`6 * YAPF_TILE_LENGTH`), usa la
base de esquina `YAPF_TILE_CORNER_LENGTH` y mantiene el coste de vano omitido
por un acueducto. La regresión `ship_yapf_cost_keeps_curve_trackdir_state`
verifica una curva y un tramo recto, junto con las regresiones de acueducto y
desvío de canal existentes. Validación: `2793 passed; 0 failed; 1 ignored` en
core, Clippy estricto de producción, check del cliente, formato y
`git diff --check` verdes. #329/#567 siguen abiertos por dirección preferida,
trackdirs físicos completos en el controlador, callbacks y cachés visuales
NewGRF restantes.

Corrección #329/#567-VEHICLE-COLOUR-MAPPING-CONTEXT (2026-09-16, `8829e150`):
los consumidores reales de sprites de mapa, lista, depósito, detalles, picking
y rotor dejan de evaluar `CBID_VEHICLE_COLOUR_MAPPING` (`0x2D`) con el helper
reducido que sólo conocía la unidad aislada. Ahora reutilizan el
`Action2EvalCtx` catálogo-aware que ya contiene consist, carga, `var 40/47/B4`,
badges, parámetros del GRF, randomización, padre y generación de paleta. La
regresión `vehicle_colour_mapping_uses_prepared_consist_context` hace depender
la paleta de `var 0xB4` y verifica que la textura final usa `Green`; las
previews GUI y los fallbacks estáticos conservan sus pruebas anteriores.
Validación: cliente `1543` pasados y `2` ignorados, core `2807` tests de
biblioteca sin fallos, Clippy estricto del binario cliente, formato y
`git diff --check` verdes. #329/#567 siguen abiertos por callbacks avanzados,
layouts, paletas restantes y otros consumidores aún no representados.

Corrección #329/#567-SHIP-YAPF-PREFERRED-DIRECTION (2026-09-15, `d950cb3e`):
el coste de cada nodo naval replica `IsPreferredShipDirection`, alternando los
trackdirs por paridad de `TileX`/`TileY` y sumando `YAPF_TILE_LENGTH` sólo a las
direcciones no preferidas. La prueba
`preferred_ship_direction_matches_native_parity_table` cubre los cuatro
trackdirs diagonales y los ocho de esquina; la regresión de coste curvo verifica
que el sesgo se suma al giro correcto. Validación: `2794 passed; 0 failed; 1
ignored` en core, Clippy de producción, check del cliente, formato y
`git diff --check` verdes. #329/#567 siguen abiertos por trackdirs físicos y
cache de ruta completos en el controlador, settings configurables, callbacks y
cachés visuales NewGRF restantes.

Corrección #329/#567-SHIP-PATH-CACHE-TRACKDIR (2026-09-15, `e67fd765`): el
controlador naval consume el `Trackdir` cacheado desde `path.back()`, igual que
`ChooseShipTrack` nativo, y comprueba entrada, orientación y salida contra el
path actual antes de consumirlo. La proyección de teselas se reordena al formato
inverso persistido por OpenTTD; los saltos de acueducto conservan sus dos
entradas y una caché obsoleta se invalida completamente antes del fallback. Las
regresiones `ship_path_cache_uses_native_back_as_next_trackdir`,
`ship_path_cache_invalidates_trackdir_with_wrong_exit` y
`ship_path_cache_preserves_aqueduct_jump_entries` cubren esos contratos.
Validación: `2797` tests de core pasados, `0` fallidos y `1` ignorado, Clippy
estricto de core, check del cliente y formato verdes. #329/#567 siguen abiertas
por trackdirs físicos adicionales, settings configurables, callbacks y cachés
visuales NewGRF restantes.

Corrección #329/#567-SHIP-YAPF-CURVE-SETTINGS (2026-09-15, `d736dfb2`): las
penalizaciones configurables `pf.yapf.ship_curve45_penalty` y
`pf.yapf.ship_curve90_penalty` dejan de estar hardcodeadas en el coste naval.
El perfil del motor las toma de `PathfindingSettings`, limita cada valor al
rango nativo `0..=1000000` y las incorpora a la clave de caché para no mezclar
rutas de partidas o perfiles distintos. PATS las carga y guarda como
`SLE_UINT` de 32 bits, y el `serde` de configuraciones antiguas conserva los
defaults vanilla. Las regresiones cubren perfil, clamp, caché y round-trip.
Validación: `2799` tests de core pasados, `0` fallidos y `1` ignorado, Clippy
estricto de core, check del cliente, formato y `git diff --check` verdes.
#329/#567 siguen abiertas por la exposición numérica en la UI experta,
trackdirs físicos adicionales, callbacks y cachés visuales NewGRF restantes.

Corrección #329/#567-SHIP-YAPF-ORIGIN-TRACKDIR (2026-09-16, `ba7da754`): el
perfil naval ya puede iniciar YAPF desde el `Trackdir` físico actual, en lugar
de probar cuatro orientaciones rectas potenciales. `Ship::GetVehicleTrackdir`
se replica para depósitos, acueductos, vías ordinarias y unidades accidentadas;
el routing secuencial/paralelo y la selección de múltiples muelles pasan ese
origen al pathfinder. La caché y el coste de ruta separan también esta
orientación, evitando reutilizar una salida calculada para otro rumbo. Las
regresiones cubren la salida permitida/opuesta, la clave de caché y el mapeo de
estado/dirección. Validación: `2802` tests de core pasados, `0` fallidos y `1`
ignorado, Clippy estricto de core, check del cliente, formato y
`git diff --check` verdes. #329/#567 siguen abiertas por exposición numérica
en UI experta, reversa física y callbacks/cachés visuales NewGRF restantes.

Corrección #329/#567-SHIP-YAPF-DEPOT-ORIGINS (2026-09-16, `2082de67`): la
salida de un depósito naval ya no fuerza un único origen direccional. El
controlador genera una máscara con el `Trackdir` de la sección del depósito y
su inverso, reflejando el conjunto que `CheckShipReverse` evalúa antes de
liberar la nave; los barcos fuera del depósito siguen usando un solo origen.
Pathfinder, coste acumulado, caché por tick, routing secuencial/paralelo y
selección de múltiples muelles conservan esa máscara sin colisionar con una
entrada física individual. Las regresiones cubren la ruta desde ambos sentidos,
el aislamiento de claves y el mapeo del estado de depósito. Validación: `2803`
tests de core pasados, `0` fallidos y `1` ignorado, Clippy estricto de core,
check del cliente, formato y `git diff --check` verdes. #329/#567 siguen
abiertas por la decisión de reversa física completa, exposición numérica en UI
experta, callbacks y cachés visuales NewGRF restantes.

Corrección #329/#567-SHIP-YAPF-CURVE-UI (2026-09-16, `b6549fd5`): la ventana
Bevy de ajustes de pathfinding expone las penalizaciones navales de 45° y 90°
con presets, sincroniza el botón activo con `PathfindingSettings` y limita el
valor aplicado al rango nativo `0..=1000000`. Se añadieron las traducciones al
inglés y aserciones del catálogo. Validación: `cargo check -p
openttdrs-client --locked --offline`, Clippy estricto del binario cliente,
formato y `git diff --check` verdes; el test del binario quedó sin enlazar tras
una espera controlada y no se cuenta como pasado. #329/#567 permanecen abiertas
por reversa física completa, callbacks y cachés visuales NewGRF.

Corrección #329/#567-SHIP-YAPF-DEPOT-REVERSE (2026-09-16, `9b0e6c47`): al
liberar un barco, el controlador compara las rutas YAPF desde el origen
forward y su `ReverseTrackdir`, usando el perfil de velocidad del motor y las
penalizaciones navales configuradas en `pf.*`; ya no decide sólo por el primer
vecino de `Vehicle::path`. El tick autoritativo comparte esos settings con el
controlador y la regresión `ship_depot_reverse_compares_both_yapf_origins`
fija una red donde la rama inversa gana aunque el path visible empiece hacia
delante. Validación: `2804` tests de core pasados, `0` fallidos y `1` ignorado,
Clippy estricto de core/cliente, formato y `git diff --check` verdes. #329/#567
permanecen abiertas por callbacks y cachés visuales NewGRF restantes.

Corrección #329/#567-SHIP-YAPF-BLOCKED-REVERSE (2026-09-16, `8c93ac34`): la
reversa ante una vía bloqueada deja de comparar sólo longitudes geométricas y
usa una búsqueda YAPF por cada `Trackdir` de salida, con la velocidad efectiva
del motor, la clase mar/canal y las penalizaciones `pf.yapf.ship_curve*`. El
controlador propaga el catálogo y los settings también por los fallbacks de
acueducto; `ship_reverse_on_blocked_track_uses_weighted_yapf_cost` fija que un
rodeo de mar más largo gane a un canal corto pero penalizado. Validación: `2805`
tests de core pasados, `0` fallidos y `1` ignorado, Clippy estricto del núcleo y
del binario cliente, formato y `git diff --check` verdes. #329/#567 permanecen
abiertas por callbacks y cachés visuales NewGRF restantes.

Corrección #329/#567-SHIP-YAPF-PATHLESS-TRACK (2026-09-16, `dfe2fd92`):
`ChooseShipTrack` ya no usa distancia Manhattan cuando todavía no existe
`path_next`. Cada salida física candidata se evalúa con YAPF y el
`ShipPathCost` del motor activo, incluyendo clase mar/canal, velocidad y
penalizaciones `pf.yapf.ship_curve*`; el controlador, la caché y los saltos de
acueducto propagan catálogo y settings. El wrapper público conserva el perfil
default para callers legacy y la regresión naval fuerza que el coste ponderado
elija el canal o el mar correctamente. Validación: `2805` tests de core pasados,
`0` fallidos y `1` ignorado, Clippy estricto de core y del binario cliente,
formato y `git diff --check` verdes. #329/#567 permanecen abiertas por
callbacks y cachés visuales NewGRF restantes.

Corrección #329/#567-NEWGRF-CACHE-TEARDOWN (2026-09-16, `3c64fef3`): el
teardown de una sesión elimina ahora también las cachés de sprites NewGRF de
señales e industrias, que ya estaban registradas como recursos del
`WorldRenderPlugin` pero no figuraban en el reset/remove de salida. Ambas
implementan `clear`, reciben política de reset y se eliminan al volver a
`MainMenu`; el inventario de lifecycle y `leave_ingame_despawns_world_entities`
lo comprueban para evitar reutilizar handles o texturas de una partida
anterior. Validación: las dos regresiones dirigidas del cliente, Clippy
estricto, formato y `git diff --check` verdes. #329/#567 siguen abiertas por
la invalidación global de consumidores restantes, callbacks y scopes NewGRF.

Corrección #329/#567-ENGINE-PREVIEW-COMPANY-CARGO (2026-09-16, `2b5f24f0`):
`GetPreviewCompany` ya no ofrece un motor a cualquier empresa que tenga un
vehículo del mismo tipo. La selección ahora exige que el motor de la flota
pueda transportar carga, que su cargo actual esté en el cargo por defecto, la
`refit_mask` global o las listas CTT del motor nuevo, y conserva la excepción
nativa de trenes (pueden completar la composición con vagones). La regresión
`preview_scheduler_requires_vehicle_cargo_compatible_with_engine` cubre el
rechazo de un buque de mercancías para un petrolero y su aceptación al pasar a
petróleo. Validación: `2806` tests de core pasados, `0` fallidos y `1` ignorado,
Clippy estricto, formato y `git diff --check` verdes. #329/#567 permanecen
abiertas por callbacks de vehículos, invalidación de consumidores y scopes
NewGRF restantes.

Corrección #329/#567-VEHICLE-VISUAL-EFFECT-CONTEXT (2026-09-16, `6aa97ee9`):
los efectos visuales de vehículos ya evalúan `CBID_VEHICLE_VISUAL_EFFECT`
(`0x10`) y `CBID_VEHICLE_SPAWN_VISUAL_EFFECT` (`0x160`) con el contexto Action2
completo en el renderer autoritativo: consist, carga, badges, parámetros del
GRF, randomización, edad/velocidad y librea efectiva. La API conserva wrappers
legacy con writeback para callers que sólo tienen el vehículo, pero la ruta de
humo/chispas no vuelve a ejecutar CB10 con el contexto reducido ni pierde los
registros persistentes al invocar CB160. La regresión
`visual_effect_context_exposes_vehicle_variables_to_cb10` reproduce una
selección dependiente de `var 0xB4`; las ocho pruebas de efectos visuales,
incluidos offsets, cadenas, potencia ferroviaria y callback de desactivación,
también pasan. Validación completa: cliente `1544 passed; 2 ignored`, core
`2806 passed; 1 ignored`, Clippy estricto de core/cliente, formato y
`git diff --check` verdes. #329/#567 siguen abiertas por callbacks y
consumidores NewGRF todavía no cubiertos.

Corrección #326/#329-NEWGRF-RUNTIME-ONLY-VIEWS (2026-09-16, `050da4d3`): las
cachés de sprites planos de estación, industria, casa y objeto conservan ahora
el índice de vista solicitado cuando un Action2 runtime publica variantes sin
filas estáticas de preview. Antes todas esas orientaciones podían colisionar en
la clave cero y reutilizar la textura de otra dirección. El overlay plano de
estación también resuelve la vista runtime, en vez de consultar sólo
`newgrf_views`, por lo que un spec runtime-only ya no queda sin sprite. Las
regresiones `runtime_only_station_view_and_cache_keep_directional_sprite`,
`industry_runtime_only_cache_keeps_view_index`,
`house_runtime_only_cache_keeps_view_index` y
`object_runtime_only_cache_keeps_view_index` fijan handles y píxeles por
orientación; la suite dirigida runtime-only cubre siete casos. Validación
completa: cliente `1548 passed; 2 ignored`, Clippy estricto, formato y
`git diff --check` verdes. #326/#329/#567 permanecen abiertas por layouts,
paletas, callbacks y consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-CACHE-FINGERPRINT (2026-09-16, `725950a1`): las
cachés planas materializan ahora la vista Action2 una sola vez y calculan la
identidad del handle después de resolverla. El fingerprint incluye `var 1C`
(`last_result`) además de los registros temporales/persistentes ya soportados,
evitando reutilizar una textura cuando una cadena de procedimientos cambia el
resultado visual. El overlay plano de estación consume la vista ya resuelta y
no vuelve a ejecutar el grafo con un contexto distinto. La regresión
`object_runtime_cache_separates_previous_action2_result` comprueba handles y
píxeles rojo/azul; la suite completa queda en `1550 passed; 2 ignored`, con
Clippy estricto, formato y `git diff --check` verdes. #326/#329/#567 siguen
abiertas por layouts, paletas, callbacks y consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-FLAT-FINGERPRINT-CALLS (2026-09-16, `5ac3c30d`):
el fallback plano de road stops y la tesela plana de aeropuerto calculan ahora
su `runtime_fp` después de resolver la vista efectiva. El fingerprint del
layout compuesto se conserva por separado, mientras que la textura plana ya
incluye cualquier `var 1C` o registro escrito por su propia cadena Action2.
Validación dirigida: 34 pruebas de road stop y 4 de aeropuerto; suite completa
del cliente `1550 passed; 2 ignored`, Clippy estricto, formato y
`git diff --check` verdes. #326/#329/#567 permanecen abiertas por layouts,
paletas, callbacks y consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-REUSE-RESOLVED-VIEW (2026-09-16, `779f64c5`): los
call sites planos de casas, industrias y objetos ya no resuelven Action2 para
obtener offsets y vuelven a resolverlo dentro de la caché para crear la
textura. La vista materializada se calcula una vez y se entrega al helper
`handle_for_resolved_view`, manteniendo alineados píxeles, anclas y fingerprint
cuando intervienen `var 1C`, `STO` o procedimientos. Las 102 pruebas NewGRF y
la suite completa del cliente (`1550 passed; 2 ignored`) pasan, junto con
Clippy estricto, formato y `git diff --check`. #326/#329/#567 permanecen
abiertas por layouts, paletas, callbacks y consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-AIRPORT-FLAT-FRAME-CACHE (2026-09-16,
`aa810a3d`): la caché de la vista plana de `AirportTile` conserva ahora el
frame `m7` además del fingerprint Action2 final. Antes dos tiles del mismo
`gfx` podían compartir el primer handle aun cuando `newgrf_views` publicara
frames estáticos distintos; el namespace plano también quedó separado del
bloque de slots usado por layouts `TileSeq`. La regresión
`airport_flat_cache_keeps_static_animation_frames_separate` verifica handles y
bytes RGBA de ambos frames. Validación completa del cliente: `1551 passed; 2
ignored`, Clippy estricto del binario, formato y `git diff --check` verdes.
#326/#329/#567 permanecen abiertas por layouts, paletas, callbacks y
consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-AIRPORT-ANIMATION-SOUNDS (2026-09-16,
`e0e466d6`): las rutas de `AirportTile` conservan ahora los bits de sonido
`8..14` de CB152 (trigger) y CB153 (siguiente frame), junto con la coordenada
de la tesela, y los reproducen mediante el canal espacial/ambiental cuando el
scheduler, la carga, la aceptación, el vaciado o la construcción disparan la
animación. CB154 (speed callback) no genera sonido, de acuerdo con el flujo
upstream. Las animaciones de estación también conservan su origen y dejan de
interpretar el resultado de CB142 como sonido. La suite core queda en `2807
passed; 1 ignored`, la prueba dirigida de animación de estación en 12 casos,
con Clippy estricto, formato, chequeo del cliente y `git diff --check` verdes.
Esto cubre la propagación y espacialidad del sonido, no las foundations del
compositor, rotaciones runtime, paletas base/custom ni la delegación completa
de `StationScope`; #326/#329/#567 continúan abiertas.

Corrección #326/#329-NEWGRF-ROADSTOP-SCOPE-FINGERPRINT (2026-09-16,
`a50e729c`): el fingerprint de las vistas runtime de `RoadStop` incluye ahora
las variables directas `45`/`46` (zona y distancia al pueblo), `47`
(compañía), `F0` (facilidades) y `FA` (fecha). Antes dos paradas podían
reutilizar la primera textura del mismo spec aunque su Action2 consultara uno
de esos valores. La regresión
`road_stop_scope_variables_invalidate_fingerprint` separa los cinco casos;
la suite del cliente queda en `1552 passed; 2 ignored`, con 35 pruebas
dirigidas de road stops, Clippy estricto del binario, formato y
`git diff --check` verdes. #326/#329/#567 permanecen abiertas por layouts,
paletas, callbacks y consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-STATION-SCOPE-FINGERPRINT (2026-09-16,
`295bef63`): el fingerprint de las vistas runtime de `Station` incluye ahora
las variables directas que `StationScopeResolver` prepara para la tesela, la
estación, el aeropuerto, las facilidades y el historial: `41`, `45`, `46`,
`47`, `48`, `49`, `82`, `84`, `86`, `8A`, `F0`, `F1`, `F2`, `F3`, `F6`, `F7` y
`FA`. Antes dos estaciones podían reutilizar una textura del mismo spec pese
a que su Action2 leyera uno de esos valores. La regresión
`station_scope_variables_invalidate_fingerprint` separa los 17 casos; la
suite del cliente queda en `1553 passed; 2 ignored`, con 142 pruebas dirigidas
de Station, Clippy estricto del binario, formato y `git diff --check` verdes.
#326/#329/#567 permanecen abiertas por layouts, paletas, callbacks y
consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-AIRPORT-TILE-OVERRIDES (2026-09-16,
`28c171f4`, `93751d90`, `371031db`): el resolver `AirportTile` aplica ahora
`GetTranslatedAirportTileID` a los vecinos consultados por `0x62`, y la tabla
persistida de overrides llega también a los triggers de animación, al scheduler
y al compositor Bevy. Una tesela guardada con `m5=subst` vanilla vuelve a
resolver su gfx NewGRF tanto en layout/vista plana/foundation como en callbacks
de simulación. Las regresiones cubren `m5=24`, override `24→74` e id local del
GRF; pasaron los tests dirigidos de contexto, animación y render y Clippy
estricto. Esto corrige una subbrecha de representación persistida, pero no
cierra #326/#329/#567: siguen pendientes layouts/rotaciones exhaustivas,
paletas, callbacks y consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-OBJECT-SCOPE-FINGERPRINT (2026-09-16,
`0eebce78`): el fingerprint de las vistas runtime de `Object` incluye ahora
las variables directas `42`, `47` y `48` (fecha de construcción, color y vista)
que el resolver materializa para instancias construidas. Antes una variante
dependiente de la fecha podía reutilizar el handle de otro objeto con el mismo
spec/gfx; color y vista quedan también alineados con la clave de materialización.
La regresión `object_scope_variables_invalidate_fingerprint` separa los tres
casos; la suite del cliente queda en `1554 passed; 2 ignored`, con 55 pruebas
dirigidas de Object, Clippy estricto del binario, formato y `git diff --check`
verdes. #326/#329/#567 permanecen abiertas por layouts, paletas, callbacks y
consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-AIRPORT-RELATIVE-ORIGIN (2026-09-16,
`9c0b49c6`): `AirportTile` calcula ahora la variable `0x43` desde el origen
nativo `Station::airport.tile`, no desde `Station::pos` (que puede ser el
hangar o el ancla ferroviaria de una estación intermodal). El comando de
construcción conserva ese origen, el escritor STNN lo vuelve a emitir y el
importador lo recupera; saves JSON/fixtures antiguos usan `pos` como fallback.
Las regresiones cubren el valor relativo con anclas distintas y el round-trip
de `airport.tile`; la suite core queda en `2808 passed; 1 ignored`, con
Clippy, cliente, formato y `git diff --check` verdes. El bloque no cierra
#326/#329/#567: siguen pendientes foundations/rotaciones del compositor,
paletas y consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-AIRPORT-REHYDRATE-ORIGIN (2026-09-16,
`3df42a2e`): la rehidratación de `AirportTile` después de cargar un SAV usa
`Station::airport.tile` como ancla autoritativa cuando el campo nativo está
presente. La búsqueda por huella queda limitada a JSON/fixtures legacy que no
lo conservan; así un origen explícito incompatible no puede producir un
layout custom corrido a otra posición. La regresión
`explicit_airport_origin_does_not_reinfer_a_shifted_layout` cubre esa frontera;
la suite core queda en `2809 passed; 1 ignored` y Clippy estricto pasa. El
bloque no cierra #326/#329/#567: siguen pendientes foundations/rotaciones del
compositor, paletas y consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-AIRPORT-NEARBY-TYPES (2026-09-16, `a2964c14`):
`AirportTile 0x60` aplica las conversiones comunes de OpenTTD para árboles de
costa (`MP_WATER`) y waypoints viales (`MP_ROAD`) antes de codificar la
información vecina. Las regresiones cubren ambos tipos sin cambiar la
representación almacenada del mapa; #326/#329/#567 continúan abiertas por la
composición raster y los scopes NewGRF restantes.

Corrección #326/#329-NEWGRF-AIRPORT-NEARBY-Z (2026-09-16, `6fc377b8`): la
variable `AirportTile` `0x60` ahora codifica la altura vecina en píxeles para
GRF v7 y anteriores, y en niveles de tesela para GRF v8+, tal como
`GetNearbyTileInformation` de OpenTTD. La regresión
`airport_nearby_land_info_respects_grf_version_z_units` cubre ambas ramas y
conserva el tipo de tesela y el bit de pertenencia al aeropuerto. La suite core
queda en `2810 passed; 1 ignored`; #326/#329/#567 siguen abiertas por los
pendientes restantes del compositor y scopes NewGRF.

Corrección #326/#329-NEWGRF-AIRPORT-TROPIC-ZONE (2026-09-16, `a225cefe`):
`AirportTile` obtiene ahora `GetTerrainType` tropical desde los bits bajos de
`MAPT` (`TropicZone`), en lugar de interpretar `MAP7` —el frame de animación—
como una marca de desierto. La construcción de aeropuertos y estaciones
conserva ese nibble al convertir o limpiar la tesela, por lo que una pista
colocada en desierto/selva mantiene el valor que consultan `0x41` y `0x60`.
Las regresiones cubren selva, frame `MAP7` y una colocación sobre árbol tropical;
la suite core queda en `2813 passed; 1 ignored` y Clippy estricto pasa.
#326/#329/#567 continúan abiertas por la composición raster, foundations/
rotaciones y scopes NewGRF restantes.

Corrección #326/#329-NEWGRF-AIRPORT-ARCTIC-TERRAIN (2026-09-16,
`ed991210`): `AirportTile` ya no devuelve nieve para cualquier tesela ártica.
El contexto con línea de nieve reproduce `GetTerrainType`: estaciones,
aeropuertos, casas e industrias comparan `GetTileMaxZ`; agua y vacío comparan
`GetTileZ`; clear, rail, road y árboles consultan sus bits nativos de nieve,
densidad y sustrato. La nueva variante conserva la API legacy con la línea
por defecto y el renderer Bevy pasa la línea persistida del mundo a layout,
vista plana y callback de foundations. Las regresiones cubren la comparación
estricta con la línea, la altura máxima y los cinco formatos de suelo; la suite
core queda en `2815 passed; 1 ignored`, las 33 pruebas dirigidas del cliente y
Clippy estricto pasan. La animación/scheduler que aún usa wrappers legacy queda
separada para una etapa posterior; #326/#329/#567 continúan abiertas por
foundations/rotaciones completas, paletas y scopes/callbacks restantes.

Corrección #326/#329-NEWGRF-AIRPORT-ANIMATION-SNOW-LINE (2026-09-16,
`233569e5`): el contexto de `AirportTile` ya no pierde la línea de nieve al
entrar por `TileLoop`, avance periódico, construcción o triggers de carga y
aceptación. `GameState::snow_line_height` llega a `0x41` y a
`GetNearbyTileInformation (0x60)` mediante variantes explícitas del scheduler y
de los triggers con sonidos/RNG global; las APIs históricas conservan
`DEF_SNOW_LINE_HEIGHT`. La regresión
`airport_animation_scheduler_uses_effective_snow_line` diferencia CB152 y
CB153 con dos líneas efectivas, y la suite core queda en `2816 passed; 1
ignored`; Clippy core/cliente, compilación del cliente y `git diff --check`
verdes. Esto completa la subbrecha de propagación, pero no cierra
#326/#329/#567: siguen pendientes foundations/rotaciones exhaustivas, paletas,
callbacks y consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-CANAL-RESOLVER-SPLIT (2026-09-16,
`59261ba9`): la materialización de `CF_WATERSLOPE`, `CF_DIKES` y
`CF_RIVER_EDGE` conserva ahora el set Action1 elegido por `GetCanalSprite`
antes de ejecutar `GetCanalSpriteOffset`. El callback usa una copia del
contexto inicial, como el resolver independiente de OpenTTD; así un
`last_result`, registro temporal o procedure del callback no puede cambiar el
set base que usa el depósito naval, sus diques o los bordes del río. La
regresión `canal_offset_callback_does_not_change_base_action1_set` reproduce
una cadena que antes elegía otro set y verifica que sólo cambia el slot. Las
26 pruebas dirigidas de depósito naval, 22 de agua, 3 de `canal_spec` y
Clippy estricto pasan. Esto corrige una subbrecha de composición NewGRF; no
cierra #326/#329/#567, que siguen abiertas por layouts, paletas, callbacks y
consumidores restantes.

Corrección #326/#329-NEWGRF-AIRPORT-TILE-RANDOM-NIBBLE (2026-09-16,
`6243e322`): el contexto `AirportTile` y el replay determinista de callbacks
de animación usan ahora exactamente `GetStationTileRandomBits`: sólo
`MAP3[4..7]` entra en los bits 16..23 del random de la tesela. Antes se
copiaba todo `MAP3`, por lo que los campos bajos de la codificación de
estación podían cambiar grupos Action2 y CB152/CB153 sin modificar el random
nativo. Las regresiones `airport_context_uses_only_station_tile_random_nibble`
y `airport_animation_random_ignores_station_map3_low_nibble` fijan ambos
caminos; pasaron 80 pruebas de aeropuerto y Clippy estricto. Esto corrige la
semántica de randomización por tesela, pero no cierra #326/#329/#567: siguen
pendientes foundations/rotaciones completas, paletas, callbacks y
consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-AIRPORT-TREE-SHORE-TYPE (2026-09-16,
`06dde409`): `AirportTile 0x60` falsifica ahora `MP_WATER` sólo cuando
`GetTreeGround() == TREE_GROUND_SHORE`, igual que `GetNearbyTileInformation`;
un bosque con `WaterClass` válida pero suelo normal conserva `MP_TREES`. El bit
agua/costa se deriva del tipo efectivo, por lo que los árboles de orilla
reciben también la marca `MP_WATER` en el byte de terreno. Las regresiones
cubren ambos casos y la batería AirportTile queda en 81 pruebas, con Clippy
estricto y `git diff --check` verdes. Esto corrige una subbrecha de vecinos,
pero no cierra #326/#329/#567: siguen pendientes layouts/rotaciones,
paletas, callbacks y consumidores NewGRF restantes.

Corrección #326/#329-NEWGRF-AIRPORT-FACILITIES-SCOPE (2026-09-16,
`64256c24`): el `AirportScopeResolver` usado como padre de `AirportTile`
devuelve ahora la máscara persistida de `BaseStation::facilities` en `0xF0`.
Esto conserva facilities adicionales de estaciones importadas aunque
`StopKind` sólo represente la facilidad principal; las estaciones legacy con
máscara cero siguen usando el fallback derivado de `StopKind`. La regresión
cubre una máscara `0x09` y pasa junto con la batería AirportTile y Clippy
estricto. La corrección sigue siendo parcial respecto de #326/#329/#567:
quedan pendientes layouts/rotaciones, paletas, callbacks y consumidores
NewGRF restantes.

Corrección #326/#329-NEWGRF-AIRPORT-FACILITIES-FILTERS (2026-09-16,
`5decc184`): las rutas de `AirportTile` que identifican la estación padre y
sus teselas vecinas consultan ahora `Station::effective_facilities()`, por lo
que una estación intermodal con `StopKind` ferroviario pero `FACIL_AIRPORT`
persistida sigue resolviendo animación, `0x60` y `0x62`. La prueba usa una
estación Train + Airport con máscara `0x09`; pasan 81 tests AirportTile y
Clippy estricto. Esto no cierra #326/#329/#567: permanecen pendientes
layouts/rotaciones, paletas, callbacks y consumidores NewGRF.

Corrección #326/#329-NEWGRF-AIRPORT-ORPHAN-CHILD-OFFSET (2026-09-16,
`94e7bfaa`): la secuencia `TileLayout` de `AirportTile` reproduce ahora el
camino nativo de `DrawCommonTileSeq` cuando un child aparece antes de su
primer parent. Ese sprite se emite como `DrawGroundSprite` con sus offsets de
pantalla firmados, no como una pieza BUILD remapeada; conserva además el
vínculo con la foundation cuando la hay y el orden del pase ground cuando está
en plano. La regresión combina child huérfano, parent y child normal y verifica
posición, profundidad y relación de compositor; la batería dirigida de
AirportTile y Clippy estricto pasan. Esto corrige una subbrecha de composición,
pero no cierra #326/#329/#567: siguen pendientes otros productores/layouts,
rotaciones, paletas, callbacks y consumidores NewGRF.

Corrección #326/#329-NEWGRF-TILE-LAYOUT-ORPHAN-CHILD (2026-09-16,
`68077824`): la misma semántica de `DrawCommonTileSeq` se comparte ahora entre
`Station`, `RoadStop`/`RoadWaypoint` y `Object`. Un child previo al primer
parent se emite como `DrawGroundSprite` con `origin.x/y` como offsets de
pantalla firmados, conserva la profundidad del pase ground y, en pendiente,
se adjunta al parent de la foundation. Los children posteriores siguen usando
`AddChildSpriteScreen` y los parents mantienen sus bounds sortable. La prueba
de objeto verifica posición y profundidad, la batería de `TileLayout` cubre
estación/objeto/industria/aeropuerto y las regresiones de road stop/waypoint
quedan verdes junto con Clippy estricto. Esto corrige otra subbrecha de
composición, pero no cierra #326/#329/#567: siguen pendientes layouts
restantes, foundations/rotaciones exhaustivas, paletas, callbacks y
consumidores NewGRF.

Corrección #326/#329-NEWGRF-TILE-LAYOUT-CHILD-OFFSET-SIGNEDNESS (2026-09-16,
`16e4c7ee`): los offsets `origin.x/y` de children siguen ahora el contrato
del productor nativo: `DrawNewGRFTileSeq` los consume como bytes sin signo,
mientras `DrawRailTileSeq` conserva `int8_t`. La conversión compartida
recupera el byte crudo para casas, industrias, objetos y `AirportTile`, y
mantiene el camino firmado de estaciones, road stops y waypoints. Una
regresión de objeto usa `0xFC` y verifica el desplazamiento `252`; la batería
dirigida de TileLayout pasa con 23 pruebas y Clippy estricto. La corrección es
parcial y no cierra #326/#329/#567: continúan pendientes otros layouts,
foundations/rotaciones, paletas, callbacks y consumidores NewGRF.

Corrección #326/#329-NEWGRF-TILE-LAYOUT-CONSTRUCTION-STAGE (2026-09-16,
`3df1fe1c`): los `TileLayout` de casas e industrias aplican ahora
`GetConstructionStageOffset` al resolver cada referencia Action1. Se respeta
la regla nativa para sets de 1–4 sprites: las etapas intermedias reutilizan
arte cuando el set es corto y los sets de 3/4 sprites seleccionan sus variantes
de obra; las paletas Action1 siguen el mismo offset. Los flags `TLF_SPRITE` y
`TLF_PALETTE` conservan prioridad para offsets registrados. Las regresiones
cubren sets de 1, 2, 3 y 4 sprites y las etapas 0–3; pasan 29 pruebas core y 23
de composición cliente, con Clippy estricto. La corrección es parcial y no
cierra #326/#329/#567: siguen pendientes otros layouts, foundations/rotaciones,
paletas, callbacks y consumidores NewGRF.

Corrección #326/#329-NEWGRF-TILE-LAYOUT-PALETTE-MODIFIER-GUARD (2026-09-16,
`5580d7b9`): `TileLayout` respeta ahora el contrato de
`SpriteLayoutPaletteTransform`/`GroundSpritePaletteTransform`: una paleta
directa sólo se consume cuando la entrada tiene `TRANSPARENT` o `RECOLOUR`, y
el ground exige específicamente `RECOLOUR`. Sin el modifier, las paletas
especiales (compañía, crash, newspaper, bare-land, estructura, 2CC o
transparencia) se ignoran como en OpenTTD en lugar de hornear color o forzar un
fallback. La defensa se aplica tanto en el resolver core como en la caché de
imágenes Bevy; pasan 29 pruebas dirigidas de core, 14 de fábrica de imágenes y
Clippy estricto. La corrección es parcial y no cierra #326/#329/#567: siguen
pendientes composición destino, otros layouts, foundations/rotaciones,
callbacks y consumidores NewGRF.

Corrección #326/#329-NEWGRF-TILE-LAYOUT-GROUND-CATEGORY-ALPHA (2026-09-16,
`6d66e7f7`): los suelos de `TileLayout` usan ahora una ruta equivalente a
`GroundSpritePaletteTransform`, separada de la transparencia de categoría que
OpenTTD reserva para la secuencia `BUILD`. Se corrigieron los productores de
casa, industria, objeto, estación, road stop/waypoint y aeropuerto; además, el
suelo de industria vanilla y las capas de suelo de `StationGfx` aeroportuario
ya no se desvanecen al activar Buildings/Industries/Structures. Las paletas y
la máscara `PALETTE_TO_TRANSPARENT` se conservan mediante sus modifiers. Pasan
25 pruebas dirigidas de TileLayout y Clippy estricto. La corrección es parcial y
no cierra #326/#329/#567: siguen pendientes composición destino, otros
layouts, foundations/rotaciones, callbacks y consumidores NewGRF.

Corrección #326/#329-NEWGRF-INDUSTRY-ANIMATED-TRANSPARENCY (2026-09-16,
`5f2408b0`): `IndustryBuildingAnim` aplica ahora la transparencia de
`TO_INDUSTRIES` sólo al sprite BUILD animado. El suelo animado conserva alpha
1 porque OpenTTD lo entrega mediante `DrawGroundSprite` antes de abrir la
secuencia sortable del edificio. La sincronización se recalcula al cambiar el
frame o la preferencia; la regresión cubre ambos caminos y pasan 6 pruebas
dirigidas de `industry_anim` y Clippy estricto. La corrección es parcial y no
cierra #326/#329/#567.

Corrección #326/#329-NEWGRF-TILE-LAYOUT-DESTINATION-TRANSPARENCY (2026-09-16,
`b3615d7b`): las secuencias BUILD de casas, industrias, objetos, estaciones,
road stops/waypoints y aeropuertos usan ahora la máscara de destino nativa de
`DrawCommonTileSeq` cuando la categoría está en modo transparente. Las imágenes
Action1 reciben `PALETTE_MODIFIER_TRANSPARENT` y `PALETTE_TO_TRANSPARENT` (802)
antes de entrar a la caché; las referencias directas del atlas usan un
multiplicador negro con cobertura `64/255`. `OPAQUE` mantiene precedencia y el
suelo sigue opaco, fuera del stream BUILD. Pasan 17 pruebas de fábrica, 27 de
TileLayout, 29 del core y Clippy estricto. La corrección es parcial y no cierra
#326/#329/#567: siguen pendientes layouts, foundations/rotaciones, callbacks y
consumidores NewGRF.

Corrección #326/#329/#567-SHIP-DEPOT-DESTINATION-TRANSPARENCY (2026-09-16,
`b7ed43ea`, ajuste de traza `6c5b22d7`): `DrawWaterTileStruct` del depósito naval reproduce ahora la
transparencia de destino de `AddSortableSpriteToDraw`: las seis capas
4070..4075 usan la máscara equivalente a `PALETTE_TO_TRANSPARENT` (802) cuando
`TO_BUILDINGS` está en modo transparente; la traza conserva el draw como no
fallback, que es el significado de su campo correspondiente.
El agua, los diques, los bordes y el suelo permanecen opacos; el modo oculto
sigue suprimiendo sólo la estructura, como en `DrawWaterDepot`. Las regresiones
del depósito pasan con 27 pruebas, además de las baterías TileLayout y Clippy
estricto. Esta subbrecha queda corregida, pero no cierra #326/#329/#567:
continúan pendientes YAPF/regiones de agua, callbacks NewGRF, composición
global y comparación de framebuffer.

Corrección #326/#329/#567-DEPOT-BUILD-DESTINATION-TRANSPARENCY (2026-09-16,
`2bc07e00`): las fachadas BUILD de depósitos ferroviarios y viales, incluidas
las vistas NewGRF y los reemplazos Action5 de tranvía, pasan ahora por la
misma máscara de destino equivalente a `PALETTE_TO_TRANSPARENT` (802) cuando
`TO_BUILDINGS` está en modo transparente. La conversión se centraliza en los
parents de fachada; la catenaria, los overlays y todos los suelos conservan
sus contratos independientes. Pasan 100 regresiones focalizadas de depósitos
y Clippy estricto. La corrección es parcial y no cierra #326/#329/#567:
quedan otros producers BUILD, callbacks/consumidores NewGRF, composición
global y comparación de framebuffer.

Corrección #326/#329/#567-STATION-AIRPORT-BUILD-DESTINATION-TRANSPARENCY
(2026-09-16, `31aed2db`): las capas BUILD vanilla de estaciones ferroviarias
y waypoints (excepto el contrato especial del techo de vidrio), muelles y
boyas, junto con las capas `StationGfx` de aeropuertos y el fallback plano de
`AirportTile`, usan ahora la máscara de destino equivalente a
`PALETTE_TO_TRANSPARENT` (802) cuando `TO_BUILDINGS` está transparente. Los
suelos de muelle/aeropuerto, overlays de vía y catenaria permanecen fuera de
la máscara. Pasan 142 pruebas filtradas por `station` y Clippy estricto. La
corrección es parcial y no cierra #326/#329/#567: siguen pendientes los
layouts restantes, callbacks/consumidores NewGRF, composición global y
comparación de framebuffer.

Corrección #326/#329/#567-ROAD-STOP-BUILD-DESTINATION-TRANSPARENCY
(2026-09-16, `4320fe6e`): las capas BUILD vanilla de paradas bus/camión,
incluidas las variantes drive-through y Action5, pasan por el parent común
con la máscara de destino equivalente a `PALETTE_TO_TRANSPARENT` (802) cuando
`TO_BUILDINGS` está transparente. La vista plana custom y los children de
waypoint reciben la misma máscara; el `TileLayout` custom conserva su decisión
por entrada (`OPAQUE`). Pasan 35 pruebas de `road_stop`, 16 de
`road_waypoint` y Clippy estricto. La corrección es parcial y no cierra
#326/#329/#567: quedan callbacks/consumidores NewGRF, composición global y
comparación de framebuffer.

Corrección #326/#329/#567-DIRECT-STATION-NEWGRF-BUILD-TRANSPARENCY
(2026-09-16, `7d35fc72`): la vista directa de estación ferroviaria NewGRF que
reemplaza la secuencia final de `DrawRailTileSeq` usa ahora la máscara de
destino equivalente a `PALETTE_TO_TRANSPARENT` (802) cuando `TO_BUILDINGS`
está transparente. No altera el `TileLayout` por entrada ni el techo de vidrio
calibrado. Las 142 pruebas de `station`, Clippy estricto y el formato pasan;
la corrección es parcial y no cierra #326/#329/#567.

Corrección #326/#329/#567-BRIDGE-STRUCTURE-DESTINATION-TRANSPARENCY
(2026-09-16, `eb105e5f`): las piezas estructurales de puentes vanilla y
custom —tablero, barandilla, rampas, pilares y sus capas directas NewGRF— usan
ahora la máscara de destino equivalente a `PALETTE_TO_TRANSPARENT` (802) cuando
`TO_BRIDGES` está transparente. Bajo `TO_STRUCTURES`, el HQ, los hitos vanilla
y las vistas planas de objetos NewGRF reciben el mismo tratamiento; la ruta
`TileLayout` por entrada conserva `OPAQUE` y su materialización propia. Suelo,
fundaciones y catenaria quedan fuera de esta máscara. Pasan 78 pruebas de
puentes, 2 regresiones de estructuras, Clippy estricto y formato. La corrección
es parcial y no cierra #326/#329/#567: siguen pendientes otros producers BUILD,
callbacks/consumidores NewGRF, composición global y comparación de framebuffer.

Corrección #326/#329/#567-TEXT-EFFECT-VISIBILITY (2026-09-16, `8b92e5ab`):
los popups de ingresos y la etiqueta de carga de diagnóstico respetan ahora
`TO_TEXT` como `DrawTextEffects`: transparente y oculto omiten el dibujo
completo, en lugar de aplicar alpha blanco. Las entidades conservan duración,
movimiento y estado mientras están invisibles, y reaparecen sin reiniciarse al
volver a visible. También se elimina el helper de alpha de texto que quedó
sin consumidores. Pasan 1 regresión de modos, 3 de popups y 3 de etiquetas de
vehículos, además de Clippy estricto. La corrección es parcial y no cierra
#326/#329/#567: falta completar otros efectos de viewport y la comparación de
framebuffer.

Corrección #326/#329/#567-HOUSE-INDUSTRY-DESTINATION-TRANSPARENCY (2026-09-16,
`811d453c`): las capas BUILD planas vanilla y las vistas directas NewGRF de
casas e industrias usan ahora la máscara de destino equivalente a
`PALETTE_TO_TRANSPARENT` (`802`) cuando `TO_HOUSES` o `TO_INDUSTRIES` están
transparentes. Las casas ya no ejecutan el ascensor/draw-proc después de
enviar un edificio transparente; las industrias tampoco conservan sus
`draw_proc` después del edificio. Las capas BUILD animadas de industria
reutilizan la misma máscara al cambiar de frame, mientras ground y
fundaciones permanecen opacos. Pasan 85 pruebas filtradas de industria/casas
y Clippy estricto. La corrección es parcial y no cierra #326/#329/#567:
siguen pendientes otros productores, efectos, callbacks/consumidores NewGRF,
composición global y comparación de framebuffer.

Corrección #326/#329/#567-VEHICLE-SPRITESTACK-COMBINE-SEGMENTED (2026-09-16,
`76b7f9de`): las capas 1–7 de `EngineMiscFlag::SpriteStack` dejan de ser
children visuales sin contrato de `StartSpriteCombine`. Cada cuerpo y cada
unidad de consist conserva su propio parent, usa el mismo `Vehicle::bounds`
que el C++ para la promoción, mantiene el ordinal de la secuencia y publica
la fuente completa del `Sprite`/`Transform` para clipping por banda. Las
ranuras que el callback no resuelve se ocultan y pierden esos metadatos, por
lo que no pueden reaparecer como capas falsas. La regresión verifica siete
capas de cabeza, la capa del trailer y que no se crucen sus parents; pasan
1.577 tests del cliente, 2 ignorados y Clippy estricto. La corrección es
parcial y no cierra #326/#329/#567: siguen pendientes otros combines,
producers, callbacks/consumidores NewGRF, composición global y framebuffer.

Corrección #326/#329/#567-INDUSTRY-EFFECT-VISIBILITY (2026-09-16,
`717c8587`): `EV_CHIMNEY_SMOKE`, `EV_COPPER_MINE_SMOKE` y `EV_BUBBLE` siguen
el contrato nativo de `DoDrawVehicle`: bajo `TO_INDUSTRIES` transparente u
oculto se mantienen vivos para conservar su ciclo, pero su `Visibility` queda
oculta; al volver a visible reaparecen sin reiniciar la animación. Se elimina
el alpha blanco genérico que los hacía parecer edificios transparentes. Pasan
46 pruebas focalizadas de humo/burbujas y Clippy estricto. La corrección es
parcial y no cierra #326/#329/#567: quedan otros efectos/producers,
callbacks/consumidores NewGRF, composición global y comparación de framebuffer.

Corrección #326/#329/#567-DIRECT-DEPOT-ROADSTOP-BUILD-TRANSPARENCY
(2026-09-16, `899dcc08`): las fachadas BUILD directas de paradas bus/camión
y depósitos rail/road —incluidos reemplazos Action5 y vistas NewGRF— dejan de
usar el alpha blanco genérico y reciben la máscara de destino equivalente a
`PALETTE_TO_TRANSPARENT` (`802`) bajo `TO_BUILDINGS`. Las secuencias
`TileLayout` conservan el color intermedio porque después resuelven
`OPAQUE`/paleta por entrada. Pasan 135 pruebas focalizadas de road stops y
depósitos, además de Clippy estricto. La corrección es parcial y no cierra
#326/#329/#567: siguen pendientes otros producers, callbacks/consumidores
NewGRF, composición global y comparación de framebuffer.

Corrección #326/#329/#567-TREE-CANOPY-DESTINATION-TRANSPARENCY (2026-09-16,
`2b5cc62f`): las copas del pase `DrawTile_Trees` usan ahora la máscara de
destino equivalente a `PALETTE_TO_TRANSPARENT` (`802`) cuando `TO_TREES` está
transparente. El suelo y sus variantes de pendiente siguen en el pase ground;
las capas combinadas comparten la decisión del parent sortable. Pasan 6
regresiones de árboles/capas combinadas y Clippy estricto. La corrección es
parcial y no cierra #326/#329/#567: quedan otros producers, efectos,
callbacks/consumidores NewGRF, composición global y comparación de framebuffer.

Corrección #326/#329/#567-ROADSIDE-DETAIL-DESTINATION-TRANSPARENCY
(2026-09-16, `c490f712`): los detalles `DrawRoadDetail` de calles respetan
ahora el contrato nativo de transparencia e invisibilidad: los faroles usan
`TO_HOUSES` y los árboles laterales `TO_TREES`. En modo transparente ambos
usan la máscara de destino equivalente a `PALETTE_TO_TRANSPARENT` (`802`), y
en modo oculto no se crean sus parents sortables. El suelo, las obras, los
overlays y la catenaria no heredan estos bits. Pasan 31 pruebas de transporte
y Clippy estricto. La corrección es parcial y no cierra #326/#329/#567:
quedan otros producers, efectos, callbacks/consumidores NewGRF, composición
global y comparación de framebuffer.

Corrección #326/#329/#567-LOCK-STRUCTURE-DESTINATION-TRANSPARENCY
(2026-09-16, `0256f78b`): las piezas estructurales de `DrawWaterLock` respetan
ahora `TO_BUILDINGS`: custom, Action5 y fallback vanilla usan la máscara de
destino equivalente a `PALETTE_TO_TRANSPARENT` (`802`) en modo transparente,
y no crean parents en modo oculto. El fallback compuesto sólo se separa en
esos modos, manteniendo el agua ground visible/animada y sin aplicar el bit a
diques, bordes ni superficies. Pasan 24 pruebas focalizadas y Clippy estricto.
La corrección es parcial y no cierra #326/#329/#567: quedan otros producers,
efectos, callbacks/consumidores NewGRF, composición global y comparación de
framebuffer.

Corrección #326/#329/#567-CATENARY-DESTINATION-TRANSPARENCY (2026-09-16,
`a3c14603`): la catenaria de rail, carretera, estaciones, depósitos, túneles
y puentes usa ahora la máscara de destino equivalente a
`PALETTE_TO_TRANSPARENT` (`802`) cuando `TO_CATENARY` está transparente:
negro con cobertura `64/255`, en lugar de blanco con alpha `0,45`. Las vistas
custom `ROTSG_CATENARY_BACK/FRONT` de carretera sobre puentes reciben la misma
decisión; las superficies, overlays y la catenaria oculta conservan sus
contratos independientes. Pasan 64 pruebas filtradas de catenaria y Clippy
estricto. La corrección es parcial y no cierra #326/#329/#567: siguen
pendientes composición global, callbacks/consumidores NewGRF y comparación de
framebuffer.

Corrección #326/#329/#567-SIGN-STATION-LABEL-TRANSPARENCY (2026-09-16,
`c8c7fd87`): los carteles de usuario respetan ahora la separación nativa de
`TO_SIGNS`: `TransparentRect` usa la máscara de destino equivalente a
`PALETTE_TO_TRANSPARENT` (`802`) y conserva texto blanco opaco; los carteles
de GameScript siguen sin marco. Las estaciones y waypoints transparentes ya
no dibujan panel y usan el tono `SHADE_LIGHTER` de la rampa de compañía,
incluido el gris de estaciones sin propietario o sin facilities. El modo
oculto continúa suprimiendo sólo los carteles de usuario, como
`ViewportAddKdtreeSigns`; el nombre de estación mantiene su contrato propio.
Pasan 3 pruebas de carteles, 6 de estaciones y Clippy estricto. La corrección
es parcial y no cierra #326/#329/#567: siguen pendientes otros producers,
callbacks/consumidores NewGRF, composición global y comparación de framebuffer.

Corrección #326/#329/#567-BRIDGE-RAMP-MIDDLE-TRANSPARENCY (2026-09-16,
`70c8a2c5`): las rampas/cabeceras de puente conservan la representación sólida
de OpenTTD aunque `TO_BRIDGES` esté transparente u oculto; esa preferencia se
aplica sólo a la estructura del vano. En los segmentos intermedios, el deck
de carretera/tranvía, los overlays Action5/custom y la reserva PBS usan la
máscara de destino equivalente a `PALETTE_TO_TRANSPARENT` (`802`). La
decisión de `TO_CATENARY` permanece independiente. Pasan 79 pruebas de
puente, incluida la regresión de rampas y colores. La corrección es parcial y
no cierra #326/#329/#567: siguen pendientes otros producers, callbacks/
consumidores NewGRF, composición global y comparación de framebuffer.

Corrección #326/#329/#567-INDUSTRY-FIZZY-REAL-CLOCK (2026-09-16,
`2a99e89f`): la animación de paleta `fizzy_drink` de las industrias Toyland
usa ahora el reloj real de presentación, como `DoPaletteAnimations` de
OpenTTD. Antes dependía de `Time<Virtual>` y cambiaba de cadencia al variar la
velocidad de la simulación; la pausa y el ritmo autoritativo de la industria
siguen siendo independientes. Pasan 2 pruebas focalizadas y formato estricto.
La corrección es parcial y no cierra #326/#329/#567: quedan otros ciclos de
paleta, producers, callbacks/consumidores NewGRF, composición global y
comparación de framebuffer.

Corrección #326/#329/#567-DYNAMIC-VISUAL-REMAP (2026-09-16, `8f325966`): las
entidades transitorias de vehículos, OVNIs, FX, humo de vehículos, burbujas,
popups de ingresos y destellos de construcción ya no se destruyen al cambiar
la representación visual del mismo mapa. La reconstrucción evita duplicar
vehículos; una carga de partida o el cambio al overview sí elimina esos
visuales, y al volver al detalle crea la flota una sola vez. Las animaciones
ligadas a una tesela continúan regenerándose porque dependen del contenido
materializado del mapa. Pasan 1.575 tests del cliente, 11 tests de `world` y
Clippy estricto del binario. La corrección es parcial y no cierra
#326/#329/#567: siguen pendientes otros producers, efectos, callbacks/
consumidores NewGRF, composición global y comparación de framebuffer.

Corrección #326/#329/#567-PALETTE-REAL-CLOCK (2026-09-16, `8cd4cbd2`): los
ciclos de paleta de agua y faro/estadio usan ahora `Time<Real>`, igual que el
consumidor de fuego de refinería y el ciclo `fizzy_drink`. Cambiar la velocidad
de la simulación ya no acelera ni ralentiza estos ciclos de presentación; el
run condition de animación completa sigue respetando la pausa y la preferencia
del usuario. Pasan 2 pruebas del faro y 5 del agua, además de Clippy estricto.
La corrección es parcial y no cierra #326/#329/#567: quedan la cadencia exacta
del contador de paleta al pausar, otros producers, callbacks/consumidores
NewGRF, composición global y comparación de framebuffer.

Corrección #326/#329/#567-PALETTE-PAUSE-CLOCK (2026-09-16,
`ae70e27d`): los consumidores de paleta comparten ahora un contador de
presentación que acumula `Time<Real>` sólo cuando el gate de animación completa
está habilitado y la partida no está pausada. Agua, fuego de refinería,
`fizzy_drink`, faro/estadio y radio dejan de mantener relojes independientes:
al pausar no consumen tiempo ni saltan de fase al reanudar, y la velocidad de
la simulación no altera su cadencia. Pasan 16 pruebas focalizadas, 1.576 tests
del cliente, 2 ignorados y Clippy estricto del binario. La corrección es
parcial y no cierra #326/#329/#567: siguen pendientes la cadencia entera exacta
del contador nativo, otros producers/ciclos, callbacks/consumidores NewGRF,
composición global y comparación de framebuffer.

Corrección #326/#329/#567-PALETTE-EXACT-COUNTER (2026-09-16,
`8424a54a`): el reloj de presentación deja de aproximar el ciclo con segundos
y conserva el contador `u16` de `DoPaletteAnimations`, incrementado en `8` por
cada pasada elegible. Las fases de agua, fuego, `fizzy_drink`, faro/estadio y
radio usan directamente las macros nativas `EXTR`/`EXTR2`, incluida la
truncación de 16 bits y el sentido inverso de los ciclos. Pasan 569 pruebas
render ejecutables, 1 ignorada, 1.577 tests del cliente, 2 ignorados y Clippy
estricto del binario. La corrección es parcial y no cierra #326/#329/#567:
siguen pendientes otros producers/ciclos, callbacks/consumidores NewGRF,
composición global y comparación de framebuffer.

Corrección #326/#329/#567-TUNNEL-PORTAL-SEGMENTED (2026-09-16,
`c7495351`): la fachada `RTSG_TUNNEL_PORTAL` custom que se combina con la
catenaria ferroviaria publica ahora la fuente completa del sprite y su
transform original, igual que la base Action5. El sorter puede recortar y
promover ambas capas por banda nativa sin mover globalmente el PNG que debe
permanecer en la boca del túnel. La regresión NewGRF verifica dos children y
dos fuentes segmentadas bajo el mismo cable; pasan 1.577 tests del cliente,
2 ignorados y Clippy estricto del binario. La corrección es parcial y no
cierra #326/#329/#567: siguen pendientes otros combines, producers,
callbacks/consumidores NewGRF, composición global y comparación de framebuffer.

Corrección #326/#329/#567-BRIDGE-COMBINE-SEGMENTED (2026-09-16,
`766ae4b7`, `697ea82c`): los children combinados de puentes conservan ahora
el contrato de clipping por banda. La baranda frontal vanilla o Action0 bajo
la catenaria, y los overlays de catenaria trasera, deck Action5, reserva PBS y
tranvía que ya tienen bounds nativos, publican `PromotableChild`,
`SegmentedChild` y la fuente completa del sprite/transform. El sorter puede
promover o recortar cada capa sin romper el vínculo con el parent del puente;
las regresiones cubren estructura frontal, catenaria trasera, tranvía y PBS.
Pasan 74 pruebas filtradas de puente y Clippy estricto del binario. La
corrección es parcial y no cierra #326/#329/#567: siguen pendientes los
overlays específicos NewGRF sin bounds reconstruidos, otros combines,
producers, callbacks/consumidores NewGRF, composición global y framebuffer.

Corrección #326/#329/#567-BRIDGE-ROAD-GROUPS-SEGMENTED (2026-09-16,
`959a57e8`): los grupos `ROTSG_BRIDGE`, `ROTSG_OVERLAY` y
`ROTSG_CATENARY_BACK` específicos de RoadType usan ahora las mismas cajas
`back_bounds` de `DrawBridgeRoadBits` que sus equivalentes vanilla. Sus
children conservan fuente completa, bounds, orden local y una identidad de
sorting determinista en el rango separado de los sprites del baseset; la
catenaria frontal sigue siendo el parent del bloque delantero y su baranda
continúa como child segmentado. La regresión NewGRF verifica las tres capas
traseras y la suite completa queda en 1.577 tests, 2 ignorados, con Clippy
estricto del binario. La corrección es parcial y no cierra #326/#329/#567:
siguen pendientes otros producers, combines fuera de puentes,
callbacks/consumidores NewGRF, composición global y framebuffer.

Corrección #326/#329/#567-FIELD-FENCE-COMBINE-SEGMENTED (2026-09-16,
`8605cac0`): las cercas de `DrawClearLandFence` dejan de emitirse como
sprites independientes. La primera cerca visible abre el parent del
`StartSpriteCombine` y las restantes conservan `PromotableChild`,
`SegmentedChild` y la fuente completa para que el sorter pueda recortar el
bloque por banda sin perder el orden NW→NE→SW→SE. El parent usa el prisma
16×16×(4+pendiente) del C++ y los offsets laterales sólo afectan la imagen.
La regresión de campos verifica los cuatro sprites, el bounds y los tres
children segmentados; pasan 1.577 tests del cliente, 2 ignorados y Clippy
estricto. La corrección es parcial y no cierra #326/#329/#567: siguen
pendientes otros combines, producers, callbacks/consumidores NewGRF,
composición global y comparación de framebuffer.

Corrección #326/#329/#567-STATION-CUSTOM-FOUNDATIONS (2026-09-16,
`8f2e49cd`, `165ff353`): los cimientos custom de estaciones ferroviarias ya
resuelven el callback Action2 con `param1=2`, `layout` y `edge_info`, incluido
el offset de registro `0x100`. Las tablas extendida y compuesta de OpenTTD se
reproducen en `core`; el renderer conserva el prisma nativo 16×16×7, la
superficie nivelada y el vínculo del bloque combinado mediante children
promovibles/segmentados con fuente completa. Si no se puede materializar el
bloque custom, se mantiene el fallback de foundation vanilla. La corrección
es parcial: siguen pendientes otros productores/callbacks NewGRF, captura
raster y composición global; no se cierran #326/#329/#567.

Corrección #326/#329/#567-TREE-CLIMATE-LAYOUTS (`72a40e20`, 2026-09-16): el
renderer de `MP_TREES` conserva ahora el tipo global de `m3` en lugar de
reducirlo a las 12 especies templadas. El extractor genera los sprites y
metadatos `1576..2009`, las 196 filas climáticas de `tree_land.h` y las 32
filas árticas adicionales que OpenTTD selecciona sobre nieve densa. La
regresión cubre rangos temperate/ártico/tropical/toyland, densidad y nieve;
la suite del cliente pasa con 1.580 tests, 2 ignorados y Clippy estricto.

Corrección #326/#329/#567-TREE-TOYLAND-PALETTE (`bf71e943`, 2026-09-16): las
entradas toyland con `PALETTE_TO_*` ya conservan la paleta por capa después de
ordenar las copas y usan copias RGBA horneadas fuera del atlas. La prueba de
spawn verifica `TREE_TOYLAND`, `0x79b`, `PALETTE_TO_YELLOW` y la textura
recoloreada; la caché valida todas las combinaciones y las siete etapas de
crecimiento. Pasan 1.583 tests del cliente, 2 ignorados y Clippy estricto.
El hueco `tree_391` es un sprite 1×1 real del NFO y no lo referencia ninguna
fila vanilla. Ambas correcciones son parciales para #326/#329/#567: no
cierran las issues madre mientras sigan pendientes otros producers/callbacks,
composición global y comparación de framebuffer.

Corrección #326/#329/#567-AIRPORT-TILE-PSA-SCOPES (`8b5eb1e6`, `0c482f3f`,
2026-09-16): el contexto `AirportTile` ya no expone como propio el registro
persistent `7C` del aeropuerto. El evaluador distingue disponibilidad por
scope: un `7C` self no disponible toma el fallback de Action2 y `\2psto` no
materializa un mapa local; el scope padre conserva la lectura/escritura del
PSA disponible en el modelo actual. Se agregaron regresiones del evaluador y
del contexto; pasan 2.824 tests de `openttdrs-core`, 1 ignorado y Clippy
estricto. La corrección evita la fuga de estado, pero es parcial: aún debe
desacoplarse, si el replay SAV lo exige, el backing store del PSA del
aeropuerto respecto del almacenamiento compartido de la estación; no se
cierran #326/#329/#567.

Corrección #326/#329/#567-AIRPORT-TILE-NEARBY-TYPES (`6bb40854`, 2026-09-16):
`GetNearbyTileInformation` para `AirportTile` conserva ahora
`MP_TUNNELBRIDGE=9` en túneles y puentes ferroviarios o viales, y mantiene los
tipos nativos no cero de mapas importados, incluido `MP_OBJECT=10`. Antes el
modelo reducía esas estructuras a rail/road o a `MP_CLEAR`, alterando la
palabra `0x60` que reciben los callbacks. La regresión cubre los dos caminos
y la palabra empaquetada; pasan 2.825 tests de `openttdrs-core`, 1 ignorado y
Clippy estricto. Es una corrección parcial del scope vecino y no cierra
#326/#329/#567.

Corrección #326/#329/#567-AIRPORT-TILE-OILRIG-BOUNDARY (`fcd02189`,
2026-09-16): el runtime separa ahora `IsAirport(tile)` de la facilidad aérea
de `BaseStation`. Un `OilRig` conserva su servicio aéreo y su entrada en
`airport_tiles` para FTA, servicing y render de agua, pero una tesela cuyo
`MAP6` declara `StationType::Oilrig` ya no entra en el contexto `AirportTile`,
en `TileBelongsToAirport`, en la animación legacy ni en los candidatos o
anclas del scheduler NewGRF. Las estaciones mixtas siguen siendo válidas si
contienen al menos una tesela Airport real. Las regresiones cubren Action2,
animación, radar y exclusión del scheduler; pasan 2.827 tests de
`openttdrs-core`, 1 ignorado y Clippy estricto de producción (`--lib`). El
alcance `--all-targets` mantiene 261 lints preexistentes en tests y no se
mezcla en este bloque. La corrección es parcial y no cierra #326/#329/#567.

Corrección #326/#329/#567-AIRPORT-TILE-DIRECT-TRANSPARENT (`c753924f`,
2026-09-16): las referencias directas de `AirportTile` que usan
`PALETTE_TO_TRANSPARENT` (`802`) ya no degradan todo el layout al fallback.
`ground` exige el modificador nativo `RECOLOUR` y `BUILD` el modificador
`TRANSPARENT`, conserva `OPAQUE` cuando está presente y aplica la máscara
negra de destino sobre el sprite del atlas. Las paletas 2CC y custom siguen
requiriendo sprites decodificados/mapas Action5 y permanecen acotadas como
pendientes. Las regresiones cubren namespace, geometría y ambas rutas de
materialización; la suite completa del cliente pasa con 1.583 tests, 2
ignorados. Es una corrección parcial y no cierra #326/#329/#567.

Evidencia #326/#567-SHIP-DEPOT-RASTER-CROP (2026-09-16): la captura
determinista del fixture naval `mvp_openttd_ship.sav`, a 512×512, zoom 1 y
origen 32,32, compara el renderer Bevy contra OpenTTD 15.3. El framebuffer
completo difiere en 1 de 262.144 píxeles; ese píxel está en la boya vecina
(`x=256,y=245`), no en el depósito. El recorte de 120×90 que contiene la
estructura del depósito da `AE=0`: las fachadas 4070..4075, sus anclas y la
composición naval visible quedan exactamente iguales en esta evidencia.
Esto valida la ruta global para este caso aislado, pero no cierra #326/#567:
siguen pendientes la matriz completa de vecinos/callbacks, clipping y otros
casos de composición; el píxel de la boya queda separado como próximo
residual de captura.

Corrección #326/#329/#567-PALETTE-INITIAL-PHASE (`5aa725c7`, 2026-09-16): el
reloj compartido de paleta comienza en `8`, igual que la primera pasada de
`DoPaletteAnimations` ejecutada por `GfxInitPalettes` en OpenTTD. Las boyas
vanilla nuevas o reconstruidas se sincronizan con el frame RGBA de esa fase
actual aunque `FullAnimation` esté congelado; las boyas custom y el gate de
animación no se mezclan. La captura limpia del fixture
`mvp_openttd_ship.sav` (512×512, zoom 1, centro 32,32, 60 frames) queda en
`0/262.144` píxeles distintos, sin traslación ni hotspots; el recorte del
depósito sigue siendo `AE=0`. Pasan 1.585 tests del cliente, 2 ignorados y
Clippy estricto. Esto valida una escena y su estado inicial, no cierra
#326/#329/#567: permanecen la matriz amplia de depósitos/vecinos, callbacks,
otros producers y el compositor global.

Corrección #326/#329/#567-BRIDGE-SPECIFIC-ORPHAN (`9b0bfbd3`, 2026-09-16):
cuando un grupo específico NewGRF de puente (`ROTSG_BRIDGE`, `ROTSG_OVERLAY` o
catenaria) sí resuelve una imagen pero la fachada trasera combinada no pudo
materializarse, el fallback ya no deja el sprite fuera del compositor. La
imagen conserva su ancla visual y pasa a ser un `ViewportSortableParent`
autónomo con la misma caja `AddSortableSpriteToDraw`, profundidad e índice de
inserción; la ruta normal continúa usando `ViewportSortableChild` segmentado
del parent trasero. La regresión
`orphan_bridge_specific_group_becomes_sortable_parent` comprueba bounds
`16×16×1`, Z de origen y ausencia de child artificial; las cuatro regresiones
de `bridge_middle` existentes también pasan. La suite del cliente queda en
1.586 tests, 2 ignorados y Clippy estricto verde. Es un fallback acotado: no
cierra #326/#329/#567, que aún requieren la matriz global de bridges, otros
combines, callbacks y comparación raster.

Corrección #326/#329/#567-BRIDGE-PBS-ORPHAN (`a9bc705a`, 2026-09-16): la
reserva PBS de un puente que resuelve su sprite pero no consigue materializar
la fachada trasera tampoco queda ya como sprite suelto. Comparte el fallback
sortable autónomo con los grupos específicos, conservando `BridgeTracePlacement`,
la caja nativa, profundidad e índice de inserción; cuando existe la fachada,
la reserva continúa siendo child segmentado del parent combinado. Pasan 75
pruebas focalizadas de puentes, 1.586 tests del cliente, 2 ignorados y Clippy
estricto. Es una corrección de composición acotada y no cierra #326/#329/#567:
siguen pendientes otros combines/producers, callbacks y comparación raster.

Corrección #326/#329/#567-BRIDGE-VANILLA-ORPHAN (`211bb551`, 2026-09-16):
la catenaria trasera vanilla, el deck Action5 y el overlay de tranvía que
resuelven una imagen sin fachada trasera ahora usan también un
`ViewportSortableParent` autónomo. Conservan la geometría de
`BridgeTracePlacement`, la profundidad y el ordinal de `DrawBridgeMiddle`; con
fachada disponible permanecen children segmentados del parent combinado. La
regresión cubre los tres roles huérfanos y pasa junto con 76 pruebas de puente,
1.587 tests del cliente, 2 ignorados y Clippy estricto. Es una corrección
acotada de composición: #326/#329/#567 siguen abiertas por otros combines,
producers, callbacks y comparación raster.

Corrección #326/#329/#567-AIRPORT-TILE-FLAT-COMPOSITOR (`20a3df19`,
2026-09-16): la ruta de compatibilidad de vistas planas Action1/3 de
`AirportTile` ya no emite un sprite suelto cuando no hay foundation: conserva
la semántica `sortable` de la traza con `ViewportSortableParent`, bounds
derivados de offsets/dimensiones, profundidad de fuente e índice de inserción.
Sobre una foundation el sprite continúa siendo child del parent nivelado y no
abre un prisma independiente. La regresión
`airport_flat_cache_keeps_static_animation_frames_separate` comprueba los dos
frames y su entrada al compositor; pasan 1.587 tests del cliente, 2 ignorados,
Clippy estricto y `git diff --check`. Esto cubre sólo el fallback plano y no
completa layouts, paletas, rotaciones ni callbacks de aeropuerto; #326/#329/#567
siguen abiertas.

Corrección #326/#329/#567-RAILTYPE-GROUND-PASS (`b1b90b1c`, 2026-09-16): las
vistas planas Action3 de railtypes (`RTSG_GROUND`, `RTSG_OVERLAY`,
`RTSG_GROUND_COMPLETE` y la reserva PBS) ya respetan el contrato nativo de
`DrawGroundSprite`. En una tesela plana se mantienen como `ground`, con su
ancla NFO y sin entrar al sorter global; después de `DrawFoundation` se
registran y materializan como children del cimiento, conservando sólo el
offset de pantalla de `DrawTrackSprite`. La regresión
`custom_rail_ground_keeps_nfo_anchor_outside_sortable_pass` fija la profundidad
del pase y el ancla visual. Pasan 1.588 tests del cliente, 2 ignorados, Clippy
estricto y `git diff --check`. Es una corrección acotada del productor de
railtypes; layouts de vía, paletas, pendientes/rotaciones restantes y la
comparación raster global mantienen #326/#329/#567 abiertas.

Corrección #326/#329/#567-NEWGRF-FLAT-BUILDING-SORT (`58479e34`, 2026-09-16):
las vistas planas Action1/3 de `IndustryTile` y `Object` ya no quedan como
sprites sueltos en terreno plano. El renderer las registra como `sortable` y
materializa `ViewportSortableParent` con profundidad de fuente, ordinal de
inserción y bounds derivados del ancla NFO; los objetos conservan además la
paleta nativa de una o dos rampas de compañía. Cuando la vista de compatibilidad
se dibuja sobre una foundation, sigue siendo child del cimiento, igual que la
regresión existente de industria exige para esa ruta sin `TileSeq`. La suite
completa pasa con 1.590 tests, 2 ignorados y Clippy estricto. Es una corrección
acotada de compositor: layouts `TileSeq`, paletas/mapas Action5, callbacks y la
comparación raster global siguen pendientes; no se cierran #326/#329/#567.

Corrección #326/#329/#567-NEWGRF-STATION-FLAT-BUILDING-SORT (`886841d5`,
2026-09-16): las vistas simples Action1/3 de estaciones ferroviarias y
waypoints NewGRF ya no quedan como sprites directos en terreno plano. El
renderer registra la vista como `sortable` y publica un
`ViewportSortableParent` con bounds derivados del ancla NFO, profundidad de
fuente e inserción posterior a la catenaria; la misma caja conservadora se
reutiliza con industria y objetos. En pendiente se mantiene el child de la
foundation nivelada, preservando el contrato de `DrawFoundation` y el offset
de pantalla. La regresión `flat_newgrf_station_overlay_joins_global_sort`
comprueba bounds, ordinal y profundidad, mientras la prueba inclinada conserva
la relación con la foundation. Pasan 1.591 tests del cliente, 2 ignorados,
Clippy estricto y `git diff --check`. El subalcance no completa layouts
`TileSeq`, callbacks, paletas/Action5 ni la comparación raster global; no se
cierran #326/#329/#567.

Corrección #326/#329/#567-NEWGRF-ROADSTOP-FLAT-BUILDING-SORT (`3bf99f08`,
2026-09-16): el fallback simple Action1/3 de `RoadStopSpecDef` ya no queda como
sprite directo en terreno plano. La vista conserva el ancla y las dimensiones
NFO en un `ViewportSortableParent`, con profundidad de fuente y ordinal BUILD
posterior a la catenaria; en pendiente sigue como child de la foundation
nivelada. La regresión `flat_newgrf_road_stop_view_joins_global_sort` fija el
prisma `(13,11,0)` a `(18,17,6)`, la inserción y la profundidad. Los layouts
`TileSeq`, callbacks, paletas/Action5 y la comparación raster global siguen
pendientes; la suite completa pasa con 1.592 tests del cliente, 2 ignorados y
Clippy estricto. No se cierran #326/#329/#567.

Corrección de observabilidad #326/#329/#567-NEWGRF-ROAD-TRACE-ONLY
(`f982b116`, 2026-09-16): las vistas decodificadas de carretera y tranvía,
waypoints, paradas y overlays de depósito ya quedan registradas en
`world-draw` con selector, índice, ancla NFO y relación ground/child. Como el
`DecodedSprite` no conserva el `SpriteID` global del GRF, estas filas llevan
`sprite.source:"newgrf"` y `trace_only:true`: el comparador las mantiene como
evidencia, pero no las usa para exigir contención contra IDs vanilla. La
regresión del comparador y las pruebas focalizadas quedan verdes. Es una
mejora diagnóstica; no cambia el raster ni cierra #326/#329/#567, que aún
requieren identidad global, callbacks/layouts y composición completa.

Corrección #326/#561-RAIL-GLASS-CHILD-ORIGIN (2026-09-17): el vidrio de las
estaciones rail vanilla se pinta con el origen visual del techo parent, como
el `AddChildSpriteScreen(0, 0)` nativo, en lugar de usar el origen NFO (0,0)
del PNG hijo. La relación se aplica a `1083`–`1086` y a sus variantes de
railtype, y la preview comparte el helper. Las regresiones cubren las cuatro
orientaciones y rail/eléctrico/mono/maglev. En el foco `Kale_TitleGame.sav`
(centro `132,2`, 800×600, Normal, limpio), el exacto pasa de `7332` a `6427`
(-12,3%) y el delta medio de `0,408396` a `0,216257`; las bandas por encima de
`2/4/8/16/32/64` pasan de `7291/7291/7071/6594/4968/1426` a
`6319/6315/5490/3815/1903/832`. La mejora no completa el compositor
dependiente del framebuffer: #326/#561 permanecen abiertas.

Corrección #326/#561-RAIL-GLASS-FRAMEBUFFER-COMPOSITOR (2026-09-17): el
renderer separa la cobertura de los sprites `1083`–`1086` en una cámara de
máscara y ejecuta después de la escena un pass fullscreen con la LUT nativa de
`PALETTE_TO_TRANSPARENT`. La transformación consulta el color ya compuesto en
cada píxel, conserva el alpha de la escena y evita el tinte fijo que no podía
reproducir el blitter 8bpp. En el foco `Kale_TitleGame.sav`, centro `132,2`,
800×600, `Normal`, perfil limpio, el exacto pasa de `6427` a `3712` píxeles
(`-42,2%`) y el delta medio de `0,216257` a `0,185931`; las bandas
`>2/>4/>8/>16/>32/>64` pasan de `6319/6315/5490/3815/1903/832` a
`3712/3712/3712/3218/2247/836`. La comprobación de la escena sin la máscara
confirma que el pass sólo altera la región del techo en esta captura. Quedan
residuales de oclusión/coverage en el orden global de sprites, además de los
otros productores del compositor; #326/#561 permanecen abiertas y no se
cierra ninguna issue por esta mejora parcial.

Corrección #326/#561-RAIL-GLASS-OCCLUSION-MASK (2026-09-17): la cobertura
final conserva el sprite original del atlas, pero añade una segunda cámara con
proxies `SpriteMesh` y depth test para decidir si el vidrio ganó frente a los
sprites normales del mapa. El shader usa esa visibilidad sólo como veto, de
modo que no reemplaza la geometría ni el muestreo de la máscara vanilla. En el
mismo foco limpio de `Kale_TitleGame.sav` (`132,2`, 800×600, `Normal`), el
exacto baja de `3712` a `2701` píxeles (`-27,2%`), el delta medio de
`0,185931` a `0,151273` (`-18,6%`) y las bandas
`>2/>4/>8/>16/>32/>64` pasan de `3712/3712/3712/3218/2247/836` a
`2701/2701/2701/2447/1901/832`. La corrección elimina falsos positivos de
oclusión del techo sin introducir el cambio de cobertura que producía el proxy
completo. Es evidencia focalizada, no paridad global: faltan otros
productores, escalas, orientaciones y la validación amplia del compositor;
#326/#561 siguen abiertas.

Corrección #326/#567-OPENTTD-8BPP-ZOOM-ATLAS (2026-09-17): las capturas de
mapa en los niveles fijos `Out2x`, `Out4x` y `Out8x` seleccionan páginas de
atlas reducidas con el muestreo del blitter nativo `8bpp-simple`: cada píxel
de salida toma el primer píxel de su bloque de la raíz expandida. Las variantes
`tiles_atlas_0_out2.png`, `_out4.png` y `_out8.png` conservan las mismas
coordenadas y dimensiones de rectángulo, por lo que Bevy mantiene la geometría
y el sampler nearest reproduce la muestra nativa. La selección está acotada a
`OPENTTDRS_MAP_SHOT`; la partida interactiva y `Normal` siguen usando el atlas
base hasta validar el cambio en runtime.

En el foco interior de `Kale_TitleGame.sav` (centro `189,126`, 800×600, perfil
limpio, OpenGFX 8bpp, `Out2x`), contra el atlas base el exacto alineado era
`273607/480000` (`57,001%` de píxeles distintos), con delta medio `16,844373`
y bandas `>2/>4/>8/>16/>32/>64` de
`273491/259862/256957/233287/164915/82371`. Con la página nativa pasa a
`177345/480000` (`36,947%`), delta medio `13,069116` y
`177229/177133/176715/165545/128388/71076`: una reducción del `35,2%` en
el exacto alineado y del `22,4%` en el delta medio. El exacto crudo baja de
`390749` a `339990`. Es una reducción importante del error de muestreo, pero
no un cierre: quedan diferencias de sprites recoloreados, vehículos y otros
productores del compositor, además del borde de cámara y la validación de
`Out4x`/`Out8x`; #326/#567 permanecen abiertas.

Corrección #326/#329/#567-OPENTTD-8BPP-PALETTE-BUFFERS (2026-09-17): el
contrato de muestreo se centraliza para las texturas que no viven en el atlas:
PNG de compañía (incluidos vehículos, estaciones y depósitos), variantes de
casas/árboles y estructuras de puente, además de todos los buffers RGBA
producidos por el cache de sprites NewGRF. El bake de paleta ocurre antes de
repetir el primer píxel de cada bloque, que es equivalente a remapear después
de la muestra nativa. La ruta sólo se activa durante `OPENTTDRS_MAP_SHOT` en
`Out2x`/`Out4x`/`Out8x`; `Normal`, la partida interactiva y los tamaños no
enteros conservan las texturas originales.

En el mismo foco interior de Kale (`189,126`, 800×600, `Out2x`), respecto de
la etapa anterior de atlas nativo, el exacto alineado baja de `177345` a
`172703`, el delta medio de `13,069116` a `12,784330` y la banda `>64` de
`71076` a `69831`. En crudo, el exacto baja de `339990` a `318664` (`-6,3%`),
el delta medio de `18,359668` a `16,685753` (`-9,1%`) y la banda `>64` de
`84772` a `74853`. La suite del cliente queda en `1596` tests exitosos, 2
ignorados, con `cargo check`, Clippy estricto y `git diff --check` verdes. Es
una mejora de muestreo, no paridad completa: todavía faltan cobertura de
orientaciones/escenas, zoom runtime, borde de cámara y composición de todos
los productores; #326/#329/#567 siguen abiertas.

La repetición en el mismo foco conserva la mejora en los otros niveles: `Out4x`
queda en `174822` píxeles alineados distintos, delta medio `13,099865` y
`347749` crudos; `Out8x` queda en `167120`, `12,857783` y `340119`,
respectivamente. El control `Normal` continúa en `19873` (`4,14%`) con delta
medio `1,540128`, confirmando que las variantes sólo se activan en las escalas
fijas de captura.

Corrección #326/#567-OPENTTD-VIEWPORT-CLAMP (`aed2ca9b`, 2026-09-17): las
capturas focalizadas ahora reproducen el centrado en el viewport normal y el
clamp de borde que OpenTTD aplica antes de recortar una captura con zoom. La
ruta convierte el centro Bevy a coordenadas virtuales, repite la iteración de
`InverseRemapCoords2` con las alturas del mapa y vuelve a convertir el centro
para el tamaño real de la captura. El cambio es exclusivo de
`OPENTTDRS_MAP_SHOT`; el paneo interactivo y la simulación no cambian.

En el borde de `Kale_TitleGame.sav` (centro `132,2`, 800×600, `Out2x`, perfil
limpio), el diferencial alineado baja de `397091` (`82,73%`, delta medio
`32,851093`) a `95087` (`19,81%`, delta medio `6,634246`). La banda `>64`
baja de `239203` a `33724` píxeles; en crudo, el exacto pasa de `388140` a
`344091` y el delta medio de `31,481848` a `13,903371`. La suite del cliente
queda en `1598` tests exitosos y 2 ignorados, con Clippy estricto y
`git diff --check` verdes. Es una corrección de encuadre, no una paridad
completa: todavía faltan validar todas las escalas, orientaciones y
productores del compositor; #326/#567 permanecen abiertas.

La repetición del mismo borde en `Out4x` y `Out8x` conserva la alineación
geométrica a un píxel (`candidate_translation=[1,1]`): `Out4x` queda en
`249928` diferencias alineadas (`52,07%`), delta medio `14,617310` y `70781`
por encima de `64`; `Out8x` queda en `76466` (`15,93%`), delta medio
`6,219157` y `36963` por encima de `64`. El aumento relativo del exacto en
Out4x refleja que todavía falta cerrar el muestreo/composición de todos los
productores a esos niveles; no se interpreta como regresión de cámara ni
habilita el cierre de #326/#567.

Evidencia #326/#567-SHIP-DEPOT-REAL-AXES (2026-09-17): la traza real de
`Kale_TitleGame.sav` confirma los dos ejes del depósito naval, no sólo el caso
aislado del fixture. En `m5=0x32/0x33` (eje Y, teselas `175,16` y `175,17`),
OpenTTD y openttdrs seleccionan 4073, 4075 y 4071, con bounds `1×16×20`, las
mismas paletas y orden; la comparación focal pasa `5/5` selecciones, `3/3`
geometrías y `3/3` paletas. En `m5=0x30/0x31` (eje X, teselas `163,34` y
`164,34`) se repite `5/5`, `3/3` y `3/3`. La captura raster del fixture
`mvp_openttd_ship.sav` en Normal, 800×600, queda en `338/480000` píxeles
distintos (`0,0704%`) y sólo un píxel supera delta `64`; el recorte del
depósito no agrega diferencias detectables. Esto descarta un gap vanilla de
selección, ancla u orientación en estos ejes. No cierra #567: siguen fuera de
esta evidencia las combinaciones completas Sea/Canal/River, callbacks,
vecinos complejos, clipping y la matriz de framebuffer en zooms alejados.

Corrección #326/#561-RAIL-GLASS-TRANSPARENT-BLACK (`fed25765`, 2026-09-17):
el compositor conserva ahora el destino negro del índice 0 antes de consultar
la LUT de `PALETTE_TO_TRANSPARENT`. La búsqueda general de color empieza en el
índice 1, por lo que un framebuffer transparente completamente negro se estaba
convirtiendo erróneamente en gris DOS 16. En el foco de Kale (`132,2`, 800×600,
`Normal`, limpio), la repetición pasa de `2713` a `2543` píxeles distintos
(`-6,3%`) y el delta medio de `0,151114` a `0,146864`; la banda `>64` queda en
`831`. La A/B sin compositor conserva `6137` diferencias, confirmando que el
pass sigue corrigiendo el vidrio. Esto cierra sólo la subbrecha del destino
transparente negro; #326/#561 permanecen abiertas por las otras divergencias
de escena y por la validación de cámaras, escalas y productores restantes.

### #326/#561-CLEAN-CAMERA-PHASE — captura estática sin interpolación arbitraria

Actualizado: 2026-09-17. La preparación de la captura de referencia desactiva
`gui.smooth_scroll` únicamente durante `clean-static`. OpenTTD centra primero el
viewport y luego procesa el recorte ampliado; con la interpolación normal, el
instante de la segunda tarea podía conservar un píxel de fase distinto del
destino ya calculado. La partida interactiva y el paneo normal mantienen su
configuración original.

En el borde de `Kale_TitleGame.sav` (`132,2`, 800×600, `Out2x`, `llvmpipe`), el
exacto crudo baja de `344079` a `315130` píxeles (`-8,4%`) y el delta medio de
`13,8825` a `10,6286`. Tras la alineación de hasta ocho píxeles, el exacto baja
de `100439` a `100362` y el delta medio de `6,3915` a `6,2931`; la captura
interior (`189,126`) conserva `281709` diferencias alineadas y delta medio
`15,5532`. La mejora elimina ruido temporal del oráculo, no demuestra paridad
del compositor ni cierra #326/#561: siguen pendientes las diferencias de
sprites, productores, orientaciones y escalas restantes.

### #326/#567-OPENTTD-VIEWPORT-RASTER-BIAS — compensación del borde

Actualizado: 2026-09-17. La cámara de las capturas focalizadas aplica, sólo
después de un clamp efectivo, media pantalla en unidades de mundo
(`capture_scale * 0.5`) para conservar la fase raster del recorte de OpenTTD.
La compensación está aislada en un helper con regresiones para `clamped=false`,
Out2x y Out8x; la cámara interactiva no usa esta ruta.

En A/B limpia sobre `Kale_TitleGame.sav`, 800×600, `llvmpipe`, el borde
`(132,2)` Out2x pasa de `315130` a `129479` diferencias crudas y de delta medio
`10,628620` a `4,570007`; la banda `>64` pasa de `38521` a `18182` y la
traslación diagnóstica queda en `[0,0]`. El borde espejo `(2,132)` baja de
`108255` a `98583` y de `3,782333` a `2,772141`; su banda `>64` baja de
`15469` a `8591`.

En `(132,2)`, Out4x baja de `399418` a `107016` diferencias crudas, de
`21,964431` a `7,403230` de delta medio y de `111683` a `44477` en `>64`.
Out8x baja en crudo de `431011` a `401460`, de `26,211478` a `23,169455` y
de `148703` a `122140` en `>64`, pero su alineación diagnóstica todavía queda
en `242339` frente a `76466` del control histórico. Esa discrepancia mantiene
abierto el trabajo específico de Out8x, composición y orientaciones; no se
cierran #326/#561/#567. La suite queda en `1599` tests del cliente y `2829`
del core, con los ignorados históricos (`2` y `1`) sin cambios.

### #326/#567-OPENTTD-VIEWPORT-RASTER-BIAS-OUT8 — fase nativa del bloque Out8x

Actualizado: 2026-09-17. La fase del borde no puede extrapolarse con la misma
fracción para todos los zooms. En `Out2x`/`Out4x` se conserva la compensación de
media pantalla; en `Out8x`, donde el atlas nativo ya agrupa la raíz en bloques
de ocho, la captura necesita un píxel completo en unidades de mundo
(`capture_scale`) para coincidir con `MakeScreenshotAtZoom`. La decisión sigue
acotada a la cámara de captura y no cambia el paneo interactivo.

En `Kale_TitleGame.sav`, borde `(132,2)`, 800×600, `llvmpipe`, la variante
publicada de media pantalla daba `401460` diferencias crudas y `242339`
alineadas, con delta medio alineado `17,861238` y traslación `[1,0]`. Sin sesgo
la alineación bajaba a `90140`, pero quedaba una traslación `[1,1]`. El ajuste de
un píxel completo deja `89450` diferencias crudas/alineadas, delta medio
`6,516969`, banda `>64` de `41657` y traslación `[0,0]`.

La misma regla se validó en el borde espejo `(2,132)`: `61030` diferencias,
delta medio `4,073873`, `24062` por encima de `64` y traslación `[0,0]`. La
captura `(253,253)` no activa el clamp en este mapa y queda fuera de esta A/B.
Se descartó la prueba de cuarto de píxel porque empeoró simultáneamente agua y
estructuras; el residual que permanece pertenece a composición/muestreo de
productores y no habilita un cierre global.
Las issues `#326/#561/#567` permanecen abiertas: todavía faltan otras escenas,
orientaciones, productores y el gate exacto completo.

### #326/#567-OPENTTD-VIEWPORT-POSITION-QUANTIZATION-OUT4 — fase de sprites

Actualizado: 2026-09-17. Durante una captura de mapa `Out4x`, los sprites de
atlas con tamaño, ancla, rotación y recorte por defecto convierten sus bordes
actuales a coordenadas de pantalla y redondean ambos ejes hacia arriba antes de
volver a mundo. La corrección queda limitada a `OPENTTDRS_MAP_SHOT`; no altera
la partida interactiva ni `Normal`. Out2x aplica ahora `floor-floor` sólo cuando
el foco quedó clamped; la matriz descartó cualquier redondeo global para Out8x,
donde la fase depende del agrupamiento de ocho píxeles.

En `Kale_TitleGame.sav`, 800×600, OpenGFX 8bpp y perfil `clean-static`, el
borde `(132,2)` Out4x baja de `91245` a `88624` diferencias alineadas; las
bandas `>16/>32/>64` pasan de `86478/69430/38018` a `84346/67089/35718`, con
traslación `[0,0]` en ambos casos. En el foco interior `(189,126)`, la misma
corrección baja de `168902` a `78825` diferencias alineadas y de `12,719043` a
`6,126154` de delta medio; la traslación queda en `[0,0]` en lugar de `[1,0]`.
Es una reducción focal de cuantización, no paridad global: siguen pendientes
los productores y contratos de composición restantes, otras orientaciones y
el gate exacto completo. #326/#561/#567 permanecen abiertas.

### #326/#567-OPENTTD-VIEWPORT-POSITION-QUANTIZATION-OUT2-CLAMP — fase de borde

Actualizado: 2026-09-17. Se conserva el resultado del clamp de la cámara de
captura y se usa sólo para seleccionar la cuantización de sprites en `Out2x`:
cuando el foco tocó un borde, los bordes de pantalla se redondean hacia abajo;
un foco interior no recibe ningún ajuste. La decisión sigue limitada a
`OPENTTDRS_MAP_SHOT`, por lo que no cambia la cámara interactiva ni el atlas.

La A/B limpia de `Kale_TitleGame.sav`, 800×600 y OpenGFX 8bpp muestra una caída
grande en el borde `(132,2)`: de `157389` a `22280` píxeles alineados distintos,
delta medio de `5,467231` a `1,533480`, y banda `>64` de `18935` a `8063`; la
traslación queda `[0,0]`. En el borde especular `(2,132)`, la comparación
histórica baja de `98583` a `9367` diferencias, con delta medio `2,772141` a
`0,559923` y banda `>64` `8591` a `2759`, también con `[0,0]`.

El control interior `(189,126)` no activa la regla: la repetición queda en
`172888` diferencias alineadas frente a `172703` del control anterior, y el
A/B directo de candidatas sólo cambia `4411` píxeles por la variación normal de
la captura. Esto valida la compuerta por clamp, pero no cierra #326/#567:
siguen pendientes productores, composiciones, otras orientaciones y el gate
exacto completo.

### #326/#567-RAIL-BARE-LAND-PALETTE — paleta de vía sobre terreno estéril

Actualizado: 2026-09-17. `DrawTrackBits` aplica `PALETTE_TO_BARE_LAND` (`791`)
al sprite combinado de vía cuando `GetRailGroundType` es `Barren`. El atlas
RGBA no puede transportar esa `PaletteID`, así que el cliente ahora prepara
copias horneadas de las capas combinadas clásicas, mono y maglev; las piezas
individuales de un cruce (`1005..1010`) siguen en `PAL_NONE`. La traza
`world-draw` del mismo foco conserva también la paleta `791`.

En `mvp_openttd_ship.sav`, Normal, 800×600, OpenGFX 8bpp y `clean-static`, la
captura baja de `338` a `3` píxeles distintos (`0,0704167% → 0,000625%`), una
reducción del `99,11%`. El máximo de tres canales queda en `84` y sólo un
píxel supera `64`; los tres restantes están en la capa de estación ferroviaria
que comparte la fixture, no en el depósito naval. El recorte del depósito no
agrega diferencias. Esto deja #567 abierta: faltan las matrices completas de
agua/canal/río, callbacks, vecinos complejos, clipping y las demás escalas.

### Corrección publicada — 2026-09-17 — #326/#567-RAIL-BARE-LAND-TEXTURE-GATE

La textura horneada para `PALETTE_TO_BARE_LAND` (`791`) queda ahora
condicionada a que la paleta efectiva sea realmente `791`. Antes, el cargador
seleccionaba esa copia también cuando `DrawTrackBits` había emitido `PAL_NONE`
(`0`), volviendo marrones las vías sobre pasto. Se agregó una regresión para
proteger ambas ramas.

En el mismo foco limpio de `Kale_TitleGame.sav` (`132,2`, 800×600, `Normal`),
la comparación alineada pasa de `4187` a `2859` píxeles distintos
(`0,872292% → 0,595625%`, `-31,7%`); el delta medio baja de `0,229082` a
`0,161401` y la traslación permanece `[0,0]`. La inspección del diff confirma
que desaparecen las líneas marrones de las vías; la banda `>64` queda en `807`
porque pertenece al vidrio y a otros productores aún pendientes. #326/#561/#567
siguen abiertas.

### Corrección publicada — 2026-09-17 — #326/#567-DEPTH-SLOTS-COMBINE

El compositor reserva ocho valores `f32` representables entre parents vecinos
cuando sus profundidades fuente están demasiado juntas. El margen es relativo
a la magnitud de la profundidad: alcanza para las cuatro capas máximas de un
`SpriteCombine` y evita que las fracciones de los children redondeen al parent
o se intercalen con el bloque siguiente. La prueba cubre cuatro children en un
intervalo de profundidad agrupado.

En `Kale_TitleGame.sav`, foco `(132,2)`, 800×600, `Normal`, OpenGFX 8bpp y
perfil `clean-static`, la A/B baja de `2859` a `1010` diferencias alineadas
(`0,595625% → 0,210417%`, `-64,7%`). El delta medio pasa de `0,161401` a
`0,056100`; las bandas `>16/>32/>64` quedan en `951/653/222`, con traslación
`[0,0]`. El cambio elimina principalmente intercalaciones de árboles
combinados; vidrio y otros productores siguen en el residual.

La mejora es una corrección del compositor, no paridad global. Las issues
`#326/#561/#567` permanecen abiertas hasta completar las escenas, escalas,
orientaciones y el gate exacto de todos los productores.

### Corrección publicada — 2026-09-17 — #326/#567-CHILD-BAND-CLIPPING

Los children combinados de `DrawTile_Trees` conservan ahora el bloque atómico
de `SpriteCombine` y ya no se recortan mediante proxies por banda. El clipping
del framebuffer se aplica sobre el bloque ordenado, como en OpenTTD; partir la
copa en cada frontera de scanlines introducía bordes de una línea y cambios de
paleta en los árboles. Los children siguen siendo promocionables cuando el
parent queda fuera del alcance visible.

En `Kale_TitleGame.sav`, foco `(132,2)`, 800×600, `Normal`, OpenGFX 8bpp y
perfil `clean-static`, la A/B baja de `1010` a `768` diferencias alineadas
(`0,210417% → 0,160000%`, `-24,0%`). El delta medio pasa de `0,056100` a
`0,042593`, el máximo de `152` a `137`, y las bandas `>16/>32/>64` quedan en
`712/473/153`. La corrección del orden de entrada de proxies también deja la
secuencia por banda idéntica a las ocho secuencias del sorter nativo. El
residual ferroviario/vidrio y otros productores siguen pendientes; no se
cierra ningún issue.

### Corrección publicada — 2026-09-17 — #326/#567-RAIL-FENCE-BAND-CLIPPING

Las cercas ferroviarias del borde SE (`SpriteBounds.oy = 15`) conservan ahora
una fuente segmentable para que el compositor las recorte y ordene por banda,
igual que las llamadas locales de `ViewportDoDraw`. El borde NW permanece como
parent atómico: segmentarlo introduce una cerca espuria sobre la vía en este
foco. La regresión cubre la caja SE y la presencia de la fuente completa.

En `Kale_TitleGame.sav`, foco `(132,2)`, 800×600, `Normal`, OpenGFX 8bpp y
perfil `clean-static`, la A/B baja de `768` a `376` diferencias alineadas
(`0,160000% → 0,078333%`, `-51,0%`). El delta medio pasa de `0,042593` a
`0,023945`; las bandas `>16/>32/>64` quedan en `320/225/153` frente a
`712/473/153`, con traslación `[0,0]` en ambos casos. La línea diagonal de
cercas deja de ser el hotspot dominante; el residuo del depósito/vidrio y los
productores no cubiertos siguen pendientes. No se cierra ningún issue.

### Corrección focal publicada — 2026-09-18 — #326/#567-RAIL-1008-NFO-ANCHOR

El overlay ferroviario `1008` (`rail_1008.png`) usaba una geometría de
`38×7` con `yrel=21`, aunque el NFO y el PNG OpenGFX declaran `40×7` y
`yrel=20`. La discrepancia desplazaba una fila de vía bajo el depósito SW y
dejaba que esa capa cubriera píxeles que el raster nativo conserva del tile
vecino. La tabla vuelve a usar el anclaje NFO; la prueba de offsets fija el
resultado `y=-8`.

En `Kale_TitleGame.sav`, foco `(132,2)`, 800×600, `Normal`, OpenGFX 8bpp y
perfil `clean-static`, la comparación exacta baja de `376` a `198` píxeles
(`0,0783333% → 0,04125%`, `-47,3%`). El delta medio pasa de `0,0239448` a
`0,0114188`; las bandas `>16/>32/>64` quedan en `147/108/60` frente a
`320/225/153`, sin traslación y sin empeorar ningún píxel del foco. El residual
ferroviario/vidrio permanece dentro de #326/#561; no se cierra ninguna issue.

### Corrección focal publicada — 2026-09-18 — #326/#567-RAIL-OVERLAY-NFO-FAMILY

La tabla de anclajes de overlays ferroviarios se alineó por completo con
`ogfx1_base.nfo`: `1007` usa `40×7, (-19,4)`, `1008` `40×7, (-19,20)`,
`1009` `12×19, (11,6)` y `1010` `12×19, (-21,6)`. Las entradas históricas
tenían alturas o dimensiones distintas; el error era especialmente visible
en la fachada SW del depósito y en las vías de salida contiguas. Las pruebas
de `rail_ghost_overlay_offset` fijan los cuatro contratos.

Sobre la misma captura limpia de `Kale_TitleGame.sav` (`132,2`, 800×600,
`Normal`, OpenGFX 8bpp), el residual baja de `198` a `45` píxeles
(`0,04125% → 0,009375%`, `-77,3%`). El delta medio pasa de `0,01141875` a
`0,00243906`; las bandas `>16/>32/>64` quedan en `43/16/5` frente a
`147/108/60`, con traslación `[0,0]`. La A/B fija `153` píxeles y no agrega
ninguno. El depósito ya no es el hotspot dominante; vidrio y productores
ferroviarios menores siguen dentro de #326/#561 y no se cierra ninguna issue.

### Matriz de zoom actual — checkpoint para la siguiente etapa

Actualizado: 2026-09-18. Se repitió el mismo foco de `Kale_TitleGame.sav`
(`132,2`, 800×600, OpenGFX 8bpp, perfil `clean-static`) con la referencia
OpenTTD y la candidata Bevy compiladas desde el estado publicado.

| escala | diferencias exactas | proporción | delta medio | `>16 / >32 / >64` |
| --- | ---: | ---: | ---: | ---: |
| Normal | 45 | 0,009375% | 0,00243906 | 43 / 16 / 5 |
| Out2x | 15.237 | 3,174375% | 1,18805990 | 14.256 / 11.316 / 6.670 |
| Out4x | 87.289 | 18,185208% | 6,23965000 | 83.131 / 66.183 / 35.053 |
| Out8x | 71.239 | 14,841458% | 5,17159844 | 68.526 / 58.515 / 32.987 |

Las tres capturas conservan traslación `[0,0]`. Las A/B de esta etapa
descartaron quitar el atlas nativo `_out2`, quitar el redondeo `floor` de
Out2x, invertir `Ceil` en Out4x y alterar el depth del proxy de vidrio: cada
variante empeoró la evidencia correspondiente. #326/#561/#567 permanecen
abiertas; la próxima corrección debe aislar productores o fase de raster en
Out2x/Out4x/Out8x y repetirse luego en las seis escalas y cuatro orientaciones.

### Corrección focal publicada — 2026-09-18 — cuantización de recortes Out4x

La cuantización de posiciones de las capturas nativas ya no descarta sprites
que tienen `Sprite::rect`. Para esos sprites se usa el tamaño visible del
recorte, no el rectángulo completo del atlas; los `custom_size` siguen fuera
de esta corrección porque ya declaran una huella lógica explícita. La regla
continúa limitada a la captura, a los zooms que ya selecciona (Out2x en borde
y Out4x) y al caso de anclaje/rotación que coincide con el raster nativo.

La A/B con la misma referencia de `Kale_TitleGame.sav`, foco `(132,2)`,
800×600, OpenGFX 8bpp y `clean-static`, baja Out4x de `91.245` a `87.289`
diferencias (`-4,3%`), el delta medio de
`6,30223594` a `6,23965000` y las bandas `>16/>32/>64` de
`86.478/69.430/38.018` a `83.131/66.183/35.053`. En el interior
`(189,126)` baja `53.857 → 53.733`; en el espejo `(2,132)`, con una
referencia idéntica, baja `57.191 → 57.172`. Out2x permanece en `15.237` y
la rama no alcanza Normal ni Out8x. No se cierra ninguna issue: #326/#561/#567
siguen abiertas para las restantes fases, productores, orientaciones y
escalas.

### Corrección focal publicada — 2026-09-18 — cuantización de imágenes directas Out2x

La cuantización de borde de Out2x ahora también resuelve sprites `Image`
directos, que no tienen `TextureAtlas`: árboles, casas recoloreadas y otros
productores de paleta reciben el tamaño de su `Image` (o de `Sprite::rect`) al
calcular la huella visible. La regla sigue limitada a capturas, sólo al
`Floor` de Out2x clamped; los `custom_size` quedan fuera. Una A/B que extendía
la misma regla a Out4x empeoró `87.289 → 95.691`, por lo que ese nivel no se
modifica.

En `Kale_TitleGame.sav`, foco `(132,2)`, 800×600, OpenGFX 8bpp y
`clean-static`, Out2x baja de `15.237` a `4.427` diferencias (`-71,0%`), el
delta medio de `1,18805990` a `0,35921146` y las bandas `>16/>32/>64` de
`14.256/11.316/6.670` a `4.347/3.750/2.132`. En el espejo `(2,132)` baja de
`9.367` a `1.591`, con delta medio `0,559923 → 0,13686094` y traslación
`[0,0]`. Normal conserva `45`, Out4x `87.289` y Out8x `71.239`; no se cierra
ninguna issue.
