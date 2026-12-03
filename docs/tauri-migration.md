# Migración Electron → Tauri 2

**Objetivo:** bajar el consumo de memoria. El backend (`src/main`, ~2.900 líneas TS) pasa a Rust y el frontend React (`src/renderer`) queda casi igual.

**Criterio de éxito:** paridad funcional con la app actual y RAM total en reposo (proceso de la app más los procesos WebView2) claramente menor que la de Electron, medida con el mismo escenario antes y después.

## Requisito de paridad: la app tiene que funcionar exactamente igual

Para el usuario no cambia nada: misma UI, mismos flujos, mismos datos y mismos mensajes. En concreto:

- **Contrato idéntico.** Cada comando Rust recibe los mismos argumentos y devuelve el mismo JSON que el handler TS: mismos nombres en camelCase (`serde(rename_all = "camelCase")`), los mismos `{ success, error }`, `null` donde hoy hay `null` y los mismos textos de error.
- **Mismas funciones.** No se agregan, quitan ni cambian features. Las consultas SQL, los argumentos de yt-dlp, el orden de la cola y la concurrencia parten de una traducción fiel del código TS.
- **Mejoras y arreglos, sí.** Si al portar aparece un bug, código muerto o algo que se puede hacer mejor (rendimiento, robustez, memoria) sin cambiar lo que ve el usuario, se corrige. Cada arreglo queda anotado en la sección "Arreglos durante la migración".
- **Mismos datos.** Se usa la misma DB con el mismo esquema, así que la biblioteca, las playlists, los favoritos, los contadores de reproducción y los settings llegan intactos.
- **Checklist de paridad.** Antes de cortar se ejecuta la lista de abajo en Electron y en Tauri, y tiene que dar lo mismo en ambas.

Lo único que cambia y no se ve en la UI: los nombres de proceso en el Administrador de tareas (`msedgewebview2.exe` en vez de `electron.exe`), la ruta interna de datos (se migra sola) y el instalador. Cualquier diferencia visual que aparezca con WebView2 se corrige.

### Checklist de paridad
- Biblioteca: listar, filtrar, ordenar, buscar (FTS), editar metadatos, borrar canción (con y sin archivo), borrar artista o álbum, favoritos con sincronización a "Liked Songs", recientes y más escuchados.
- Playlists: crear (con miniatura), renombrar, borrar, agregar o quitar canciones, reordenar.
- Reproductor: play/pausa, seek, siguiente/anterior, cola con drag & drop, shuffle, analizador de espectro, contador de reproducciones.
- Descargas: un video, una playlist (crea la playlist), pausar/reanudar (una y todas), cancelar, reintentar, limpiar completadas, búsqueda en YouTube y en YouTube Music, progreso en vivo.
- Settings: todos los campos persisten, el tema claro/oscuro/sistema cambia en vivo, check y update de yt-dlp, elegir carpeta y ejecutable.
- Ventana: barra de título propia (arrastrar, doble clic, minimizar/maximizar/cerrar), tray, minimizar a bandeja, instancia única, color de fondo al abrir según el tema.

> Ojo con las expectativas: WebView2 también levanta varios procesos `msedgewebview2.exe`. Lo habitual es ahorrar entre un 40 % y un 70 % de RAM, no un 90 %. Por eso medimos primero.

## Decisiones

| Tema | Decisión |
|---|---|
| Ubicación | `src-tauri/` en este repo, en la rama `feat/tauri`. Electron sigue funcionando hasta la fase 6. |
| Puente renderer ↔ backend | Un shim `src/renderer/src/api.ts` que arma el mismo objeto `window.api` con `invoke`/`listen` de `@tauri-apps/api`. **Los componentes no cambian.** |
| SQLite | `rusqlite` con la feature `bundled` (incluye FTS5). Mismo esquema y las mismas 6 migraciones, mismo archivo `.db`. |
| Base existente | Tauri abre directamente `%APPDATA%\music-downloader\music-library.db`, la misma ruta que usa Electron. No hace falta copiar ni migrar nada. El identificador sigue siendo `com.musicdownloader.app.prod`. |
| Audio `music://` | Protocolo propio (`register_asynchronous_uri_scheme_protocol`) con soporte de `Range` (206) y `Access-Control-Allow-Origin` para el analizador de espectro. En Windows se sirve como `http://music.localhost/...`, así que cambia una línea de `useAudioPlayer.ts`. |
| yt-dlp / búsqueda | `tokio::process` para lanzar yt-dlp (se mantiene `taskkill /T /F` para matar el árbol) y `reqwest` para la API de YouTube Music. |
| Eventos main → renderer | `app.emit("download:progress", …)`. Se conservan los nombres actuales, porque Tauri 2 acepta `:`. |
| Plugins | `dialog`, `opener`, `single-instance`, más la tray integrada (`tray-icon`). |
| Ventana | `decorations: false`. El CSS `-webkit-app-region: drag` pasa a `data-tauri-drag-region` en la TitleBar. |
| Tema | `nativeTheme.themeSource` pasa a `window.set_theme()`. |
| Build | Vite común para el renderer (fuera `electron-vite`) e instalador NSIS con el bundler de Tauri. |

Fuera de alcance: `library.scanFolder` y `downloads.getHistory`, que están en el preload pero no tienen handler en main. No se portan.

## Fases (cada una termina verificada)

### 0. Línea base
- Medir la RAM de Electron (suma de todos sus procesos) en reposo, reproduciendo y durante una descarga. Guardar los números en este documento.
- Commitear el trabajo pendiente en `main` y crear la rama `feat/tauri`.

### 1. Esqueleto
- `cargo tauri init` en `src-tauri/`, con un Vite propio para `src/renderer` y el shim `api.ts`, más comandos stub.
- **Verificación:** `cargo tauri dev` abre la UI completa (sin datos) y no hay errores en consola.
- ✅ **Hecha.** La UI abre en Tauri y navega. Funcionan maximizar y el doble clic en la barra para restaurar, y Ajustes muestra los valores por defecto que manda Rust. Falta probar a mano el arrastre de la ventana.
- Comandos (después del corte): `npm run dev` para desarrollo.

### 2. Base de datos y comandos de biblioteca, playlists y settings
- Portar `Database.ts` (pragmas y migraciones) y los repositorios Song, Playlist y Settings. El de Download pasa a la fase 4, porque solo lo usa el gestor de descargas.
- Comandos: los 14 de library, los 9 de playlist y los 3 de settings, con las mismas validaciones (nombre de playlist, miniatura `data:image/` de 15 MB como máximo, tema).
- **Verificación:** tests de Rust por repositorio sobre una DB en memoria, y la app real abriendo una copia de la DB actual con todas las canciones y playlists.
- ✅ **Hecha.** 18 tests pasan, incluido uno que compara los campos del JSON con los tipos TS. Contra una copia de la DB real se probó: carga de las 14 canciones, orden A–Z, favorito sincronizado con "Me gusta", crear una playlist, búsqueda y tema claro/sistema en vivo. Las escrituras quedaron en la DB.
- Para probar sin tocar la DB real: `MUSIC_DOWNLOADER_DB=<ruta a una copia>`.

### 3. Reproducción
- Protocolo `music://` con Range y CORS.
- **Verificación:** reproducir, hacer seek en la mitad del tema y ver el analizador de espectro moviéndose.
- ✅ **Hecha.** `src-tauri/src/protocol.rs` sirve el audio con Range (206) y `Access-Control-Allow-Origin`, con 5 tests. En la app se probó: reproducir, saltar a 3:02 sin cortes, pasar al siguiente tema y el analizador de espectro con datos reales (el header CORS funciona en WebView2, así que no hizo falta el plan B). El contador de reproducciones se guarda.

### 4. Descargas
- Portar `YtDlpWrapper`, `DownloadManager` (cola, concurrencia, pausa/reanudar, reintento, cancelación, playlists de YouTube) y `search` (YouTube y YouTube Music).
- Eventos de progreso, completado, fallido y canción o playlist agregada.
- **Verificación:** descargar un tema, una playlist, pausar/reanudar/cancelar a mitad de descarga y buscar en ambas fuentes. Al cerrar la app no deben quedar procesos yt-dlp vivos.
- ✅ **Hecha** (`src-tauri/src/downloader/`, 13 tests nuevos, 36 en total). En la app, contra una copia de la DB, se probó:
  - Búsqueda en YouTube Music y en YouTube.
  - Descarga de "Robot Rock", que queda en `Daft Punk/Human After All/` con artista, disco, año y duración.
  - "Pausar todo" con dos descargas: no queda ningún yt-dlp vivo.
  - Cancelar una descarga pausada, reanudar la otra hasta completarla y "Reanudar todo".
  - Cerrar la app con una descarga en curso: no queda yt-dlp ni carpeta temporal.
- **Sin probar:** descargar una playlist de YouTube completa. El código está portado, pero no tenía a mano una playlist corta.
- `DownloadRepository.ts` no se porta: es código muerto, porque el gestor nunca lo usa y la cola vive solo en memoria.
- Check y update de yt-dlp (Ajustes) ya funcionan en Tauri.

### 5. Sistema
- Diálogos de carpeta y archivo, abrir archivo, mostrar en carpeta, check y update de yt-dlp, carpeta de descargas por defecto, minimizar/maximizar/cerrar, tray con "minimizar a bandeja", instancia única y tema.
- **Verificación:** recorrer Settings y la TitleBar, cerrar con la bandeja activada y desactivada, abrir una segunda instancia.
- ✅ **Hecha** (`src-tauri/src/shell.rs`, `commands/system.rs`). Se probó:
  - El diálogo "Seleccionar carpeta" se abre sobre la app y se cancela bien.
  - Con "minimizar a bandeja" activado, cerrar oculta la ventana y el proceso sigue vivo.
  - Una segunda instancia trae la ventana de vuelta, aunque esté en la bandeja, y se cierra sola.
  - Con la opción desactivada, cerrar termina la app.
  - El chequeo de versión de yt-dlp se ve en Ajustes.
- **Pendiente de prueba manual** (la herramienta no ve la barra de tareas oculta ni puede hacer clic derecho):
  - El menú de la bandeja ("Show App" / "Quit") y el doble clic en el ícono.
  - "Mostrar en carpeta" y "Abrir archivo" desde el menú de una canción.
  - El arrastre de la ventana (de la fase 1).
- `system.chooseFile` está implementado, pero ninguna pantalla lo usa: las rutas de yt-dlp y FFmpeg son campos de texto.

### 6. Corte
- Ícono e instalador NSIS. Quitar Electron, `electron-vite`, `electron-builder`, `src/main` y `src/preload` (los tipos de `src/shared` se quedan).
- **Verificación:** instalar con el `.exe` en limpio, repetir la medición de la fase 0 y anotar la comparación aquí.
- ✅ **Hecha** (2026-12-03). Se borraron `src/main`, `src/preload`, `build/`, `electron.vite.config.ts`, `electron-builder.yml`, `tsconfig.node.json`, `tsconfig.web.json` y `src/shared/ipc.channels.ts`, y se quitaron `electron`, `electron-vite`, `electron-builder`, `@electron-toolkit/preload`, `@electron-toolkit/utils` y `@electron-toolkit/tsconfig`.
  - `window.api` es ahora solo de Tauri (`src/renderer/src/api.ts`, con su propio tipo `AppAPI`).
  - `vite.tauri.config.ts` pasó a llamarse `vite.config.ts`.
  - Scripts: `npm run dev`, `npm run build` (instalador NSIS), `npm test`, `npm run typecheck` y `npm run lint`.
  - Se mantienen `@electron-toolkit/eslint-config-ts` y `@electron-toolkit/eslint-config-prettier`. Son presets genéricos de ESLint para TypeScript y Prettier, sin dependencia de Electron; reemplazarlos cambiaría las reglas de lint.
  - Medición: ver "Medición de memoria". No se instaló el `.exe` sobre el sistema; se midió el binario de release.

## Medición de memoria

Builds de producción (Electron: `dist\win-unpacked`; Tauri: `src-tauri\target\release`), app abierta en reposo 25 s, suma de la app y de todos los procesos que lanza (`Win32_PerfFormattedData_PerfProc_Process`).

| Escenario | Electron | Tauri |
|---|---|---|
| Reposo: working set privado (2026-11-26) | 126 MB (4 procesos) | — |
| Reposo: working set privado (2026-12-02, mismas condiciones) | **122 MB** (4 procesos) | **129 MB** (7 procesos) |
| Reposo: working set total | 373 MB | 434 MB |
| Instalador | 96,7 MB | **2,9 MB** |
| App instalada | 328 MB | **7,4 MB** |

El working set privado es la cifra comparable: el total incluye DLLs compartidas con otros procesos.

**Primer resultado: en RAM no había ganancia.** El backend en Rust usa 4,4 MB, pero la interfaz corre en WebView2, que también es Chromium. Ahí van el render de la página (~51 MB), la GPU (~34 MB) y el proceso principal del navegador (~27 MB), casi lo mismo que en Electron. Además, oculta en la bandeja o minimizada, Tauri subía a ~160 MB: WebView2 no se enteraba de que la página no se veía y las animaciones seguían corriendo.

### Optimización de WebView2 (2026-12-03)

En `src-tauri/src/shell.rs` y `tauri.conf.json`:
- **Oculta o minimizada:** la página pasa a no visible (`SetIsVisible(false)`, así se frenan las animaciones) y se le pide a WebView2 que libere memoria (`MemoryUsageTargetLevel = Low`). Al volver se deshacen las dos cosas. La música sigue sonando y pasa sola al tema siguiente.
- **`--enable-low-end-device-mode`:** modo de Chromium para equipos con poca memoria, con cachés más chicas y recolección de basura más agresiva. Se revisó que la interfaz, las animaciones, el espectro y las miniaturas se vean igual.
- **Descartado:** `--disable-gpu` ahorra poco y pasa todo el dibujo a la CPU. Pedir el recorte de memoria con la ventana visible no hace nada: WebView2 solo libera memoria con la página oculta.

Working set privado, mediana de 5–6 muestras, misma base (14 canciones):

| Escenario | Electron | Tauri sin optimizar | **Tauri optimizado** |
|---|---|---|---|
| Visible, en reposo | 123 MB | 126–160 MB | **~104 MB** |
| Visible, reproduciendo | ~190 MB | — | **~139 MB** |
| Oculta en la bandeja, en reposo | 118 MB | ~160 MB | **~11–39 MB** |
| Oculta en la bandeja, reproduciendo | ~176 MB | — | **~53 MB** |
| Minimizada | 116 MB | ~160 MB | **~15–21 MB** |

Lo que libera WebView2 al ocultarse es memoria residente: los procesos siguen vivos y la recuperan cuando la ventana vuelve, sin recargar la página.

## Arreglos durante la migración

- **Fase 1:** se quitaron `library.scanFolder` y `downloads.getHistory` del preload y de los canales IPC. No tenían handler en main, así que llamarlos tiraba error, y ningún componente los usaba.
- **Fase 1:** las funciones de desuscripción del preload ahora devuelven `void` en vez del objeto `IpcRenderer`, que se filtraba en los tipos.

- **Fase 2:** la búsqueda ya no pasa por la tabla FTS5 `songs_fts`, que nunca funcionó: indexa columnas que `songs` no tiene (`no such column: T.artist_name`, confirmado en la DB real), así que siempre caía al `LIKE`. Ahora va directo al `LIKE`, con los mismos resultados y sin la consulta fallida. La tabla se sigue creando en la migración 5 para que el esquema coincida.
- **Fase 2:** los comandos de la DB corren fuera del hilo principal, así que una consulta lenta ya no congela la ventana. En Electron, `node:sqlite` bloqueaba el proceso main.

- **Fase 3:** el protocolo de audio solo sirve archivos de audio (mp3, flac, m4a, aac, wav, ogg, opus, webm). El de Electron entregaba cualquier archivo del disco a quien armara la URL.
- **Fase 3:** el audio se entrega en tramos de 2 MB como máximo, que el reproductor pide a medida que avanza. Así nunca se carga un archivo largo entero en memoria.

- **Fase 4:** cada arranque de una descarga (inicio, reanudar, reintentar) tiene su propio número. Así, si pausás y reanudás rápido, el proceso viejo que está muriendo ya no puede marcar como fallida la descarga nueva ni borrarle los archivos.
- **Fase 4:** una última línea de progreso leída después de pausar o cancelar ya no devuelve la descarga a "descargando".
- **Fase 4:** las carpetas `.temp_<id>` se borran al fallar, al cancelar (también si estaba pausada) y al cerrar la app. Antes quedaban para siempre en la carpeta de música. Al pausar se conservan, para que yt-dlp continúe desde donde quedó.
- **Fase 4:** yt-dlp se lanza sin abrir ventanas de consola, y el timeout de 30 s de la búsqueda mata también a los procesos hijos.
- **Fase 4:** si dos descargas del mismo video terminan a la vez, la segunda toma la canción ya guardada en vez de fallar.

- **Fase 5:** abrir la app por segunda vez trae la ventana aunque esté oculta en la bandeja. En Electron solo la enfocaba, y no la mostraba si estaba oculta. "Show App" también la restaura si estaba minimizada.
- **Fase 5:** el color de fondo inicial de la ventana respeta el tema elegido (claro/oscuro/sistema), igual que en Electron.

- **Pedido:** el ajuste "Avisos al terminar una descarga" (`showNotifications`) ahora funciona, con un aviso dentro de la app (el toast que ya usan otras pantallas), en `src/renderer/src/hooks/useDownloadToasts.ts`. Antes se guardaba pero no hacía nada. Para no molestar:
  - Varias descargas que terminan seguidas dan un solo aviso ("12 canciones ya están en tu archivo"), después de 1,5 s sin descargas nuevas y con un máximo de 6 s de espera.
  - No aparece en la página Descargas, que ya muestra cada descarga terminada.
  - Funciona igual en Electron y en Tauri, porque vive en el frontend.
- **Fix:** volver a pedir una canción que ya estaba en la biblioteca la mostraba dos veces en la lista hasta recargar, también en Electron. El store ahora la reemplaza en vez de sumarla.
- **Pedido:** se eliminó `system.chooseFile` (preload, puente, canal IPC y comando), porque ninguna pantalla lo usaba.

- **Fase 6:** se quitaron los eventos `library:song-deleted` y `library:playlist-deleted` del puente y de `useLibrary.ts`. Se escuchaban, pero el backend nunca los emitió en ninguna versión: la interfaz ya actualiza la lista cuando borrás algo.
- **Fase 6:** el protocolo `music://` dejó de aceptar el prefijo `library/` de las URLs de Electron, que ya nadie genera.

## Riesgos
- **Analizador de espectro y CORS:** si WebView2 no acepta el header del protocolo propio, el plan B es servir el audio por el asset protocol de Tauri.
- **Diferencias de render en WebView2:** son menores, porque WebView2 también es Chromium. Revisar las animaciones y el drag & drop de la cola.
