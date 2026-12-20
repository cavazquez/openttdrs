# Changelog

Los cambios relevantes de cada release se documentan aquí. El formato sigue
[Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y las versiones usan
[SemVer](https://semver.org/lang/es/).

## [Unreleased]

## [0.2.0] - 2026-12-20

### Distribución

- Versión de prueba en GitHub para Linux x86_64, Windows x86_64 y macOS
  arm64 con cliente, servidor dedicado, recursos libres y sumas SHA-256.
- Snap estricto para Linux amd64 en `latest/beta` y `latest/edge`. El
  cliente, el servidor y la receta de Snapcraft comparten la versión 0.2.0.

### Añadido

- Diario de primera llegada con vista en vivo y creación de subcarpetas
  desde la ventana de partidas.
- Comprobaciones de posición de los vagones y la cerca de la costa de Kale
  en los seis zooms, independientes de la tolerancia global de píxeles.

### Corregido

- Alineación de las rampas de puentes viales al alejar la cámara, dibujo de
  los rieles al cambiar la reserva y paso del último vagón por el desvío.
- Marco de la ventana del tren y fondo del visor junto al borde del mapa.
  La [prueba de Kale](docs/parity/kale-junction-16.md) documenta la diferencia
  temporal que persiste en la salida del tren 138.
- Orientación y posición de los vagones en diagonal, selección del modelo
  según la carga y orden de dibujo de vías y terreno.
- Desplazamiento con flechas, zoom sobre laderas, posición de las ventanas
  al soltarlas y respuesta a la pausa en partidas grandes.
- Inversión de trenes, búsqueda de andenes, giro de barcos, alcance de
  aeronaves e importación de colores, etiquetas y destinos de partidas SAV.
- Repertorios completos de OpenSFX y OpenMSX. El empaquetado comprueba que
  estén presentes.

Los [casos verificados frente a OpenTTD 16.0](docs/PARIDAD.md#paridad-con-openttd-160)
describen el alcance de estas mejoras.

## [0.1.0-alpha.6] - 2026-10-11

### Compatibilidad

- El cliente migra a Bevy 0.20.0; se adaptan picking de UI, tiempo virtual,
  extracción de sprites y shader WESL del vidrio. Los paquetes incluyen el
  shader nuevo. Criterio visual y evidencia en `docs/parity/bevy-020-migration.md`.

### Corregido

- Las formaciones esperan a que la locomotora complete la parada antes de
  transferir carga; conservan el destino durante el último tramo subtesela.
- Los vagones usan la estación de la locomotora al descargar y recuperan el
  propietario de sus reservas pendientes al importar una partida SAV.
- Saltar una orden durante la carga devuelve las reservas de toda la formación.
- Los trenes bloqueados por PBS reintentan la reserva completa al vencer la
  espera, aunque la siguiente tesela ya estuviera reservada.
- Los buses y camiones importados de Kale seleccionan las paradas físicas de
  estaciones compuestas y conservan carga, descarga, servicio en depósito y
  continuidad al guardar y cargar durante el viaje.
- Las cabeceras de los puentes usan la altura de dibujo nativa; el suelo de
  sus fundaciones ya no tapa la conexión ferroviaria. Se corrige también el
  redondeo de segmentos en capturas a distintos zooms.
- Los 90 sprites base de cimientos se incluyen en el binario. La geometría
  deja de depender de GRFs descargados en el checkout o del directorio desde
  el que se inicia el cliente; los reemplazos NewGRF explícitos se aplican después.

### Herramientas de comprobación

- Copia reproducible del tren 2902 de Kale con sus órdenes, vías y señales;
  confirma llegada, transferencia y regreso. Alcance y comandos en
  `docs/parity/kale-train-follow.md`.
- Recorridos completos del bus 1888 y del camión 314, en fixtures separadas de
  Kale, con comprobación de carga, descarga, depósito y continuación JSON;
  evidencia en `docs/parity/kale-bus-follow.md` y `docs/parity/kale-truck-follow.md`.
- Dos escenas de puentes verificadas en los seis zooms con menos de 1.000
  píxeles que empeoren por imagen respecto del cliente anterior; comprobación
  nativa de altura de 428 cabeceras y 647 segmentos del mapa. Se conserva la
  distinción entre mejoras incrementales y paridad global en
  `docs/parity/kale-bridge-connections.md`.

## [0.1.0-alpha.5] - 2026-10-02

### Mejorado

- Se reutilizan rutas de carretera y agua mientras su topología y destino
  permanezcan vigentes; cambiar una reserva ferroviaria ya no las invalida.
- CargoDist resuelve trabajos en workers y publica sus resultados en las fechas
  previstas. Los saves JSON conservan los flows y trabajos pendientes.
- Las flotas grandes reutilizan índices de vehículos, ocupación, depósitos y
  huellas de estaciones. El renderer conserva sprites y proxies sin cambios,
  y evita preparar el HUD técnico cuando está oculto.
- El perfil de desarrollo usa tablas de líneas para reducir símbolos y costo
  de recompilación, conservando archivo y línea en los backtraces.

### Corregido

- Trenes y vehículos de carretera conservan las distancias por píxel, fracciones
  de movimiento y giros estacionarios de los casos nativos verificados.
- Las formaciones respetan piezas ferroviarias cortas y mantienen distintas
  las sucesivas visitas a un mismo tramo del recorrido.
- Carga, descarga, espera de carga completa y horarios mantienen quietos los
  vehículos físicos. La salida sin transferencia resuelve la siguiente ruta.
- Se corrigen el orden de sprites de igual profundidad, detalles viales al
  cambiar zoom y cadencias de animación de edificios y aeropuertos vanilla.
- Los efectos de humo y chispas conservan los sprites, paleta y decisiones RNG
  nativos verificados, incluso cuando el pool de efectos está lleno.
- El benchmark de terminales prepara el índice del mapa clonado antes de medir
  ticks estables, sin confundir la nueva identidad del mapa con un reescaneo
  durante la simulación.

### Compatibilidad y alcance

- El protocolo propio de red es v6; cliente y servidor deben usar esta alpha.
- Se mejora el rendimiento de flotas grandes, pero no se garantizan 30 FPS en
  todas las partidas. La paridad con OpenTTD continúa parcial.

## [0.1.0-alpha.4] - 2026-09-26

### Mejorado

- La cámara no roba el mouse de ventanas y controles; el clic derecho se
  distingue del paneo, y los arrastres de construcción confirman el extremo
  actual o se cancelan al perder foco.
- Las obras comprueban fondos antes de mutar el mapa y muestran rechazos,
  causa y costo real cuando una construcción por arrastre queda parcial.
- El fondo del menú muestra una partida isométrica animada. Aviones y barcos
  conservan poses coherentes al rotar y cruzar subteselas.

### Corregido

- El arranque de capturas que cargan un JSON ya no intenta abandonar el menú
  desde dos automatismos a la vez ni encola despawns duplicados.
- El primer clic en el mapa después de usar la barra de herramientas ya no se
  pierde.

### CI

- El job de GitHub Actions que valida scripts Python reutiliza su caché.

## [0.1.0-alpha.3] - 2026-09-20

### Agregado

- La semilla de una partida nueva se muestra y se puede editar o regenerar
  desde el mismo menú.

### Mejorado

- El formulario de Nueva partida aprovecha pantallas amplias con dos columnas
  y conserva un diseño de una columna con scroll como respaldo para ventanas
  angostas.

### Corregido

- Cada partida nueva automática recibe una semilla concreta distinta y crear
  otra partida no hace retroceder el tick de una sesión ya iniciada.
- El Snap materializa los PNG OpenGFX derivados durante el build; al iniciar
  no intenta escribir dentro del mount de sólo lectura `$SNAP`.
- Se agregó un smoke del artefacto Snap con raíz de assets read-only y perfil
  de usuario efímero.

## [0.1.0-alpha.1] - 2026-07-25

### Agregado

- Primera distribución alpha para Linux x86_64, Windows x86_64 y macOS arm64.
- Cliente Bevy jugable, servidor dedicado lockstep y simulación headless.
- Importación parcial de saves OpenTTD, saves JSON propios y export `.sav` parcial.
- CI con rustfmt, Clippy, rustdoc, 1.900+ tests, cobertura, auditoría de dependencias,
  fuzzing semanal y checks en Windows/macOS.

### Mejorado

- CargoDist agrupa las entregas y ejecuta Demand + MCF una vez por tick.
- Las señales ferroviarias usan un índice persistente y actualizaciones acotadas.
- La raíz de assets se resuelve junto al ejecutable en paquetes descargables.

### Limitaciones conocidas

- Es una alpha: NewGRF, barcos, aeronaves, multiplayer y paridad visual siguen parciales.
- Los paquetes no están firmados ni notarizados.
- La compatibilidad completa de ida y vuelta con `.sav` de OpenTTD no está garantizada.

[Unreleased]: https://github.com/cavazquez/openttdrs/compare/bcd5c911...HEAD
[0.2.0]: https://snapcraft.io/openttdrs
[0.1.0-alpha.6]: https://github.com/cavazquez/openttdrs/releases/tag/v0.1.0-alpha.6
[0.1.0-alpha.5]: https://github.com/cavazquez/openttdrs/releases/tag/v0.1.0-alpha.5
[0.1.0-alpha.4]: https://github.com/cavazquez/openttdrs/releases/tag/v0.1.0-alpha.4
[0.1.0-alpha.3]: https://github.com/cavazquez/openttdrs/releases/tag/v0.1.0-alpha.3
[0.1.0-alpha.1]: https://github.com/cavazquez/openttdrs/releases/tag/v0.1.0-alpha.1
