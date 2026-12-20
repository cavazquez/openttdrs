# Snap 0.2.0 y las capturas de Kale

El control del 20 de diciembre de 2026 detectó el cartel `T 10 C 15` en una
captura de puentes con `OPENTTDRS_MAP_SHOT_CLEAN=1`. La actualización de
visibilidad del zoom podía volver a mostrar letreros después de ocultar la
interfaz. El perfil temporal ahora excluye los letreros desde la creación
y restaura las preferencias al terminar. El juego normal conserva los carteles.

## Prueba del cambio de captura

Se compararon dos compilaciones locales del cliente, antes (`ef3fa74b`) y
después de corregir el perfil, con OpenTTD 16.0 como referencia y sin desplazar
las imágenes. Para cada píxel, `scripts/compare_renderer_upgrade.py` suma
las diferencias absolutas de sus canales frente a la referencia. El límite
es menos de 1.000 píxeles que empeoran por escala, sin descontar mejoras.

| Escala de captura | Puentes, empeoran | Puentes, mejoran | Costa, empeoran | Costa, mejoran |
| --- | ---: | ---: | ---: | ---: |
| 0.25 | 0 | 0 | 0 | 0 |
| 0.5 | 0 | 0 | 0 | 0 |
| 1 | 0 | 0 | 0 | 0 |
| 2 | 301 | 798 | 38 | 0 |
| 4 | 103 | 815 | 17 | 16 |
| 8 | 419 | 1.797 | 113 | 203 |

- Puentes. `scripts/capture_kale_bridge_heads.py` usa `Kale_TitleGame.sav`
  en pausa, centro (204, 117), 800 × 600 y 40 cuadros de espera. Al verificar
  el paquete se usan `--launcher`, `--asset-root` y `--isolated-cwd`.
- Costa. `scripts/compare_kale_coast.py` conserva los vehículos visibles.
  Las 26 comprobaciones independientes de los vagones y la cerca pasaron
  con las máscaras de `objects.json`. El límite global no exime un fallo
  de posición de un objeto.

## Diferencia acumulada desde la revisión 6

El [seguimiento posterior al paquete](kale-junction-16.md) identifica la causa,
registra las nuevas capturas y añade controles por objeto. Las cifras que
siguen corresponden a la revisión 7 del Snap 0.2.0, anterior a ese ajuste.

En puentes, al tomar como base el Snap 0.1.0-alpha.6, empeoran 0, 0, 0, 646,
542 y 1.492 píxeles respectivamente en el cliente corregido. La última
escala supera el límite. Al repetir la toma de la revisión 6, el único
resultado que varió fue el de la escala 4, con 576 en vez de 542. Antes de
corregir la captura eran 3.257 en la escala 8. Esta comparación incluye el desarrollo desde octubre y queda
separada de la prueba del empaquetado, que compara el Snap con el cliente
compilado a partir de la misma fuente. La revisión 6 carece del modo de
captura con vehículos necesario para la prueba de la costa.
