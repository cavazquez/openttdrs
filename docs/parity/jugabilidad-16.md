# Jugabilidad y fluidez frente a OpenTTD 16.0

**Estado al 19 de diciembre de 2026** · Plan de pruebas. Las
[tareas activas](../PARIDAD.md#jugabilidad-y-fluidez) tienen criterios
individuales. Los márgenes de tiempo y posición son propuestas iniciales
para contrastar con la variación del propio OpenTTD. Los apartados siguientes
detallan las series ya medidas.

La prueba que mejor representa la consulta del jugador es desplazar el mapa
por una estación de Kale con todos los vehículos en marcha. Aunque el promedio
sea de 30 FPS, pueden aparecer cuadros muy largos, un clic perdido o una
simulación que se atrasa. Cada efecto se comprueba por separado.

## Primer resultado del reloj del port

Diagnóstico previo a la corrección de #633.

La [prueba aislada de #633](../../crates/openttdrs-client/src/simulation.rs)
ejecuta los dos sistemas que configuran el tiempo de Bevy y cuenta las
llamadas a `FixedUpdate`. Se inyectan 60 s exactos a velocidad normal,
sin dibujar ni simular el mundo. El reloj se inicializa antes de contar.

| Actualizaciones por segundo | Tiempo que acumula el reloj virtual | Pasos de simulación disponibles |
| ---: | ---: | ---: |
| 30 | 48,6 s | 1.800 |
| 60 | 60 s | 2.222 |
| 120 | 60 s | 2.222 |

El límite anterior de 27 ms por actualización perdía 11,4 segundos de tiempo
virtual por minuto a 30 Hz. A velocidad normal sin red, el cliente puede
recuperar hasta cinco intervalos. El humo del tren consume los números
aleatorios una vez por paso de simulación, aunque se agrupen pasos en el mismo
cuadro. La prueba actual exige 2.222 pasos a las tres frecuencias.

## Reloj en partida real

El [registro de #633](traces/clock-16.json) conserva las huellas de los
binarios, del SAV y de las [doce series originales](traces/clock-16-raw.json.xz).
Se usaron Xvfb, Vulkan por software (Mesa llvmpipe), la vista normal de
640 × 480 y la misma partida pequeña en marcha. Se alternó el orden de los
motores entre repeticiones, sin entradas. Cada serie descarta cinco segundos
y mide los 60 siguientes. El reloj monotónico de cada proceso mide su propia
ventana. Una diferencia de un tick cabe en la fase de los extremos.

| Límite | Ticks OpenTTD | Ticks del port | Dibujos OpenTTD | Dibujos del port | Cambios X11 OpenTTD | Cambios X11 del port |
| --- | --- | --- | --- | --- | --- | --- |
| 30 Hz | 2222, 2223, 2223 | 2222, 2223, 2222 | 1800 | 1800 | 1564 | 1800 |
| 60 Hz | 2223 en las tres | 2222, 2222, 2223 | 3600 | 3600 | 1897, 1895, 1895 | 3600, 3600, 3599 |

En esta serie cada motor mantuvo su tasa de actualización. El desvío máximo
de la simulación fue 0,045 %, dentro del 1 % solicitado. No se omitió ningún
tick. XDamage cuenta las actualizaciones de la ventana en el servidor X.
Un cuadro puede modificar varios rectángulos o ninguno. Estos datos no miden
el barrido del monitor. Las series se tomaron antes de pasar la espera del
instrumento al bucle de eventos de la ventana para la medición de F1.

Una [segunda medición](traces/clock-16-build-load.json) con la espera en el
bucle de eventos coincidió con compilaciones en el equipo. En sus
[doce series](traces/clock-16-build-load-raw.json.xz), el reloj mantuvo la
secuencia y el mayor desvío fue de 0,09 %. El objetivo adicional de dibujo
falló. En 60 s el port dibujó 1.795, 1.798 y 1.800 cuadros a 30 Hz y 3.073,
3.561 y 3.222 a 60 Hz. El reloj de simulación y la regularidad de los
cuadros deben evaluarse por separado.

Para reproducir, aplicar `patches/openttd-16.0-clock/clock.patch` con
`git apply --unidiff-zero` a una copia de 16.0 y compilar el original con
SDL y el cliente con el perfil ci. Usar OpenGFX en ambos.

```sh
cargo test -p openttdrs-client --bin openttdrs-client --profile ci --locked normal_speed_fixed_steps_by_update_rate -- --nocapture
xvfb-run -a -s "-screen 0 640x480x24 -nolisten tcp" python3 scripts/compare_game_clock.py --native /ruta/a/openttd --client target/ci/openttdrs-client --out /tmp/reloj
```

Para exigir además el objetivo de dibujo usar `--require-draw-target`.
El archivo comprimido contiene un objeto con nombre de archivo y texto de cada
serie. Extraer las entradas junto a `clock.json` permite repetir el análisis
con `--replay DIRECTORIO` y los mismos binarios.

## Pausa en la partida pequeña

El [registro de F1](traces/pause-16.json) conserva los 20 intentos por motor
en el mismo Xvfb a 640 × 480 y 30 Hz, con el SAV del reloj y zoom normal.
Se usaron OpenTTD 16.0 con el parche del reloj y un cliente compilado
en modo release. La entrada se inyecta con XTest. Se detectan las letras del
indicador de pausa en la imagen visible de la ventana raíz. Los dos instantes
usan el mismo reloj monotónico de 1 ns. El mayor intervalo de muestreo al
detectar una transición fue 1,23 ms en el original y 1,35 ms en el port.

| Motor | Mediana | p95 | Máximo | Entradas perdidas | Duplicadas |
| --- | --- | --- | --- | --- | --- |
| OpenTTD | 18,21 ms | 31,63 ms | 31,79 ms | 0 | 0 |
| Port | 31,29 ms | 45,25 ms | 46,27 ms | 0 | 0 |

La diferencia de p95 es 13,63 ms. La primera diferencia de período se da en
la entrada 2, visible en el primero en OpenTTD y en el segundo en el port.
Al reproducir las muestras con la respuesta retenida un período, la sonda
detectó 36,96 y 36,88 ms de retraso mediano, incluido el intervalo de muestreo
durante la pausa. También rechazó las 40 secuencias sin respuesta.
F1 se procesa antes del paso de simulación. La combinación de ayuda queda
separada de la pausa. La [prueba de Kale](#pausa-con-toda-la-flota) corresponde a #646.

Para repetir la prueba con NumPy y las bibliotecas de X11, XDamage y XTest
instaladas, ejecutar en una pantalla virtual dedicada.

```sh
xvfb-run -a -s "-screen 0 640x480x24 -noreset -nolisten tcp" python3 scripts/compare_pause.py --native /ruta/a/openttd --client target/release/openttdrs-client --out /tmp/pausa.json
```

## Cámara sobre terreno en pausa

El [comparador](../../scripts/compare_camera_16.py) genera un SAV temporal a
partir de la misma partida de dos vagones en ambos motores. Verifica la
huella del SAV antes de centrar la vista en (160, −964). La marca está en
la ladera de (27, 33), doce píxeles sobre el nivel del mar. Los tiempos
corresponden al primer cambio visible en un recorte central de 180 × 144,
muestreado desde X11. Las posiciones salen de proyectar la marca sobre la
vista de cada motor, con sus propios redondeos. El script exige un único
cambio de vista por muesca o arrastre y comprueba la posición tras soltar.
Distribuye el inicio de los gestos en diez momentos del ciclo de pantalla
para evitar que cada repetición caiga en el mismo momento del refresco.

- [Arrastre](traces/camera-drag-16.json.xz) (#634). Los 120 arrastres de
  cada motor desplazaron la marca exactamente 160 px. La cámara se mantuvo
  quieta durante los 120 ms siguientes a soltar el botón. Entre los seis
  zooms el p95 estuvo entre 31,92 y 32,61 ms en OpenTTD y entre 46,73 y
  54,05 ms en el port. El mayor incremento por nivel fue de 21,62 ms.
- [Flecha derecha](traces/camera-arrow-16.json.xz) (#635). La pulsación
  de 500 ms se inicia 7 ms después de la actualización para que el corte
  quede entre cuadros. En las 20 repeticiones por motor el recorrido total
  fue 300 px. Tras soltar, las medianas fueron 52,75 px y 492,50 ms en
  OpenTTD y 53 px y 492,71 ms en el port. El error individual no superó
  1 px. La latencia inicial mediana, p95 y máxima fue 27,31 / 27,71 /
  27,79 ms frente a 36,58 / 37,50 / 37,94 ms. WASD conserva su inercia.
- [Zoom](traces/camera-zoom-16.json.xz) (#636). En los cinco pares de
  niveles, 20 idas y vueltas por par y por motor, coincidieron todas las
  posiciones de la marca. El port reproyecta el punto sobre el terreno
  y conserva las entidades al cruzar de Out2x a Out4x. En ese cruce el
  p95 pasó de 33,53 a 52,31 ms entre motores y al volver de 32,28 a
  53,29 ms. Esta última diferencia fue la mayor de las diez direcciones.

Los archivos comprimidos contienen los eventos, tiempos monotónicos,
vistas, identificadores de las entradas y huellas de los binarios. Ambos
corrieron a 640 × 480 con objetivo de 30 Hz en Xvfb y llvmpipe. La primera
entrada de cada serie ya muestra que un gesto puede verse un cuadro más
tarde en el port. Se midió la misma configuración de reloj que para F1.

```sh
for gesto in drag arrow zoom; do
    xvfb-run -a -s "-screen 0 640x480x24 -noreset -nolisten tcp" python3 scripts/compare_camera_16.py "$gesto" --native /ruta/a/openttd --client target/release/openttdrs-client --out "/tmp/$gesto.json"
done
```

## Construcción y andenes en Sonwood

El comparador de [autorraíl](../../scripts/compare_autorail_16.py) alisa doce
casillas en una copia de Sonwood. El de [andén](../../scripts/compare_platform_16.py)
extiende la estación 0 a cuatro casillas y coloca el tren 1 (ID 2) detenido
sobre ella. Antes de modificar una copia se comprueba la huella del SAV.
Ambos leen el resultado visible en X11 y el estado de la partida. Las trazas
incluyen las huellas de cada binario y la primera muestra que cayó en otro
intervalo de presentación.

Cada fila reúne 20 gestos por motor a 30 Hz, con resolución de 640 × 480,
zoom normal y OpenGFX. Se ejecutó primero el original y después el port.
Los tres valores son mediana, p95 y máximo en ms. El margen de p95 es
33,33 ms adicionales. En las seis series hubo cero entradas perdidas y cero
duplicadas.

| Gesto y registro | OpenTTD 16.0 | Port |
| --- | ---: | ---: |
| [Vista previa](traces/autorail-preview-16.json.xz), 240 centros | 17,93 / 32,85 / 35,81 | 29,65 / 45,46 / 47,37 |
| [Soltar y construir](traces/autorail-build-16.json.xz) | 17,64 / 32,85 / 33,07 | 31,55 / 46,83 / 48,10 |
| [Cancelar con Escape](traces/autorail-cancel-16.json.xz) | 17,80 / 31,31 / 32,32 | 29,27 / 44,58 / 45,09 |
| [Elegir la locomotora](traces/platform-click-16.json.xz) | 17,43 / 32,38 / 35,41 | 30,60 / 43,36 / 196,74 |
| [Orden desde la primera casilla](traces/platform-click-16.json.xz) | 18,58 / 31,29 / 35,55 | 42,75 / 60,85 / 64,68 |
| [Orden desde la última casilla](traces/platform-click-16.json.xz) | 16,72 / 31,28 / 31,61 | 43,48 / 57,06 / 97,67 |

La vista previa sigue doce centros a cuatro casillas por segundo. Se detectan
dos líneas claras sobre la diagonal del suelo. Al soltar, el mapa cambia
una vez de 0 a 4095 en la máscara de vías. Los precios son distintos,
1.080 en OpenTTD y 1.200 en el port, con gastos de marcha por separado.
[Antes de actualizar el mapa después de la entrada](traces/autorail-build-before-16.json.xz),
el p95 del port era de 77,69 ms. Al cancelar sobre ocho casillas, Escape
desactiva la herramienta y conserva la barra. Ni soltar ni el clic siguiente
construyen. El primer gesto de cada serie de vía ya cruza un intervalo
adicional en el port.

El primer clic de selección tardó 196,74 ms en el port. El p95 cumple el
margen, pero la apertura inicial sigue siendo perceptible. El original deja
una ventana de estación detrás de la del tren y el port abre sólo la del
tren. El espacio vacío abre la estación en ambos. Un tren detenido por el
jugador no gasta la noticia de primera llegada. Con la herramienta de órdenes,
las dos puntas producen una única orden nueva hacia la estación 0. La lista
pasa de una a dos y se restablece entre gestos. El original activa Ir a
automáticamente y en el port se elige Ir a y luego Elegir en el mapa.

Para repetir, aplicar en orden `clock.patch` y `ui.patch` de
[los parches de observación](../../patches/openttd-16.0-clock/) con
`git apply --unidiff-zero` en una copia del original 16.0. Compilar con SDL y
usar el port en modo release. Se usó Xvfb con Vulkan por software y Mesa
llvmpipe. El registro de controles se habilita sólo dentro de estas pruebas.

```sh
for prueba in autorail platform; do
    xvfb-run -a -s "-screen 0 640x480x24 -noreset -nolisten tcp" python3 scripts/compare_${prueba}_16.py --native /ruta/a/openttd --client target/release/openttdrs-client --out "/tmp/$prueba.json"
done
```

## Estado de Kale durante los gestos

La partida original tiene 3.293 vehículos, 151 cabeceras de tren, 245
estaciones y 1.750 vehículos con órdenes. Para verificar el estado al
guardar, construir `sav_profile` en release y ejecutar

```sh
OPENTTDRS_PROFILE_ROUNDTRIP=1 target/release/sav_profile save/Kale_TitleGame.sav --ticks 420 --newgrf
```

El SAV de origen usa SLV 352 y referencias a las órdenes externas. El
exportador debe reconstruir las listas modernas junto con los índices de
cada vehículo. Conservar los bytes antiguos bajo la versión nueva perdía
las órdenes. También debe conservar huecos entre identificadores de
estación, destinos de depósito dinámicos y la identidad de cada unidad.
La relectura tras 420 pasos conservó los recuentos y las secuencias de
destinos y tipos de orden. Esta comprobación usa el lector del port.

En el tren 138, el mineral de una orden de carga completa volvía al
andén de origen. Se recupera la fase de carga y se conserva el mineral a
bordo. La recogida directa de un camión en la mina sigue teniendo origen
industrial. Al reconstruir la formación se utiliza el historial de las
unidades, incluida la última recta antes de la curva. El tren pasa de
(51, 6) a (86, 6) en 1.200 pasos. En ese intervalo, con y sin aplicar
los catálogos locales, se conservaron los 3.293 vehículos. Se probaron
también el cambio de vía con ruta incompleta, dos curvas paralelas junto
a una señal y la entrada a depósito guardada a mitad de la maniobra.

Quedan límites del modelo. Cuando la cabeza ya está dentro del depósito
al abrir el SAV, la formación termina de entrar en una actualización.
Este control comprueba la continuidad de los vehículos y de sus órdenes.
No acredita la coincidencia de cada posición, velocidad ni tiempo de
servicio con el original.

## Lista y guardado en marcha

Las dos pruebas usan la partida completa, 640 × 480, zoom normal y 30 Hz
con Xvfb y renderizado por software. Las series incluyen los hashes de los
ejecutables y el SAV. Las medidas corresponden a este equipo y a estos
gestos. La [orientación de los vagones](vagones-kale-16.md) se comprueba
aparte contra los datos originales.

| Tiempo hasta ver filas pulsables (#644) | Primera vez | Mediana de reaperturas | p95 de reaperturas | Mediana total | p95 total | Máximo |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| OpenTTD 16.0 | 132,33 ms | 118,80 ms | 135,52 ms | 120,45 ms | 135,15 ms | 135,52 ms |
| Port | 116,29 ms | 72,50 ms | 140,83 ms | 77,06 ms | 119,16 ms | 140,83 ms |

En las [20 aperturas por motor](traces/kale-list-16.json.xz) se cotejaron
las dos primeras filas y se pulsó la primera. En la compañía 0 se listaron
151 trenes por número, sin agrupar. Se abrió el tren 1, vehículo 29, una
vez por intento. No se perdieron clics. La espera termina cuando las filas
son visibles, antes de pulsarlas. El port conserva el clic breve aunque la
pulsación y la suelta lleguen durante el mismo cuadro.

| Mayor intervalo entre movimientos (#647) | Control | Con guardado | Pausa adicional |
| --- | ---: | ---: | ---: |
| OpenTTD 16.0 | 35,11 ms | 63,31 ms | 28,20 ms |
| Port | 79,10 ms | 90,82 ms | 11,72 ms |

En las [tres pasadas por condición y motor](traces/kale-save-16.json.xz)
se mantuvo el arrastre a 120 px/s. Los dos motores estuvieron por debajo de
100 ms. El intervalo absoluto en el port fue mayor también en el control.
El margen de 33,33 ms se aplica al incremento al guardar. Cada F5 escribió
un archivo nuevo en una carpeta temporal. El lector del port volvió a abrir
los seis archivos y el SAV de partida quedó intacto. El parche de OpenTTD
asigna F5 al guardado normal en segundo plano sólo durante la prueba.

Para reproducir se usan los parches de la prueba de andenes y, después,
`save.patch`. Compilar los dos programas y `sav_profile` en release y ejecutar

```sh
xvfb-run -a -s "-screen 0 640x480x24 -noreset -nolisten tcp" python3 scripts/compare_train_list_16.py --native /ruta/a/openttd --client target/release/openttdrs-client --out /tmp/lista.json
xvfb-run -a -s "-screen 0 640x480x24 -noreset -nolisten tcp" python3 scripts/compare_kale_drag.py --action save --reader target/release/sav_profile --native /ruta/a/openttd --client target/release/openttdrs-client --out /tmp/guardado.json
```

## Cómo preparar una comparación

1. Usar la misma computadora, resolución, escala de interfaz, tema gráfico,
   zoom, cámara, velocidad y límite de presentación en ambos programas.
   Registrar versiones, configuración, modelo de pantalla y precisión del reloj.
2. Abrir una copia del mismo SAV en cada motor. Para la flota completa usar
   `Kale_TitleGame.sav` y verificar la suma indicada en el [caso del tren 2902](kale-train-follow.md).
   Anotar compañía, trenes y unidades cargadas. La copia JSON que conserva
   sólo el tren sirve de control para el port. Si falta tráfico en un motor,
   documentar la diferencia antes de atribuirle una ventaja de rendimiento.
3. Alternar el orden de los programas entre repeticiones. Reproducir el mismo
   movimiento del ratón o teclado desde el mismo estado y guardar una serie
   por programa. Separar la primera apertura de una ventana de sus reaperturas.
4. Asociar cada entrada a la primera imagen presentada que muestra el efecto
   esperado. Usar un reloj común o una captura externa sincronizada. Registrar
   el tiempo de recepción, el de presentación, el cuadro, el tick y el objeto
   afectado. Medir sólo la actualización interna omite espera de presentación.
5. Para la comprobación manual, alternar las dos aplicaciones sin identificar
   la versión al jugador. Registrar si tuvo que repetir un clic, corregir el
   arrastre o esperar a que apareciera el resultado. Reproducir cada diferencia
   con el gesto aislado de su tarea.

## Pausa con toda la flota

En Kale a 640 × 480 y 30 Hz, la [prueba de F1](../../scripts/compare_pause.py)
midió la aparición del indicador de pausa. Cada ejecución comprobó también
el último tick, dos segundos sin avances, desplazamiento de la cámara y
reanudación. Los 20 intentos por motor dieron una transición por pulsación,
sin pérdidas ni duplicados. El [registro de la sesión](traces/kale-pause-16.json.xz)
incluye las entradas, las muestras y el control que suprime la respuesta.

| Motor | Mediana | Percentil 95 | Máximo |
| --- | ---: | ---: | ---: |
| OpenTTD 16.0 | 19,36 ms | 31,41 ms | 32,25 ms |
| openttdrs | 37,82 ms | 57,73 ms | 58,43 ms |

La diferencia del percentil 95 fue de 26,32 ms, dentro del margen de
33,33 ms de #646. Para repetirlo en una pantalla X11 aislada, usar el
mismo binario de referencia instrumentado para el reloj.

```sh
python3 scripts/compare_pause.py --kale --repeat 20 \
  --native "$NATIVE" --client "$CLIENT" --out kale-pause.json
```

## Qué medir primero

| Caso | Prueba | Criterio inicial |
| --- | --- | --- |
| [#631](https://github.com/cavazquez/openttdrs/issues/631) Respuesta | Calibrar con F1 en una partida pequeña. Introducir un cuadro de demora en una ejecución de prueba. | Detectar la demora y señalar una entrada sin respuesta. |
| [#632](https://github.com/cavazquez/openttdrs/issues/632) Tirones | Hacer tres recorridos de 30 s por la estación en Kale completa. Repetir en pausa. | Comparar el intervalo máximo y la mediana de los percentiles 99 de cada recorrido. Admitir un período de pantalla adicional en ese percentil y ninguna pausa extra de más de 100 ms. |
| [#633](https://github.com/cavazquez/openttdrs/issues/633) Ritmo | Contar ticks consecutivos durante 60 s de juego normal a 30 Hz y a 60 Hz. Repetir tres veces por frecuencia. | Hasta 1 % de diferencia con el original en cada frecuencia. Registrar cualquier salto. |
| [#646](https://github.com/cavazquez/openttdrs/issues/646) Pausa | Pulsar F1 una vez con toda la flota. Seguir moviendo la cámara. | Una transición, cámara activa y cero ticks durante los dos segundos posteriores a la pausa efectiva. |
| [#644](https://github.com/cavazquez/openttdrs/issues/644) Lista de trenes | Abrir la lista de la compañía y seleccionar la primera fila. | Medir hasta ver filas correctas que respondan al clic. Verificar la identidad del tren abierto. |
| [#647](https://github.com/cavazquez/openttdrs/issues/647) Guardado | Arrastrar el mapa mientras se escribe un SAV nuevo. Hacer tres pasadas con y sin guardado por motor. | Comparar la pausa añadida por guardar. Margen de un período sobre el original. Reabrir el archivo obtenido. |

Para acciones discretas cronometradas, hacer 20 repeticiones por programa.
Informar mediana, percentil 95 y máximo en milisegundos. El percentil 95
indica el tiempo en que ya respondieron 19 de los 20 intentos. Probar un
margen de un período de pantalla sobre ese valor del original, unos 16,7 ms
a 60 Hz o 33,3 ms a 30 Hz. Contar aparte los eventos perdidos y duplicados.
Cualquiera de los dos impide dar por aprobado el control.

## Cómo aislar lo que se siente diferente

- **Cámara** (#634–#636). Arrastrar 160 píxeles en los seis zooms, soltar
  una flecha tras 500 ms y volver al zoom anterior sobre una ladera marcada.
  Medir la posición al soltar y el desplazamiento residual por separado.
- **Seguimiento** (#637–#638). Comparar un clic y un doble clic en Centrar
  con el tren 2902. Verificar cuándo la cámara sigue al tren y si el jugador
  recupera el control al mover el mapa.
- **Vías** (#639–#641). Observar la punta de la vista previa, confirmar una
  recta y cancelar otra con Escape. Revisar qué casillas cambiaron y el saldo
  después de soltar el botón.
- **Selección y órdenes** (#642–#643). Elegir la locomotora sobre un andén
  y asignar la misma estación desde casillas distintas. Comparar la ventana
  activa, el identificador de destino y cuántas órdenes se insertaron.
- **Ventanas** (#645). Al mover la ficha del tren, registrar la distancia
  entre el cursor y el punto de agarre. Verificar que el mapa quede quieto.

Para cerrar cada caso, adjuntar las dos series, el primer cuadro afectado y
una prueba que reproduzca el fallo. Si las medidas coinciden, registrar la
escena y su variación. El resultado vale para esa interacción. La
[tolerancia visual de los seis zooms](bevy-020-migration.md) se aplica a
las imágenes y deja intactos los criterios de respuesta y control.
