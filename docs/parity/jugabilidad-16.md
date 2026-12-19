# Jugabilidad y fluidez frente a OpenTTD 16.0

**Estado al 19 de diciembre de 2026** · Plan de pruebas. Las
[17 tareas abiertas](../PARIDAD.md#jugabilidad-y-fluidez) tienen criterios
individuales. Los márgenes de tiempo y posición son propuestas iniciales
para contrastar con la variación del propio OpenTTD. Queda pendiente medirlos.

La prueba que mejor representa la consulta del jugador es desplazar el mapa
por una estación de Kale con todos los vehículos en marcha. Aunque el promedio
sea de 30 FPS, pueden aparecer cuadros muy largos, un clic perdido o una
simulación que se atrasa. Cada efecto se comprueba por separado.

## Primer resultado del reloj del port

La [prueba aislada de #633](../../crates/openttdrs-client/src/simulation.rs)
ejecuta los dos sistemas que configuran el tiempo de Bevy y cuenta las
llamadas a `FixedUpdate`. Se inyectan 60 s exactos a velocidad normal,
sin dibujar ni simular el mundo. El reloj se inicializa antes de contar.

| Actualizaciones por segundo | Tiempo que acumula el reloj virtual | Pasos de simulación disponibles |
| ---: | ---: | ---: |
| 30 | 48,6 s | 1.800 |
| 60 | 60 s | 2.222 |
| 120 | 60 s | 2.222 |

Con un límite de 27 ms por actualización, a 30 Hz se pierden 11,4 s de
tiempo virtual por minuto. El diagnóstico comprueba el ritmo a 60 y 120 Hz
y permite que el caso de 30 Hz mejore. Para cerrar
[#633](https://github.com/cavazquez/openttdrs/issues/633) falta medir
las presentaciones y los ticks del juego real y comparar con el original.
La frecuencia de actualización puede diferir de la de presentación.

```sh
cargo test -p openttdrs-client --bin openttdrs-client --profile ci --locked normal_speed_fixed_steps_by_update_rate -- --nocapture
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
