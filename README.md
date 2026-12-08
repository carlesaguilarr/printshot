# Printshot

Aplicación ligera de capturas de pantalla para Windows escrita en Rust, inspirada en **Snipaste**.

## Características

- **Captura global con `F1`**: congela toda la pantalla virtual (multi-monitor y soporte Per-Monitor DPI v2).
- **Auto-snapping de ventanas y sub-ventanas**: al mover el cursor sobre la pantalla se detectan automáticamente las ventanas y controles hijos (`HWND`) bajo el puntero.
  - Rueda del ratón hacia arriba/abajo para subir o bajar en la jerarquía (monitor → ventana → sub-controles).
  - Clic izquierdo para seleccionar el área detectada, o clic y arrastrar para dibujar un rectángulo libre.
- **Edición rápida de la selección**:
  - Redimensionar con los 8 tiradores (esquinas y bordes).
  - Mover arrastrando desde el interior o pixel a pixel con las flechas del teclado.
  - Indicador de dimensiones (`W × H`) y **lupa** en tiempo real junto al cursor (15×15 píxeles ×8, coordenadas de pantalla y color `#RRGGBB`).
  - Pulsar `C` (sin `Ctrl`) en modo hover copia el color hexadecimal `#RRGGBB` al portapapeles.
- **Pegar en pantalla como imagen flotante (`F3`)**:
  - Durante la captura (`F3`): fija inmediatamente la selección actual (o el área bajo el cursor) en su posición exacta sobre la pantalla.
  - Fuera de la captura (`F3`): fija la imagen actual del portapapeles (o la última captura realizada) en la posición del cursor.
  - Admite múltiples imágenes flotantes simultáneas, siempre visibles encima de otras ventanas, sin entrada en la barra de tareas.
- **Bandeja del sistema**: icono en el área de notificación con menú en español.

## Atajos de teclado

### En modo captura (`F1`)
| Atajo / Acción | Función |
|---|---|
| `F1` | Iniciar captura |
| Mover cursor | Auto-snap a ventana / sub-ventana bajo el cursor |
| Rueda del ratón | Cambiar nivel de snap (arriba = padre, abajo = hijo) |
| Clic izquierdo | Seleccionar área resaltada |
| Clic + arrastrar | Selección rectangular libre |
| Arrastrar interior / bordes | Mover / redimensionar con 8 tiradores |
| Flechas (`← ↑ → ↓`) | Mover la selección 1 px |
| `Ctrl + C` / `Enter` / Doble clic | Copiar al portapapeles y cerrar |
| `Ctrl + S` | Guardar PNG y cerrar |
| `F3` | Fijar la selección actual en pantalla |
| `C` (en hover) | Copiar color `#RRGGBB` bajo el cursor |
| Clic derecho | Quitar selección (o cancelar si no hay selección) |
| `Esc` | Cancelar captura |

### En imágenes fijadas en pantalla (`F3`)
| Atajo / Acción | Función |
|---|---|
| Arrastrar (clic izq.) | Mover imagen |
| Rueda del ratón | Zoom (10% – 1000%) centrado en el cursor |
| `Ctrl` + Rueda | Cambiar opacidad (10% – 100%) |
| `1` | Restablecer zoom al 100% |
| `+` / `-` | Aumentar / disminuir zoom |
| Flechas (`← ↑ → ↓`) | Mover 1 px (`Shift` + flechas = 10 px) |
| `Ctrl + C` | Copiar imagen al portapapeles |
| `Ctrl + S` | Guardar imagen como PNG |
| Doble clic / `Esc` | Cerrar imagen fijada |
| Clic derecho | Menú contextual (Copiar, Guardar, Zoom 100%, Cerrar, Cerrar todas) |

## Carpeta de capturas

Las capturas guardadas con `Ctrl + S` se almacenan en formato PNG en:

```text
%USERPROFILE%\Pictures\Printshot\printshot_YYYYMMDD_HHMMSS.png
```

## Compilación y ejecución

Requisitos: Rust (`cargo` / `rustc`) en Windows.

```powershell
# Compilar y ejecutar en modo release
cargo run --release
```

El ejecutable compilado queda en `target\release\printshot.exe`.

## Limitaciones conocidas

- La detección automática de secciones se basa en la jerarquía de ventanas nativas de Windows (`HWND` / DWM). Las aplicaciones que dibujan su interfaz sin controles hijos nativos (como navegadores Chromium/Electron, WPF o UWP) solo permiten hacer snap a la ventana completa.
- No incluye herramientas de anotación (flechas, texto, difuminado) ni ventana de configuración de atajos por el momento.
