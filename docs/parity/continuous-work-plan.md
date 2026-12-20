# Plan de paridad con OpenTTD 16.0

Actualizado el **2026-12-20**. La [auditoría](../audits/2026-12-19-openttd-16.md)
del código en `0a353515` define el alcance actual. El
[registro de 16.0](../PARIDAD.md#paridad-con-openttd-160) reúne la evidencia de los 36 casos de este corte.

## Cortes publicados

Las bases históricas fueron `84144747` para V1, `f1c3a5fc` para alpha.4 y `2a497cab` para alpha.5.
Las fuentes del Snap y los paquetes GitHub alpha.6 se identifican en la
evidencia de publicación enlazada abajo.

El corte V1 que actualizó el resumen del README, fijó tolerancias y creó tareas
atómicas ya concluyó: los contratos #582–#604 están cerrados. El
[contrato V1](acceptance-v1.md) conserva fixtures, tolerancias, exclusiones y
evidencia; no convierte esos cierres en una certificación de paridad global.
El escenario guiado anterior permanece retirado y sus fixtures siguen siendo
evidencia interna. La auditoría del 26/09 abrió el corte acotado
[alpha.4: aeronaves y menú](aircraft-render-alpha4.md), con cinco tareas
locales y criterios independientes. No reactiva las brechas históricas V1.

La [versión de prueba `v0.2.0`](https://github.com/cavazquez/openttdrs/releases/tag/v0.2.0)
para Linux, Windows y macOS y el [Snap](https://snapcraft.io/openttdrs)
para Linux amd64 en `latest/beta` y `latest/edge` incluyen los cambios de
`21835efb`. Las [notas de la versión](../../RELEASE_NOTES.md) resumen las
novedades. El [control de capturas](snap-020.md) compara las revisiones 6 y 7.
El [control de Kale](kale-junction-16.md) cubre las rampas en los seis zooms,
el desvío y la ventana del tren 138. Queda pendiente el instante exacto de
salida y liberación de las agujas.

La [prerelease de escritorio `v0.1.0-alpha.6`](https://github.com/cavazquez/openttdrs/releases/tag/v0.1.0-alpha.6)
corresponde al corte anterior, distribuido también como revisión 6 del Snap.
Reúne las mejoras de flotas grandes y los casos acotados de movimiento y
animación documentados en [el registro de implementación](performance-implementation.md).
Añade Bevy 0.20, los recorridos controlados de Kale y la corrección de puentes
enlazados abajo. Los [cimientos base del paquete](snap-alpha6-assets.md)
conservan la escena aceptada fuera del checkout; la
[evidencia de publicación](evidence/alpha6-publication-20261011.json)
identifica fuente, paquetes, checks y comparación en seis zooms.
La compatibilidad y los 30 FPS en todas las partidas continúan abiertos.
El Snap materializa los tiles durante el build y se comprueba con assets de
sólo lectura y perfil efímero antes de publicarlo. La instalación nueva desde
SquashFS y el menú ES/EN con semilla editable ya se verificaron en alpha.4;
la evidencia histórica se conserva sin convertirla en una prueba nueva.

El [recorrido controlado de Kale](kale-train-follow.md) comprueba llegada,
transferencia y regreso de su tren 2902 con las señales originales. Corrige
parada, reservas de carga y reintento PBS; conserva como pendientes la flota
completa y la paridad de señalización. La [migración a Bevy 0.20](bevy-020-migration.md)
queda aceptada en los seis zooms con el presupuesto acordado de menos de
1.000 píxeles que empeoren por imagen; Órdenes y seguimiento de cámara pasan
sus comprobaciones. El corte Bevy terminó por indicación del usuario. Su
solicitud posterior abrió el [servicio controlado del bus de Kale](kale-bus-follow.md):
paradas, pasajeros, depósito, recarga en viaje y cámara en seis zooms. Queda
aceptado con su evidencia histórica. La siguiente solicitud abrió el
[servicio controlado del camión 314](kale-truck-follow.md): carga, descarga,
entrada y salida del depósito, guardado en viaje y seis zooms. Queda aceptado
en esa fixture; barcos y aeronaves requieren sus propios casos. La observación
posterior del usuario abrió la [revisión de conexiones de puentes de Kale](kale-bridge-connections.md):
altura de cabeceras, orden del cimiento y suelo, fase de captura y testigos de
cruce. Queda aceptada con dos escenas en seis zooms y el presupuesto acordado;
conserva como pendientes la física nativa completa de puentes y la paridad
global del renderer. En ese corte se aplazó el trabajo general de FPS.
El nuevo plan de jugabilidad incluye medidas independientes de respuesta,
regularidad de los cuadros y avance de la partida.

## Entrega alpha anterior (cumplida)

La validación construyó un servicio de camiones entre una mina de carbón y una
central eléctrica, recibió el primer pago, guardó JSON, cargó y completó otra
entrega. El paquete Linux debía funcionar fuera del checkout. El fixture usa un
escenario Temperate plano 64×64, año 1950, una compañía y OpenGFX, sin NewGRF,
IA, desastres ni averías.

Se reutilizaron comandos, simulación, persistencia y empaquetado existentes.
La entrada exclusiva de menú y su guía se retiraron tras la aceptación: Nueva
partida, carga, escenarios, editor y demo son las vías actuales. La evidencia
interna no requiere paridad raster perfecta ni equivalencia universal de saves
o generación.

## Evidencia publicada del corte

- Distribución alpha — el tag
  [`v0.1.0-alpha.1`](https://github.com/cavazquez/openttdrs/releases/tag/v0.1.0-alpha.1)
  produjo los paquetes de GitHub para Linux x86_64, Windows x86_64 y macOS
  arm64. El Snap estricto `core24` se compiló con la misma versión, pasó los
  linters de Snapcraft con sólo avisos de bibliotecas X11 preventivas y se
  publicó como revisión 1 de `latest/edge`. El launcher y los assets incluidos
  pasaron `--check-assets` desde un árbol empaquetado escribible, pero no desde
  el mount Snap real. La corrección posterior #582/#583 cubre esa diferencia
  con materialización en build y un smoke read-only.
- [#568](https://github.com/cavazquez/openttdrs/issues/568) — `rustfmt` de
  `station_tile_anim.rs`, cerrado con el commit `87114d5a` tras `cargo fmt
  --all -- --check` y revisión del diff.
- [#569](https://github.com/cavazquez/openttdrs/issues/569) — Clippy estricto
  de los tests del core, cerrado con `6cf0513b`; las excepciones quedaron
  acotadas a módulos de prueba y el crate pasa Clippy y sus tests.
- [#570](https://github.com/cavazquez/openttdrs/issues/570) — Clippy estricto
  de los tests del cliente, cerrado con `6567b735`; también pasa el chequeo
  estricto de todos los targets del workspace.
- [#571](https://github.com/cavazquez/openttdrs/issues/571) — lockfile y replay
  de fuzz, cerrado con `5565e802`; el
  [job remoto](https://github.com/cavazquez/openttdrs/actions/runs/35410088491)
  pasó con nightly fijado, corpus, sanitizers y ancla SAV.
- [#572](https://github.com/cavazquez/openttdrs/issues/572) — fixture vial y
  ruta de carbón construida sólo mediante comandos, cerrado con `53d727c9`; la
  entrega, el pago y el hash canónico se verifican dos veces y el estado
  posterior conserva ese hash al serializar y recuperar JSON.
- [#573](https://github.com/cavazquez/openttdrs/issues/573) — continuación
  productiva de ese fixture tras guardar JSON, cerrada con `d55686ae`; con carga
  a bordo, ambas ramas conservan hash, vehículo, órdenes, carga, stocks,
  ingresos y RNG durante 2.000 ticks, y la recargada vuelve a entregar y cobrar.
- [#574](https://github.com/cavazquez/openttdrs/issues/574) — la entrada de
  menú temporal usada en la aceptación se cerró con `64ee70db`. Fue retirada
  del cliente al cerrar este corte; el fixture no se expone como una sesión
  separada.
- [#575](https://github.com/cavazquez/openttdrs/issues/575) — el panel de
  objetivo y avance usado durante la aceptación se cerró con `ff1b4730`. Se
  retiró junto con esa entrada; la cobertura de simulación permanece en tests
  internos de comandos y persistencia.
- [#576](https://github.com/cavazquez/openttdrs/issues/576) — resultado visible
  de F5/F9, cerrado con `77589c67`; guardar, cargar y sus errores generan un
  aviso temporal ES/EN con el nombre de archivo y diagnóstico legible. El toast
  no captura teclado, permanece visible con la simulación pausada aunque el HUD
  técnico esté oculto, y la carga sólo sustituye la partida después de leerla
  correctamente. Las regresiones ECS cubren F5/F9, Ctrl+S/Ctrl+L, ambos fallos,
  preservación de estado/fuente, captura de la ventana de partidas y vencimiento
  del aviso; pasaron formato, Clippy estricto, 1.618 tests de cliente (2
  ignorados) y `sp1_playable_cycle` (2/2).
- [#577](https://github.com/cavazquez/openttdrs/issues/577) — smoke gráfico del
  paquete Linux y sesión de aceptación, completado con `4aef9c22` y el runtime
  `97f69b2a`. El [dry-run de release](https://github.com/cavazquez/openttdrs/actions/runs/35431897233)
  aprobó sus gates en Linux, macOS y Windows. El smoke actual comprueba el menú
  empaquetado y la presencia de sus assets desde un cwd aislado.

## Backlog ejecutable

El [manifiesto](active-backlog.json) identifica las tareas activas de 16.0.
Las [verificaciones completadas](../PARIDAD.md#verificaciones-de-simulación-y-partidas-en-160)
del primer bloque incluyen la traza de árboles, el suelo áspero, la fiabilidad,
el pago de carbón, el alcance de aviones y los campos de los SAV.

Las [inversiones y el reloj](../PARIDAD.md#inversión-de-trenes-y-reloj-de-simulación-en-160)
se verificaron frente a 16.0. La [catenaria de tranvía en rampa](../PARIDAD.md#catenaria-de-tranvía-en-rampa-de-puente) se cotejó en los seis zooms (#626).

Las pruebas de adelantamiento, barcos, despeje de depósitos, estaciones de la
ciudad y creación de carpetas se detallan en el
[registro de transporte y guardado](../PARIDAD.md#transporte-y-ventana-de-partidas-en-160).

En [jugabilidad](jugabilidad-16.md) se completaron las pruebas siguientes.

1. La calibración de F1 en la partida pequeña (#631), la [pausa en Kale](jugabilidad-16.md#pausa-con-toda-la-flota) (#646) y el [arrastre por la estación](jugabilidad-16.md#arrastre-por-la-estación) (#632).
2. La [lista y el guardado en marcha](jugabilidad-16.md#lista-y-guardado-en-marcha) (#644 y #647).
3. Las [pruebas de cámara](jugabilidad-16.md#cámara-sobre-terreno-en-pausa) (#634–#636), el [seguimiento del tren](jugabilidad-16.md#seguimiento-y-control-en-kale) (#637–#638) y el [movimiento de ventanas](jugabilidad-16.md#ventana-del-tren-en-movimiento) (#645).

Las [pruebas de vías y andenes](jugabilidad-16.md#construcción-y-andenes-en-sonwood) (#639–#643) verifican la construcción y cancelación, la selección del tren y las órdenes desde ambos extremos de la estación.

Los contratos V1 #582–#604 quedan cerrados con su evidencia histórica.
AIR-POSE, MENU-DIR, MENU-POS y AIR-ORACLE están resueltos en el
[contrato del corte](aircraft-render-alpha4.md). Antes de ALPHA4, el usuario
autorizó las siete correcciones de [controles y poses](controls-regressions-alpha4.md),
ahora cerradas en sus fixtures y límites documentados, con regresiones locales.
Nuevos atajos y publicación quedan fuera de ese bloque; CI remota y ALPHA4
se certifican por separado sobre su SHA candidata.

El agregador #603 sigue siendo fail-closed: sin 20 resultados explícitos para
la misma SHA, su salida es `not-run`, no verde. Eso impide inferir una
certificación V1 o paridad global a partir de los cierres.

Cada corte nuevo debe comenzar con una auditoría y tareas atómicas con
reproducción, métrica, tolerancia y criterio de cierre propios.

Construcción básica, fixtures PBS y ruta vial/JSON ya tienen evidencia acotada
(95 tests seleccionados incluyendo FTA); se reutiliza y se reejecuta al
certificar otro candidato. No se crean issues duplicados de esas pruebas.

## Cómo trabajar y cerrar

- Una tarea en implementación a la vez. Cerrar al satisfacer su aceptación
  original, con commit y evidencia; no ampliar su contrato después.
- Los gates V1 cerrados separan el falso éxito local. Para un corte nuevo, no
  llamar «CI verde» a un chequeo de binario si `--all-targets`, fuzz o el
  workflow siguen fallando o no se ejecutaron.
- Una tarea debe poder revisarse como un PR. Si aparecen dos causas
  independientes, dividir antes de continuar; el nuevo issue debe ser necesario
  para esta entrega, con reproducción y criterio de cierre propios.
- Usar tests de comportamiento para lógica y persistencia, ECS para interacción
  y el binario empaquetado para el recorrido visible. Los cambios de reglas
  nativas requieren un oracle OpenTTD apropiado. Una captura no certifica
  simulación ni compatibilidad SAV.
- Conservar las regresiones existentes. Un fallo ajeno se registra con alcance
  explícito; no se cambia un golden o una tolerancia para obtener verde.
- La evidencia técnica vive en su matriz o informe. El plan sólo enlaza el
  resultado; no se le agregan bitácoras de cada experimento.
- Los issues fuera del corte se cierran como **not planned**, nunca como prueba
  de implementación. Para reactivarlos hace falta un nuevo corte y una tarea
  concreta; un gap histórico no inicia automáticamente otro ciclo.

## Aceptación V1

Todos los contratos de cada fila del README ejecutados para el mismo SHA, con
los presupuestos de [acceptance-v1.md](acceptance-v1.md). Cero skips encubiertos,
umbrales ampliados o cierres `not planned` contados como cumplimiento. La
aceptación se publica por área; completar V1 no cierra paridad universal.

## Aceptación del corte alpha anterior

1. CI, plataformas, documentación y replay de fuzz verdes para el commit
   candidato, sin omitir pasos. Si aparece otro fallo, aislarlo antes de
   considerar listo el corte.
2. La ruta construida mediante comandos entrega y cobra antes de 40.000 ticks
   con replay idéntico; tras cargar JSON con carga a bordo, sus dos ramas
   continúan 2.000 ticks sin divergir y la recargada completa otra entrega.
3. Menú y guía ES/EN, confirmación visible de guardar/cargar y una sesión de
   15 minutos desde el paquete Linux: construcción → pago → guardar → cargar
   → nueva entrega. Conservar commit, configuración, reporte y artefactos.
4. Dry-run del workflow de release con smoke gráfico y gates existentes
   aprobados. La publicación posterior requiere un tag con la versión exacta y
   una revisión de sus artefactos.

**Resultado (2026-09-19):** los cuatro criterios se satisficieron. La
[CI de `aa8fe3d9`](https://github.com/cavazquez/openttdrs/actions/runs/35433985317),
plataformas y fuzz quedaron verdes; el dry-run de release y la sesión manual
del paquete quedan enlazados en #577. Después se creó el tag
[`v0.1.0-alpha.1`](https://github.com/cavazquez/openttdrs/releases/tag/v0.1.0-alpha.1),
el [workflow de release](https://github.com/cavazquez/openttdrs/actions/runs/35453383079)
publicó la prerelease y el Snap Store recibió la revisión 1 en
[`latest/edge`](https://snapcraft.io/openttdrs). La revisión se detectó después
como no arrancable bajo el mount read-only; la corrección queda acotada a
#582/#583 antes de publicar `0.1.0-alpha.2`.

El avance se mide por estos resultados y tareas aceptadas, no por cantidad de
commits, páginas de documentación o reducción de píxeles en una sola captura.

## Fuera de este corte

Paridad global Out2x/Out4x/Out8x, compositor universal, NewGRF completo, SAV
universal, matriz multiclima ilimitada, RNG runtime general, Oil Rig, oráculos
amplios road/rail, nuevos idiomas, Squirrel y red fuera de los dos clientes del
contrato V1. Las brechas y pruebas existentes se conservan en las matrices;
no se presentan como resueltas.

## Evidencia y antecedentes

- [Auditoría y disposición de los 15 issues anteriores](../audits/2026-09-18-direction.md).
- [Madurez y contratos técnicos](../PARIDAD.md).
- [Contratos, tolerancias y evidencia del corte V1](acceptance-v1.md).
- [Manifiesto del backlog](active-backlog.json), contrastado con GitHub al
  publicar este corte; el checker local valida consistencia documental, no
  consulta GitHub por sí mismo.
- [Historial anterior de 10.001 líneas](continuous-work-history-2026-09-18.md).

`AGENTS.md` conserva las reglas de trabajo y la autorización de publicación.
Su referencia a este archivo ahora resuelve a este plan. El backlog se ejecuta
de a una tarea atómica, con evidencia y documentación actualizada al cerrar.
