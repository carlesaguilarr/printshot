# Printshot

Aplicación ligera de capturas de pantalla para Windows escrita en Rust, inspirada en **Snipaste**, con herramientas de anotación para documentación técnica.

## Características

- **Captura global con `F1`**: congela toda la pantalla virtual (multi-monitor y soporte Per-Monitor DPI v2).
- **Auto-snapping de ventanas y sub-ventanas**: al mover el cursor sobre la pantalla se detectan automáticamente las ventanas y controles hijos (`HWND`) bajo el puntero.
  - Rueda del ratón hacia arriba/abajo para subir o bajar en la jerarquía (monitor → ventana → sub-controles).
  - Clic izquierdo para seleccionar el área detectada, o clic y arrastrar para dibujar un rectángulo libre.
- **Anotaciones para documentación técnica** (barra flotante al seleccionar):
  - **Rectángulo (`1`)** y **Elipse (`2`)**: contornos suaves anti-aliased (`Shift` fuerza cuadrado / círculo).
  - **Flecha (`3`)** y **Línea (`4`)**: flecha estilizada y líneas (`Shift` ajusta el ángulo en múltiplos de 45°).
  - **Lápiz (`5`)**: dibujo a mano alzada.
  - **Resaltador (`6`)**: marcador semitransparente para destacar texto o UI (`Shift` traza línea recta).
  - **Números secuenciales (`7`)**: insignias numeradas (`1`, `2`, `3`...). Un clic coloca el círculo numerado; clic y arrastrar añade una flecha desde el número hasta el elemento señalado.
  - **Texto (`8`)**: edición directa sobre la captura (`Shift + Enter` para salto de línea, `Enter` para confirmar).
  - **Pixelar / Mosaico (`9`)**: censura rectangular por bloques para ocultar claves, correos o IPs.
  - **Estilos e historial**: 3 tamaños (S/M/L, ajustables también con la rueda del ratón), paleta de 7 colores de alto contraste y **Deshacer (`Ctrl + Z`) / Rehacer (`Ctrl + Y`)**.
- **Edición rápida de la selección**:
  - Redimensionar con los 8 tiradores (esquinas y bordes) o mover arrastrando desde el interior cuando no hay herramienta de dibujo activa (`V` o `0`).
  - Indicador de dimensiones (`W × H`) y **lupa** en tiempo real junto al cursor (15×15 píxeles ×8, coordenadas de pantalla y color `#RRGGBB`).
  - Pulsar `C` (sin `Ctrl`) en modo hover copia el color hexadecimal `#RRGGBB` al portapapeles.
- **Pegar en pantalla como imagen flotante (`F3`)**:
  - Durante la captura (`F3`): fija inmediatamente la selección actual (con sus anotaciones horneadas) en su posición exacta sobre la pantalla.
  - Fuera de la captura (`F3`): fija la imagen actual del portapapeles (o la última captura realizada) en la posición del cursor.
  - Admite múltiples imágenes flotantes simultáneas, siempre visibles encima de otras ventanas, sin entrada en la barra de tareas.
- **Bandeja del sistema e inicio automático**: icono en el área de notificación con menú en español, opción **Iniciar con Windows** integrada y ejecución silenciosa en segundo plano sin ventana de consola.

## Instalación y arranque automático con Windows

No necesitas ejecutar `cargo run --release` cada vez. En modo release `printshot.exe` se ejecuta en segundo plano sin ventana de consola y permanece disponible en la bandeja del sistema.

### Opción 1: Instalador de Windows (recomendado)

Descarga **`Printshot-Setup-vX.Y.Z.exe`** desde [GitHub Releases](https://github.com/carlesaguilarr/printshot/releases/latest) y ejecútalo:
- Asistente en español sin necesidad de permisos de administrador (instalación por usuario).
- Opción marcada para **iniciar Printshot automáticamente con Windows**.
- Crea acceso directo en el Menú Inicio y desinstalador en *Configuración → Aplicaciones*.
- Inicia Printshot automáticamente en segundo plano al terminar.

### Opción 2: Script rápido desde código fuente o ZIP portable (`install.ps1`)

Desde PowerShell (en la carpeta del repositorio o tras descomprimir el `.zip` de la release):

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

Esto compila (si estás en el código fuente), copia el binario a `%LOCALAPPDATA%\Printshot\printshot.exe`, crea el acceso directo en el Menú Inicio, activa el arranque automático (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`) e inicia **Printshot** en segundo plano. Para desinstalar: `.\install.ps1 -Uninstall`.

### Opción 3: Activar/desactivar desde la bandeja del sistema

Haz clic derecho sobre el icono de **Printshot** en la bandeja del sistema y marca o desmarca **Iniciar con Windows**.

## Atajos de teclado

### En modo captura (`F1`)
| Atajo / Acción | Función |
|---|---|
| `F1` | Iniciar captura |
| Mover cursor | Auto-snap a ventana / sub-ventana bajo el cursor |
| Rueda del ratón (en hover) | Cambiar nivel de snap (arriba = padre, abajo = hijo) |
| Clic izquierdo / Arrastrar | Seleccionar área resaltada o dibujar rectángulo libre |
| `1` – `9` | Activar/desactivar herramienta (Rectángulo, Elipse, Flecha, Línea, Lápiz, Resaltador, Número, Texto, Pixelar) |
| `V` / `0` | Volver al modo selección (ajustar bordes / mover región) |
| `Shift` al dibujar | Forzar cuadrado/círculo, ángulo 45° o resaltado recto |
| Rueda del ratón (con herramienta) | Cambiar tamaño de trazo / insignia / texto / mosaico (S / M / L) |
| `Ctrl + Z` / `Ctrl + Y` | Deshacer / Rehacer anotación |
| Arrastrar interior / bordes (`V`) | Mover / redimensionar selección con 8 tiradores |
| Flechas (`← ↑ → ↓`) (`V`) | Mover la selección 1 px |
| `Ctrl + C` / `Enter` / Doble clic (`V`) | Copiar al portapapeles (con anotaciones) y cerrar |
| `Ctrl + S` | Guardar PNG (con anotaciones) y cerrar |
| `F3` | Fijar la selección actual (con anotaciones) en pantalla |
| `C` (en hover) | Copiar color `#RRGGBB` bajo el cursor |
| Clic derecho | Cancelar trazo → desactivar herramienta → deshacer → quitar selección → salir |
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

## Descarga

Puedes descargar el ejecutable compilado para Windows (`x86_64`) desde la última versión en [GitHub Releases](https://github.com/carlesaguilarr/printshot/releases/latest).

## Compilación y ejecución

Requisitos: Rust (`cargo` / `rustc`) en Windows.

```powershell
# Compilar y ejecutar en modo release
cargo run --release
```

El ejecutable compilado queda en `target\release\printshot.exe`.

## Limitaciones conocidas

- La detección automática de secciones se basa en la jerarquía de ventanas nativas de Windows (`HWND` / DWM). Las aplicaciones que dibujan su interfaz sin controles hijos nativos (como navegadores Chromium/Electron, WPF o UWP) solo permiten hacer snap a la ventana completa.
- No incluye por ahora ventana de configuración gráfica para personalizar los atajos globales (`F1`/`F3`).
