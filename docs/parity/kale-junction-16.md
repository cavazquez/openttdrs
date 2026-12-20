# Kale y la salida de Cunfingway en OpenTTD 16.0

Pruebas del 20 de diciembre de 2026 sobre el cliente posterior a la revisión 7
del Snap 0.2.0. Los resultados de esa revisión siguen en [el informe del Snap](snap-020.md).

## Rampas viales a distancia

Caso cerrado para la vista de Kale centrada en (204, 117). La modificación
de la catenaria de tranvía en `8b510e15` quitaba a **todas** las rampas
viales la fuente que usa el visor para recortar y redondear por bandas.
En la escala 8 el desplazamiento habitual era de 7 píxeles de origen
en horizontal y 6 en vertical, casi un píxel de pantalla. La traza de la
revisión 7 contenía 139 dibujos de rampa frente a 143 fragmentos recortados
en la revisión 6. De los 1.492 píxeles que empeoraban, 1.156 recuperaron
su color al aislar el cambio de rampas y quedaron 336 en la escena.

Al comparar las trazas de dibujo del cliente corregido con la revisión 6
coinciden la posición, el recorte y el ancla de los 143 fragmentos de 139
rampas visibles. La unión de los rectángulos de dibujo de las revisiones
6 y 7, con límites superiores exclusivos, abarca 4.654 píxeles. Coinciden
todos con la revisión 6, incluidos los 1.156 que empeoraban en esa unión.

El visor conserva esa fuente salvo al combinar la rampa con una superficie,
un revestimiento o el tendido de carretera o tranvía. En esos casos las
capas comparten el intervalo de profundidad para mantener visible el poste.
`bridge_heads_use_native_draw_origin_in_all_four_directions` verifica
también la presencia de la fuente para las rampas viales simples.

### Medición completa

Se usó `Kale_TitleGame.sav`, OpenGFX, OpenTTD 16.0 con `8bpp-simple`,
800 × 600 en pausa, sin vehículos ni letreros, sin traslación ni recorte
del cuadro. Para cada píxel se compara la suma de las diferencias absolutas
de sus canales con OpenTTD. Las primeras tres columnas numéricas toman
la revisión 6 como base. Las mejoras se cuentan aparte.

| Escala | Empeoraban en la 7 | Empeoran ahora | Mejoran ahora | Píxeles distintos de OpenTTD ahora |
| --- | ---: | ---: | ---: | ---: |
| 0.25 | 0 | 0 | 0 | 15.608 |
| 0.5 | 0 | 0 | 0 | 17.746 |
| 1 | 0 | 0 | 368 | 12.187 |
| 2 | 646 | 468 | 585 | 199.601 |
| 4 | 560 | 269 | 488 | 46.710 |
| 8 | 1.492 | 336 | 462 | 307.902 |

La escala 8 pasó de 1.492 a 336 en la última ejecución completa.
Los recuentos de la escena variaron entre ejecuciones. En las pruebas
con las tres correcciones, la escala 2 dio entre 468 y 736 píxeles que
empeoran, la escala 8 entre 336 y 338.
Las cifras absolutas incluyen todo el mapa visible. Sigue pendiente
la coincidencia exacta del muestreo a distancia. El umbral de menos de
1.000 empeoramientos por escala se cumple también frente a la revisión 7
(0, 0, 0, 42, 127 y 154).

Las [17 máscaras](evidence/kale-bridge-masks.json) exigen la posición exacta
de los colores elegidos de los puentes. En la escala 8 cubren una muestra
por cada dibujo 2445 a 2452. Las ocho fallan en la revisión 7 y pasan
con el ajuste. A escala 1 se conservan los tres puntos testigo de las
conexiones. La comparación de `scripts/compare_tram_ramp_16.py` pasó
en los seis zooms tanto con `8bpp-simple` como con `32bpp-optimized`,
sin pérdida de postes, sobrantes, cambios de color ni filtración a la
carretera de control. Las 26 máscaras de la costa también pasaron.

Para repetir la comparación con los directorios de capturas de la revisión
6 y del original, ambos deben seguir el formato `ESCALA/world.png`.

```sh
python3 scripts/capture_kale_bridge_heads.py --binary "$CLIENT" --out "$NEW" --software
python3 scripts/compare_renderer_upgrade.py --baseline "$REV6" --candidate "$NEW" \
  --oracle "$NATIVE" --objects docs/parity/evidence/kale-bridge-masks.json \
  --max-worsened-pixels-exclusive 1000 --report "$REPORT"
```

## Desvío del tren 138

Caso cerrado para el orden de las capas y las dos ramas elegidas. Con
cámara fija, el balasto y los rieles compartían profundidad por redondeo
de `f32`. Reconstruir las teselas al cambiar una reserva alternaba su orden
de dibujo. Las capas de `DrawTrackBits` ahora tienen profundidades distintas
y crecientes dentro de la misma fila.

Había además una diferencia en la simulación. Al abandonar el andén,
la primera señal de ruta quedaba fuera de las 16 teselas examinadas.
Ahora se consulta hasta el límite de reserva del motor, respetando una
señal convencional intermedia y la estación siguiente. La elección de una
aguja usa la entrada y salida conocidas. El último vagón mantiene la misma
rama elegida por la locomotora mientras siga ocupada. Se conserva el
oscurecimiento de las reservas que dibuja el original.

La lectura nativa de `GetRailReservationTrackBits` tras `CallVehicleTicks`
para (58, 6) y (58, 7) dio la secuencia siguiente. Se cuentan ticks desde
el estado inicial de Kale (3.703.074). La prueba de 501 estados de
`kale_train_orientation` exige las cuatro fases, la pista bajo cada unidad
y las dos máscaras de infraestructura constantes (0x29 y 0x15).

| Primera observación | OpenTTD | Port | Reserva en las dos casillas |
| --- | ---: | ---: | --- |
| Sin reserva | 0 | 0 | 0, 0 |
| Ambas curvas | 53 | 37 | 0x20, 0x10 |
| Segunda curva | 414 | 379 | 0, 0x10 |
| Libre | 430 | 396 | 0, 0 |

Queda abierta la diferencia temporal de esta salida. No se compara un
vagón contra otro por número de cuadro. El ensayo de pantalla de 600 ticks
mantiene la cámara en (-1440, -928) a escala 1 y usa el área de 60 × 43
en (88, 336). Exige vagones cruzando el desvío, cero balasto en los
562 puntos de riel de referencia, ambas ramas ajenas estables y coincidencia
íntegra del área durante las diez últimas muestras. De 226 muestras
anteriores, 137 exponían balasto y 186 cambiaban alguna rama ajena.
Pasaron las 245 muestras del cliente final y las 486 del original.

## Ventana del tren

Caso cerrado para la ventana del tren 138 con el perfil inicial de 640 × 480.
La disposición del port coloca la formación, el estado y las acciones
debajo del visor. La altura fija de 134 dejaba esas filas sobre el mapa.
El marco ahora se ajusta al contenido. Una altura guardada o elegida al
redimensionar funciona como mínimo. El visor comparte el alcance en
profundidad de la cámara principal para que el suelo quede visible.

La prueba revisa el marco hasta la segunda fila, los diez botones y la
ausencia tanto del antiguo azul como del fondo negro en la zona interior
de Cunfingway. También se comprobó el plegado, la edición del nombre,
el cambio de tamaño y el seguimiento. El diseño conserva la barra inferior
propia del port.

En la otra punta del viaje, el andén de Beham está junto al borde del
mapa. Fuera del terreno, el visor debe tener el mismo fondo negro que la
vista principal. La prueba de la cámara verifica el color y el alcance en
profundidad. En este recorrido de Kale el tren empieza a descargar en
(135, 1) en el paso 2.997 y la carga baja de 330 a 286 unidades. En la
captura del paso 3.001, el rótulo «Descargando» y los diez botones quedan
dentro del marco. Desaparecen los 470 píxeles de fondo azul que se veían en
la esquina superior izquierda del visor.

Con OpenTTD 16.0 instrumentado mediante los parches de reloj e interfaz en
`patches/openttd-16.0-clock`, ejecutar en una pantalla virtual independiente.

```sh
xvfb-run -a -s "-screen 0 640x480x24 -noreset -nolisten tcp" \
  python3 scripts/compare_kale_junction_16.py --native "$OTTD" --client "$CLIENT" --out "$OUT"
cargo test --profile ci --locked -p openttdrs-core --test kale_train_orientation -- --ignored
```
