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
