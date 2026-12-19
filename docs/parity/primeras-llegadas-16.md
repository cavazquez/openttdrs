# Diario de primeras llegadas de OpenTTD 16.0

## Qué lo activa

La primera vez que un vehículo presta servicio en una estación, el juego marca
el tipo de transporte en `Station::had_vehicle_of_type`. El tren lo hace al
empezar la carga, aunque no haya mercancía. No se vuelve a anunciar por vagón,
por cambio de compañía o por recargar el SAV. Los puntos de paso quedan fuera.
Los tranvías de pasajeros comparten la marca del autobús y los de carga la del
camión. Barcos y aeronaves tienen su propia marca.

La preferencia local de primeras llegadas propias empieza en «Completo».
La de otras compañías empieza en «Resumen». El historial, la barra inferior y
el diario usan la estación y la fecha de la noticia. La referencia del diario
apunta al vehículo, como en
[`AddVehicleNewsItem`](https://github.com/OpenTTD/OpenTTD/blob/c86acf0b05839aa7b973bef5f8591a60caa8a13a/src/news_func.h#L32-L35).

## Apariencia e interacción

La ventana sigue el diseño
[`NewsStyle::Thin`](https://github.com/OpenTTD/OpenTTD/blob/c86acf0b05839aa7b973bef5f8591a60caa8a13a/src/news_gui.cpp#L230-L262).
A escala normal mide 430 píxeles de ancho y ofrece una vista de 426 × 70.
El titular se ajusta al nombre de la estación y puede crecer en altura.
Las tipografías OpenTTD-Serif y OpenTTD-Small se regeneran con
`python3 scripts/news_font_16.py` a partir de los TTF de la referencia 16.0.
Las máscaras incluyen el alfabeto latino de los dos idiomas del cliente.
Los caracteres fuera de Latin-1 usan un signo de interrogación.

El periódico sube desde abajo con el sonido de aplausos de OpenSFX. La
imagen sigue la posición del vehículo con una cámara independiente del
zoom del mapa. Antes del año de color (2000 por defecto) se ve en gris.
Desde ese año se atenúa en color. El titular centra el mapa en el vehículo,
la imagen deja la cámara principal donde estaba, y tanto la X como Espacio
cierran el diario. El temporizador de 16,65 s incluye la entrada.

## Cómo repetir la comparación

Usar OpenTTD 16.0 con [el parche del reloj](../../patches/openttd-16.0-clock/clock.patch),
OpenGFX 8.0 y las traducciones inglesa y española. El cliente usa Vulkan.
El comparador necesita Xvfb con XTest, NumPy y Pillow.

```bash
cargo test -p openttdrs-core --test first_arrival_news
cargo test -p openttdrs-core --lib news::arrival
cargo test -p openttdrs-client --bin openttdrs-client statusbar
cargo build --release -p openttdrs-client
xvfb-run -a -s "-screen 0 640x480x24 -noreset -nolisten tcp" \
  python3 scripts/compare_arrival_news.py --native /ruta/a/openttd \
  --client target/release/openttdrs-client --screens /tmp/sonwood
```

## Evidencia y límites

En `train_consist_2wagon_pbs_15_3.sav`, el tren 2 presta servicio en Sonwood
Oeste en el paso 136 del port, el 17 de febrero de 1950. Se comprueba el
paso anterior, la referencia al tren y la estación, la unicidad del evento y
la conservación de la marca tras volver a cargar.

En 640 × 480 a 30 Hz con Xvfb se contrastó la ventana ya desplegada con
la misma partida en ambos programas. La prueba separa el área fija del
contenido animado y falla ante cualquier diferencia en la primera.

| Idioma | Píxeles fijos distintos | Zooms del mapa | Cierre |
| --- | --- | --- | --- |
| Inglés | 0 de 26.940 | 6 de 6 | X |
| Español | 0 de 26.940 | 6 de 6 | Espacio |

El borde inferior se apoya en la barra de estado. La del port mide 34 píxeles
y la del original 12, por lo que los orígenes verticales en esta escena son
314 y 336. Para el recuento se alinean las ventanas por su borde superior.
La prueba de la imagen animada exige movimiento, contraste, escala de grises
y vapor visible cerca de la locomotora. Se comprobó el clic en el titular y
el clic dentro de la vista. Al terminar la espera también se comprobó el
cierre automático en una ejecución separada.

La vista de 29.820 píxeles depende de la simulación y del dibujado de cada
motor. En un diagnóstico adicional se muestreó la ventana raíz cada 4 ms
y se guardó la última imagen observada por contador de tick entre 4870 y
5069. Hubo 116 contadores comunes a las cuatro sesiones. Al seguir el
píxel físico del tren en lugar de interpolar el centro, la mediana de
diferencias frente a 16.0 pasó de 21.824 a 1.268,5 píxeles. En 14 de los
116 pares aún se superaron los 10.000. La captura y la lectura del contador
son asíncronas, así que estos totales incluyen desfases de presentación.
El humo, el cartel de la estación y la posición de los vagones pueden
diferir. El recuento estático excluye esa vista. Las pruebas
gráficas se hicieron sin dispositivo de audio, en un mapa de 64 × 64 y con
el tren indicado. Las otras categorías se comprobaron en la lógica de
eventos. El mapa grande tiene una prueba específica para conservar los
bloques cercanos al vehículo sin cargar las teselas entre ambas cámaras.
