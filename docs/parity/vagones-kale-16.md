# Dirección de los vagones en Kale

En la curva de (58, 6) del tren 138, la posición venía de la pieza de vía
ocupada por el vagón y la imagen usaba la dirección por la que había entrado.
En una sucesión de piezas cortas se alternaban dos imágenes oblicuas, incluso
en un tramo que se ve vertical u horizontal en pantalla.

## Cómo comprobarlo

Abrir la [partida original de Kale](kale-train-follow.md) en pausa. Centrar
en (175, 125) y seguir los vagones hasta la curva junto a los dos puentes
rojos. En (181, 30) se ve la otra orientación en la costa. En (139, 110)
un tren cruza por arriba de otras vías. Se comprobaron ambas alineaciones a
0,125×, 0,25×, 0,5×, 1×, 2×, 4× y 8×, y el puente a 0,5× y 1×.

La [prueba de integración](../../crates/openttdrs-core/tests/kale_train_orientation.rs)
lee dos veces el SAV externo. Conserva los registros `VEHS` de OpenTTD como
referencia y proyecta las unidades en una partida importada con los catálogos
locales. Para ejecutarla desde la raíz con `save/Kale_TitleGame.sav` presente

```sh
cargo test --profile ci -p openttdrs-core --test kale_train_orientation -- --ignored
```

| Control al abrir la partida | Casos | Direcciones incorrectas | Casillas incorrectas |
| --- | ---: | ---: | ---: |
| Cabeceras | 151 | 0 | 0 |
| Resto de la formación | 1.543 | 0 | 0 |
| De esas unidades, sobre puentes | 62 | 0 | 0 |
| De esas unidades, en túnel | 7 | 0 | 0 |

Antes de la corrección, 158 de las 1.543 unidades detrás de las cabeceras
usaban otra dirección. Se compara la dirección completa, incluidos los dos
sentidos de cada eje. La casilla física sale de las coordenadas absolutas
divididas por 16. En un puente la casilla lógica puede seguir siendo la rampa.

## Qué cambia en movimiento

La posición y la imagen consultan el mismo tramo, sentido de entrada y avance
de cada unidad. Se usa el historial de la formación y la máscara de vía
guardada para resolver la cola en desvíos. La distancia entre las bocas de
un puente o túnel cuenta para la separación entre vagones. La ocupación
ferroviaria sigue asociada a la boca mientras el tren atraviesa el tramo.

Se muestrea la formación 2902 en 501 instantes, al comienzo de cada paso y
con interpolación de 0,75. El control exige atravesar efectivamente la curva
y mirar al sur en la pieza correspondiente. Las pruebas unitarias cubren las
seis piezas en ambos sentidos, el reflejo de la imagen, el cruce a distinto
nivel y la relectura del último vagón guardado en una curva.

El SAV sólo da una referencia externa del instante inicial. Después se
comprueba la geometría de la vía. Estas pruebas no miden diferencias de cada
píxel, tiempos de servicio ni sincronía con una segunda simulación en marcha.

## Costa junto a la torre

En (181, 30) hay dos fallos independientes. La reserva de vía en la pendiente
usaba unidades de cuarto de píxel como si fueran píxeles enteros. También
heredaba el centro de la imagen del suelo. La pieza 1008 aparecía 28 píxeles
demasiado arriba a escala normal. El ensayo
`coastal_reservation_stays_on_the_raised_track_in_kale` exige que exista y
que su punto de apoyo esté sobre la vía. La prueba de agua detecta también
una segunda copia fuera de lugar.

En el tren 1690, las tolvas 1697 a 1707 avanzan hacia el oeste en una recta
horizontal. En la partida en pausa se usan las coordenadas enteras de
`VEHS`. Con la simulación en marcha se conserva la interpolación. En los
diez pares sucesivos hay 32 píxeles de distancia y cero de desnivel. En las
1.694 unidades se comprueban también orientación, casilla y altura. Antes
fallaba la altura de 45 unidades sobre vías y 77 en estaciones.

En el cliente, la cara visible de la tolva usa el tipo 35 de la partida y
la carga de la unidad. Las imágenes 2773–2776 y 2797–2800 corresponden a la
tolva vacía y cargada. La elección de la imagen conserva el catálogo de la
simulación y da prioridad a las vistas propias de NewGRF. El control cubre
los modelos de ferrocarril convencional 27, 28, 29, 32 y 35. Otros modelos
importados todavía pueden usar la vista genérica.

La traza de OpenTTD 16.0 para la unidad 1699 da (2909, 474, 8) y el dibujo
2799. Con origen de caja (−1, −1), desplazamiento (0, 0) y origen gráfico
(−16, −8), su esquina superior izquierda queda en (266, 213) dentro de una
vista de 640 × 480. El orden de dibujo de los vehículos empieza después del
barrido de terreno completo. Intercalarlos por casilla permitía que la vía
contigua tapara el borde inferior de la tolva.

### Comprobación por objeto

La [prueba de la costa](../../scripts/compare_kale_coast.py) genera una copia
temporal del SAV para mover sólo la cámara de OpenTTD. Comprueba que no
avanzó el reloj y que la cámara está centrada en el mismo punto. El cliente
usa `OPENTTDRS_MAP_SHOT_CLEAN=vehicles` para conservar la flota sin taparla con
el menú ni con el minimapa. Requiere el binario 16.0 con
[`clock.patch`](../../patches/openttd-16.0-clock/clock.patch), NumPy, Pillow,
Xvfb y los mismos requisitos de las [pruebas de respuesta](jugabilidad-16.md).

```sh
xvfb-run -a -s "-screen 0 640x480x24 -noreset -nolisten tcp" \
  python3 scripts/compare_kale_coast.py --native "$NATIVE" \
  --client "$CLIENT" --out artifacts/kale-coast
python3 scripts/compare_kale_coast.py --existing --out artifacts/kale-coast
```

Cada recuadro compara coordenadas absolutas del lateral azul de la tolva
contra OpenTTD. En el agua se prohíben los cuatro colores de la reserva de
vía. El resultado de cada región se conserva en `coast.json`. Un recuadro
vacío en la referencia para un vagón esperado invalida el ensayo. Un solo
píxel de máscara fuera de lugar lo hace fallar, aun si el error ya existía en
la versión de partida. El perfil `objects.json` se puede pasar al
[comparador general](bevy-020-migration.md#reproducción) para esta misma cámara.

La prueba usa el modo `8bpp-simple` de OpenTTD y el muestreo correspondiente
del cliente para capturas. El control se limita a las máscaras indicadas.
Otras diferencias, como el color de una rueda, un vehículo de carretera,
los rótulos o el muestreo durante el zoom continuo, quedan fuera de esta
medición. En el nivel más alejado la reserva puede desaparecer al reducirse.
La comprobación geométrica en coordenadas del mundo sigue activa.

### Evidencia de la costa

En la [traza por objeto](traces/kale-coast-16.json.xz) se cumplen las 26
comprobaciones. Los tres acercamientos que conservan todos los postes
también exigen la máscara de la cerca inferior. El suelo de una vía sin
cimiento, la reserva y la base plana de una industria preceden al orden de
los edificios. De lo contrario el suelo podía tapar la cerca o el edificio
al cambiar el orden de los trenes. Un cimiento sigue llevando su suelo como
hijo. La prueba de la ventana del tren 2902 conserva el clic en (314, 239).
La zona de selección sigue el dibujo, incluidos los dos píxeles adicionales
a la derecha y debajo del borde inclusivo de OpenTTD.

La [comparación de pantalla completa](traces/kale-costa-pantalla-16.json.xz)
usa los 640 × 480 píxeles con la interfaz visible en ambos clientes del port.
Parte de la captura con la reserva de vía ya corregida y los vagones todavía
bajos. La referencia es OpenTTD 16.0, en la misma cámara. Se contabilizan
los aumentos del error absoluto RGBA por separado y se exige menos de 1.000
en cada cuadro. La prueba de objetos usa una segunda toma sin ventanas del
port para que la interfaz no tape la escena.

| Escala | Mejoran | Empeoran | Bloques 4 × 4 modificados | Píxeles del lateral 1699 |
| ---: | ---: | ---: | ---: | ---: |
| 0,25 | 16.112 | 0 | 1.007 | 3.120 |
| 0,5 | 8.923 | 0 | 697 | 780 |
| 1 | 3.676 | 152 | 392 | 195 |
| 2 | 1.276 | 410 | 359 | 52 |
| 4 | 1.109 | 370 | 371 | 18 |
| 8 | 330 | 203 | 217 | 6 |

El resultado de presupuesto y el de posición son independientes. La traza
mantiene también el criterio más estricto de conservar cada acierto previo,
que falla en las cuatro últimas escalas. Los recuentos de esta cámara miden
el cambio respecto del port anterior. Persisten diferencias frente al
original, entre ellas el aspecto de los vehículos viales y de la interfaz.
