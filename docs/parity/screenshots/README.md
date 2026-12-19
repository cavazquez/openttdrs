# Screenshots de paridad

Capturas de evidencia visual. Documentación viva: [../../PARIDAD.md](../../PARIDAD.md).

## Ventanas y subventanas

La matriz tipada `WINDOW_PARITY_MATRIX`, en
`crates/openttdrs-client/src/ui/windows_shot.rs`, relaciona cada
`FloatingWindowId` con su familia, archivo/clase de OpenTTD 15.3, parent lógico
y condición de ventana upstream o extensión propia. Un test exige cobertura
exacta: una entrada por cada ID, sin faltantes ni duplicados.

`WINDOW_REFERENCE_GEOMETRY` registra los tamaños iniciales, mínimos, paso de
resize y política `auto`/`center` de `WindowDesc`. `spawn_floating_window`
aplica la variante primaria al crear el marco (#243): width/height conocidos,
centrado cuando corresponde, y clamp que evita toolbar/statusbar a 1280×720.
Las preferencias pueden persistir `Id=x,y` o `Id=x,y,w,h`. Al reabrir, una
posición guardada se conserva si está libre; si colisiona con otra ventana ya
visible (incluidas instancias de la misma clase), la apertura nueva entra en la
cascada automática para que no quede oculta detrás de ella.

La matriz completa puede exportarse como JSON para tooling/CI:

```bash
OPENTTDRS_WINDOW_MATRIX=/tmp/openttdrs-window-matrix.json \
  cargo run -p openttdrs-client
```

El archivo se escribe al instalar el plugin de UI; se puede cerrar el cliente
una vez iniciado. El JSON (schema v2) incluye commit upstream, `rust_impl`,
`capture_stem`, `window_key` (class + instance), `known_gaps` (issue por
categoría) y un bloque `report.missing_captures` para ausencias no silenciosas.

La matriz histórica de ventanas se obtuvo con el commit `14ec60f248547d4d062a1160f0fc26d742319888`
(tag 15.3), registrado en `../openttd-reference-15.3.json`.

La compilación gráfica sin parches usa actualmente OpenTTD 16.0. El script
comprueba el commit, la versión del binario y los archivos de OpenGFX 8.0.

```bash
bash scripts/build_openttd_ui_reference.sh
```

Dependencias mínimas en Debian/Ubuntu: `libsdl2-dev`, `libpng-dev`,
`libfreetype6-dev` y `liblzma-dev`. El script rechaza una build sin LZMA porque
no puede cargar `opntitle.dat`, aunque el enlace del ejecutable haya terminado
sin error.

El binario queda por defecto en `/tmp/openttdrs-openttd-16.0/openttd`. Para que
las referencias no dependan de configuración, autosaves o contenido personal,
debe ejecutarse con un perfil XDG aislado:

```bash
XDG_DATA_HOME=/tmp/openttdrs-ref-data \
XDG_CONFIG_HOME=/tmp/openttdrs-ref-config \
  /tmp/openttdrs-openttd-16.0/openttd \
  -v sdl -s null -m null -r 1280x720 -I OpenGFX -x -Q
```

Para capturar la composición completa en las dos resoluciones base:

```bash
bash scripts/capture_ui_reference.sh
```

Para aislar una ventana por su `storage_key`:

```bash
OPENTTDRS_WINDOW_SHOT_ID=Vehicle bash scripts/capture_ui_reference.sh
OPENTTDRS_WINDOW_SHOT_ID=Orders bash scripts/capture_ui_reference.sh
```

`TownAuthority` ofrece además estados reproducibles para sus acciones:

```bash
OPENTTDRS_WINDOW_SHOT_ID=TownAuthority \
OPENTTDRS_TOWN_AUTHORITY_SHOT_STATE=no-funds \
  bash scripts/capture_ui_reference.sh
OPENTTDRS_WINDOW_SHOT_ID=TownAuthority \
OPENTTDRS_TOWN_AUTHORITY_SHOT_STATE=unavailable \
  bash scripts/capture_ui_reference.sh
```

Para comprobar escalado:

```bash
OPENTTDRS_WINDOW_SHOT_ID=Vehicle OPENTTDRS_SHOT_UI_SCALE=2 \
  bash scripts/capture_ui_reference.sh
```

Las salidas quedan como `1280x720/window_<id>_<scale>x.png` y
`1920x1080/window_<id>_<scale>x.png`. Un ID desconocido no genera captura y se
informa como error; antes de incorporar una referencia se debe usar una clave
presente en la matriz. Las escalas aceptadas van de 0.5× a 4×.

## Menú principal

El smoke de la portada no inicia una partida. Con un display real o Weston
headless, `OPENTTDRS_MAIN_MENU_SHOT` guarda el menú ya compuesto y termina el
proceso; `OPENTTDRS_LANGUAGE` permite verificar los textos ES/EN:

```bash
OPENTTDRS_LANGUAGE=es \
OPENTTDRS_SHOT_RES=1280x720 \
OPENTTDRS_MAIN_MENU_SHOT=/tmp/openttdrs-menu-es.png \
  cargo run -p openttdrs-client --features dynamic_linking
```

El flujo comprueba que el menú actual se compone sin depender de variables,
archivos privados ni consola. Los escenarios de carretera usados por pruebas
de simulación son fixtures internos y no tienen una captura de menú dedicada.

## Smoke gráfico del paquete Linux

El workflow de release también prueba el ejecutable **ya empaquetado**, no el
checkout. En Linux extrae el `.tar.gz`, arranca desde un cwd temporal sin
`assets/` ni `reference/`, fija `OPENTTDRS_ASSET_ROOT` al directorio extraído y
usa `Xvfb` con Lavapipe (`WGPU_BACKEND=vulkan`) y un perfil XDG aislado. Toma el
menú real en español y exige que esté compuesto a 1280×720 con contenido no
plano. [`check_release_graphical_smoke.py`](../../../scripts/check_release_graphical_smoke.py)
rechaza pantalla vacía, timeout, panic o captura ausente. El
smoke también exige el shader
`assets/shaders/rail_glass_post_process.wesl`, además de fuente, OpenGFX,
música y sonidos, por lo que un paquete incompleto falla antes de llamarse
usable.

Para repetirlo sobre un paquete Linux local:

```bash
OPENTTDRS_RELEASE_GRAPHICAL_SMOKE=1 \
OPENTTDRS_RELEASE_SMOKE_ARTIFACT_DIR=/tmp/openttdrs-release-smoke \
  ./scripts/smoke_release_package.sh \
  dist/openttdrs-0.1.0-alpha.1-linux-x86_64.tar.gz
```

El directorio de evidencia conserva `menu.png`, su log, el log dedicated y
`package.sha256`. El workflow los sube incluso si falla el smoke.

## Gate visual por familia (#297, #299, #300, #301, #302)

La fase 1 cubre `Vehicle`, `Orders`, `Timetable`, `Depot`, `Town` e `Industry`.
La fase 2 añade los pickers `RailStation`, `Airport`, `RoadStop`, `Object`,
`Bridge`, `Dock`, `Buoy`, `RailWaypoint`, `RoadWaypoint`, `Tree`, `Terraform`,
`Sign`, `DepotBuild` y `Signal`.
La fase 3 añade `Finances`, `CompanyView`, `GraphIncome`,
`GraphOperatingProfit`, `GraphCompanyValue`, `CargoPaymentRates`,
`SubsidyList`, `League`, `NewsHistory` y `NewsSettings`. En OpenTTD 15.3 la
última no es una ventana separada: su referencia explícita es `Game Options`,
registrada como `settings/game-options` en `capture_route`.

La fase 4 añade `NewGrf`, `SoundMusic`, `DisplayOptions`,
`PathfindingSettings`, `CargoDistSettings`, `AiSettings`, `Help`,
`CheatWindow`, `QueryString`, `ErrorDialog` y `OnScreenKeyboard`. OpenTTD 15.3
concentra las tres preferencias separadas del port (`DisplayOptions`, PBS y
CargoDist) en la pestaña Advanced de `Game Options`; esas entradas registran
esa equivalencia semántica como `game-options/advanced`, sin declarar una clase
upstream inexistente. `QueryString` y OSK usan el filtro real de esa pestaña
como dueño temporal, y ErrorDialog se provoca con un error crítico estable. El
La fase 5 añade `TownAuthority`, `TownDirectory`, `IndustryDirectory`,
`IndustryProduction`, `StationDirectory`, `Station`, `VehicleList`,
`BuyVehicle`, `VehicleDetails`, `DestinationPicker`, `Refit`, `SharedOrders`,
`Autoreplace`, `ExtraViewport`, `SignList` y `LinkGraphLegend`. Sus subventanas
se abren desde el widget dueño real; `DestinationPicker` usa la selección de
estación con Ctrl y una sonda sin mutación. El manifiesto conjunto es
[`window-regression.json`](window-regression.json); cada perfil vive en:

```text
window-regression/<id>/<resolución>-<escala>x/
  reference.png   # OpenTTD 15.3, commit fijado
  candidate.png   # openttdrs
  diff.png        # RGBA, generado determinísticamente
  sidecar.json    # hashes, geometría, métricas y tolerancia
```

El driver C++ versionado en
[`patches/openttd-15.3-ui-capture/`](../../../patches/openttd-15.3-ui-capture/)
abre la ventana del fixture sin usar estado de usuario ni configuraciones
persistentes. La fase 2 activa la ruta real de cada picker (toolbar, selector o
chooser); `capture_route` queda en el manifiesto y el sidecar para hacer esa
apertura auditable. Vehicle, Orders, Timetable y Town usan
`mvp_openttd_rich.sav`; Depot e Industry usan `rail_signals_mixed.sav`; los
pickers construction usan `mvp_openttd_rich.sav`. El driver normaliza en
memoria el puntero de ciudad ausente de la industria del fixture rico antes de
abrir su directorio o gráfico de producción; no modifica el archivo de partida.
El candidato carga exactamente
el mismo `.sav` mediante `OPENTTDRS_SAV_LOAD`, y ambos drivers congelan el tick
de simulación antes de medir. Para generar/actualizar los cuatro artefactos de
cada perfil se requieren `xvfb`, `xauth` y `weston`: OpenTTD se
ejecuta en Xvfb y el cliente en Weston headless con renderer GL. Así ambos
procesos reciben una superficie virtual de la resolución pedida y se rechaza
un compositor que silenciosamente devuelva 1280×720 al solicitar 1920×1080.

```bash
sudo apt install xvfb xauth weston
# Preparar la copia histórica sólo si aún no existe.
test -d reference/openttd-15.3-oracle || ./scripts/setup_openttd_oracle_fork.sh reference/openttd-15.3-oracle
./patches/openttd-15.3-ui-capture/integrate.sh
cmake -S reference/openttd-15.3-oracle -B /tmp/openttdrs-openttd-15.3-ui \
  -DOPTION_USE_ASSERTS=OFF
cmake --build /tmp/openttdrs-openttd-15.3-ui --target openttd
OPENTTDRS_UI_CAPTURE_BIN=/tmp/openttdrs-openttd-15.3-ui/openttd \
  bash scripts/capture_window_visual_baselines.sh
```

La comprobación no requiere Pillow ni ImageMagick y falla ante artefacto
ausente, dimensión distinta, sidecar desactualizado o diff por encima de la
tolerancia declarada:

```bash
python3 scripts/window_visual_regression.py
```

### Roles y certificación V1 (#584)

`window-regression.json` es ahora un manifiesto **diagnóstico** explícito
(`schema_version: 2`,
`comparison_role: openttd_similarity_diagnostic`). Sus 57 capturas conservan
la comparación histórica contra OpenTTD y sus tolerancias amplias; un resultado
`status: diagnostic` sólo afirma integridad de esos artefactos, nunca semejanza
actual ni ausencia de regresiones del cliente.

El mismo gate admite un manifiesto independiente con
`comparison_role: client_regression`, siempre invocado de forma explícita:

```bash
python3 scripts/window_visual_regression.py \
  --manifest /ruta/al/client-regression.json \
  --mode certification \
  --candidate-sha "$GITHUB_SHA"
```

Ese rol rechaza tolerancias universales, `accepted_differences` y perfiles sin
ROI fijo. El presupuesto V1 no es configurable: en cada ROI, como máximo el
0,5 % de píxeles puede tener delta RGBA máximo mayor que 8, y la media absoluta
por canal normalizada debe ser menor o igual a `1/255` (equivale a 1 en la
escala 0–255). `required_controls` exige una aserción separada
`present: true` y `actionable: true` por texto/control; no se promedian
regiones para ocultar un botón roto.

Cada sidecar de certificación lleva un `baseline_provenance` y una
`candidate_provenance` ligados al PNG: SHA candidata completo, fecha RFC3339,
comando de captura, origen `runtime`, perfil, hash del PNG y un `capture_id`
derivado. Para generar esos sidecars hace falta una declaración fresca de la
captura:

```bash
python3 scripts/window_visual_regression.py \
  --manifest /ruta/al/client-regression.json \
  --mode certification \
  --candidate-sha "$GITHUB_SHA" \
  --candidate-provenance /ruta/a/candidate-provenance.json \
  --write-sidecars
```

El reporte JSON separa `artifact_integrity`, `client_regression` y
`openttd_similarity`; una categoría no implica las otras. [#590](https://github.com/cavazquez/openttdrs/issues/590)
incorpora la certificación runtime de Órdenes: ocho perfiles, manifiesto
[`orders-v1-regression.json`](orders-v1-regression.json), PNG y sidecars
versionados. Su alcance y reproducción están en
[`../orders-v1.md`](../orders-v1.md).

Durante la regeneración local puede limitarse a una ventana sin que las otras
ausencias oculten el resultado:

```bash
OPENTTDRS_WINDOW_CAPTURE_IDS=Vehicle \
  OPENTTDRS_UI_CAPTURE_BIN=/tmp/openttdrs-openttd-15.3-ui/openttd \
  bash scripts/capture_window_visual_baselines.sh
python3 scripts/window_visual_regression.py --window Vehicle
```

El reporte JSON etiqueta separadamente `absence`, `geometry`, `iconographic`
y `chromatic` para el archivo diagnóstico, y errores de integridad,
procedencia, controles o presupuesto para certificación. Las diferencias
aceptadas sólo pertenecen al archivo diagnóstico y deben citar su categoría y
un issue abierto. La prueba de mutación y el gate del manifiesto canónico forman
parte de los checks Python compartidos de CI: una captura ausente, una dimensión
distinta, un hash/sidecar obsoleto o una diferencia fuera de presupuesto no
pueden pasar silenciosamente.

Las demás ventanas todavía son el inventario de #240. Las seis de la fase 1
citan #297, los 14 pickers construction de la fase 2 citan #299, las diez
entradas economy/reports de la fase 3 citan #300, las once de settings/dialogs
de la fase 4 citan #301 y las 16 de mundo/vehículos de la fase 5 citan #302;
así una ausencia no queda sin dueña. Sólo `DevConsole`, `TileInspector`,
`GenLand`, `Goals` y `Story` quedan pendientes para completar las 62 entradas
de `WINDOW_PARITY_MATRIX`.
