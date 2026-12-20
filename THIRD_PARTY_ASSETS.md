# Assets de terceros

Los paquetes binarios de openttdrs agrupan obras independientes junto al programa.
Cada una conserva su licencia original:

| Obra | Versión / uso | Licencia y atribución | Fuente |
|------|---------------|-----------------------|--------|
| OpenGFX | 8.0; sprites procesados en `assets/opengfx/` | GPL-2.0; The OpenGFX Team y contribuidores | [OpenGFX](https://github.com/OpenTTD/OpenGFX) |
| OpenSFX | 1.0.3, 73 WAV originales extraídos del CAT | CC BY-SA 3.0; The OpenSFX Project y autores detallados por el proyecto | [OpenSFX](https://github.com/OpenTTD/OpenSFX) · [licencia](https://creativecommons.org/licenses/by-sa/3.0/) |
| OpenMSX | 0.4.2, 31 pistas MIDI renderizadas a OGG | GPL-2.0; The OpenMSX Project y compositores acreditados por el proyecto | [OpenMSX](https://github.com/OpenTTD/OpenMSX) |
| OpenTTD TrueType v0.9.2 | Máscaras de OpenTTD-Serif y OpenTTD-Small para el diario de primeras llegadas | GPL-2.0, Zephyris | [Código fuente](https://github.com/OpenTTD/OpenTTD-TTF/tree/v0.9.2) · [Extracción](scripts/news_font_16.py) |
| DejaVu Sans Mono | fuente UI sin modificar | DejaVu Fonts License | [DejaVu Fonts](https://dejavu-fonts.github.io/License.html) |

El texto GPL-2.0 completo se distribuye en `LICENSE`. El
[repositorio](https://github.com/cavazquez/openttdrs) contiene los scripts
de conversión y el código fuente de openttdrs.
Los créditos detallados y fuentes preferidas de OpenSFX/OpenMSX están enlazados
arriba; la conversión de formato no cambia autoría ni licencia.

Los 73 índices de [OpenSFX 1.0.3](https://www.openttd.org/downloads/opensfx-releases/1.0.3)
siguen el orden de `_sound_idx` de OpenTTD 16.0. Los índices 32 y 50
conservan el WAV sin muestras de la fuente. El cliente excluye las cinco
entradas que el original marca como no utilizadas. El
[extractor](scripts/extract_opensfx.py) conserva la longitud de los datos
PCM y los metadatos de cada RIFF. El archivo `hud_soft.wav` mantiene la
variante del proyecto para la interfaz.

La lista de [OpenMSX 0.4.2](https://www.openttd.org/downloads/openmsx-releases/0.4.2)
sigue el orden y los títulos de `openmsx.obm`. El
[conversor](scripts/preparar_musica_ogg.sh) usa FluidSynth con FluidR3 GM y
Vorbis estéreo a 44,1 kHz. La instrumentación puede diferir de la de una
instalación de OpenTTD que utilice otro sintetizador MIDI.

Los 90 sprites Action5 de cimientos se leen del archivo OpenGFX 8.0
`ogfxe_extra.grf` incluido dentro del binario. Sus bytes originales, créditos,
licencia y procedencia verificada se conservan en
`crates/openttdrs-core/assets/opengfx-8.0/` en la fuente de esta release.
