# openttdrs 0.2.0

**20 de diciembre de 2026** · [Snap Store](https://snapcraft.io/openttdrs),
canal de pruebas `latest/edge` para Linux amd64. El paquete incluye el cliente
gráfico, el servidor dedicado experimental y los recursos libres del juego.

## Novedades

- Los vagones de Kale siguen la orientación de la vía y conservan el modelo y
  la carga de cada unidad. La comparación de la costa comprueba por separado
  la posición de los vagones y de la cerca en los seis niveles de zoom.
- El diario de primera llegada muestra el vehículo en movimiento. Las ventanas
  conservan la última posición del puntero al soltarlas.
- Se ajustaron el desplazamiento con las flechas, el zoom sobre pendientes,
  la pausa y la búsqueda de andenes en partidas grandes.
- La ventana de partidas permite crear y abrir subcarpetas. Se corrigió la
  lectura de colores, etiquetas y destinos de algunas partidas de OpenTTD.
- El paquete conserva OpenGFX 8.0 e incluye los 73 sonidos de OpenSFX 1.0.3
  y las 31 pistas de OpenMSX 0.4.2.

## Instalación y actualización

Si ya tenés el Snap, actualizalo con este comando.

~~~bash
sudo snap refresh openttdrs --channel=latest/edge
~~~

Para una instalación nueva, usá el siguiente comando.

~~~bash
sudo snap install openttdrs --channel=latest/edge
~~~

Iniciá el juego con `openttdrs`. Las partidas JSON se guardan por defecto en
`~/snap/openttdrs/common/save/`. El servidor se inicia con `openttdrs.dedicated`.
Para jugar en red, usá la misma versión del cliente y del servidor (protocolo v6).

## Alcance

Este canal sigue siendo de pruebas. La compatibilidad con NewGRF, multijugador
y partidas `.sav` es parcial. El rendimiento puede variar en partidas grandes.
El [registro de paridad](https://github.com/cavazquez/openttdrs/blob/bcd5c9116376b89f4ad31a6ad1ac9c6adabc3584/docs/PARIDAD.md#paridad-con-openttd-160) detalla los
casos comprobados frente a OpenTTD 16.0 y sus límites.

Las descargas multiplataforma de [GitHub Releases](https://github.com/cavazquez/openttdrs/releases/tag/v0.1.0-alpha.6)
corresponden a `0.1.0-alpha.6`. Consultá las [atribuciones de recursos](THIRD_PARTY_ASSETS.md)
y la [licencia](LICENSE).
