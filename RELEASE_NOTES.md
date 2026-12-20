# openttdrs 0.2.0

**Versión de prueba · 20 de diciembre de 2026**

Los paquetes incluyen el juego, el servidor dedicado experimental y los
recursos libres. Para jugar en red, usá la misma versión del cliente y del
servidor (protocolo v6).

## Novedades

- Se corrigió la posición de las rampas de los puentes de carretera al alejar
  la cámara. En Kale se verificaron 139 rampas a la escala más lejana.
- Al salir de Cunfingway, el desvío permanece visible al paso del tren 138.
  El último vagón conserva el recorrido de la locomotora. El oscurecimiento
  de la vía indica la reserva del tren, como en OpenTTD.
- La ventana del tren vuelve a enmarcar la formación, el estado y los botones.
  Se corrigió también el fondo del visor cerca del borde del mapa.
- Los vagones siguen la orientación de la vía y conservan el modelo y la
  carga de cada unidad. En la costa de Kale se comprueban por separado los
  vagones y la cerca en los seis niveles de zoom.
- El diario de primera llegada muestra el vehículo en movimiento. Las ventanas
  conservan la última posición del puntero al soltarlas.
- Se ajustaron el desplazamiento con las flechas, el zoom sobre pendientes,
  la pausa y la búsqueda de andenes en partidas grandes.
- La ventana de partidas permite crear y abrir subcarpetas. Se corrigió la
  lectura de colores, etiquetas y destinos de algunas partidas de OpenTTD.
- El paquete conserva OpenGFX 8.0 e incluye los 73 sonidos de OpenSFX 1.0.3
  y las 31 pistas de OpenMSX 0.4.2.

## Paquetes de escritorio

Descargá en [GitHub Releases](https://github.com/cavazquez/openttdrs/releases/tag/v0.2.0)
el archivo de tu plataforma y verificá su suma con el archivo `.sha256` adjunto.

| Plataforma | Archivo |
| --- | --- |
| Linux x86_64 | `openttdrs-0.2.0-linux-x86_64.tar.gz` |
| Windows x86_64 | `openttdrs-0.2.0-windows-x86_64.zip` |
| macOS con Apple Silicon | `openttdrs-0.2.0-macos-arm64.tar.gz` |

Extraé la carpeta completa. Desde ella, ejecutá `./openttdrs-client` en
Linux o macOS, o abrí `openttdrs-client.exe` en Windows. Para alojar una
partida, usá `openttdrs-dedicated` o `openttdrs-dedicated.exe`.

## Snap para Linux amd64

En [Snap Store](https://snapcraft.io/openttdrs) los canales de prueba son
`latest/beta` y `latest/edge`. Si ya usás uno de los dos, podés actualizar
sin cambiar de canal.

~~~bash
sudo snap refresh openttdrs
~~~

Para instalar el juego por primera vez en el canal beta, ejecutá lo siguiente.

~~~bash
sudo snap install openttdrs --channel=latest/beta
~~~

Iniciá el juego con `openttdrs`. Las partidas JSON se guardan por defecto en
`~/snap/openttdrs/common/save/`. El servidor se inicia con `openttdrs.dedicated`.

## Alcance

La compatibilidad con NewGRF, multijugador y partidas `.sav` es parcial.
El rendimiento puede variar en partidas grandes. En la
[prueba de Kale](https://github.com/cavazquez/openttdrs/blob/v0.2.0/docs/parity/kale-junction-16.md)
el tren 138 todavía libera el desvío 34 ticks antes que en OpenTTD 16.0.

Consultá los [casos verificados](https://github.com/cavazquez/openttdrs/blob/v0.2.0/docs/PARIDAD.md#paridad-con-openttd-160),
las [atribuciones de recursos](https://github.com/cavazquez/openttdrs/blob/v0.2.0/THIRD_PARTY_ASSETS.md)
y la [licencia](https://github.com/cavazquez/openttdrs/blob/v0.2.0/LICENSE).
