# GestorMedia

Aplicación de escritorio para Windows que organiza películas, series y novelas almacenadas en discos locales. La versión 2.2.5 para Windows x64 usa Rust, egui y SQLite. [Descargar el instalador](https://fluxair.pages.dev/GestorMedia-2.2.5-Instalador.exe).

Consulta las [novedades](CHANGELOG.md) o [las versiones anteriores](https://github.com/amdarien/GestorMedia/releases).

## Actualizaciones

A partir de la 2.2.7, GestorMedia comprueba las novedades al abrir, descarga el instalador en segundo plano y verifica su firma y contenido. Cuando esté listo, se instalará al cerrar la aplicación. Puedes ver el progreso en la barra inferior o posponer la instalación.

En **Ajustes → Actualizaciones**, activa **Incluir versiones beta** para recibir también las versiones intermedias. Las versiones terminadas en .0 y .5 son oficiales. Al desactivar las betas conservarás tu versión hasta que llegue una oficial más reciente. Las versiones anteriores a la 2.2.7 necesitan instalar manualmente la primera beta o esperar a la próxima oficial.

## Licencia por equipo

En **Apariencia y ajustes → Licencia**, copia el código del equipo. El vendedor entrega un archivo firmado `.gmlic` permanente o válido hasta el final del día indicado. Abre el archivo con **Activar licencia**. La verificación se realiza localmente. El código se deriva del UUID del firmware o, si falta, del identificador de Windows. Si cambia el identificador, solicita una nueva emisión.

Una sola activación da acceso a todas las cuentas del mismo equipo. Cada perfil conserva sus propios datos. Una licencia anterior válida se migra al abrir el perfil que la tenía.

El plan gratis comparte 50 cambios por equipo. Las 24 horas se cuentan desde el primer cambio e incluyen la suspensión y el tiempo apagado. Se mide el tiempo de funcionamiento durante una misma sesión de Windows y el tiempo UTC transcurrido entre arranques. Cambiar el reloj mientras Windows está en marcha no adelanta el cupo. Al funcionar sin servidor, una alteración del reloj entre arranques puede afectar al cálculo. La reinstalación de la aplicación conserva el saldo y la activación.

Si Windows solicita permisos para iniciar el contador, abre **Apariencia y ajustes → Licencia → Configurar para todos los usuarios**. Se guarda un registro local de uso protegido con DPAPI que se conserva al desinstalar. Si el registro está dañado se bloquean los cambios gratuitos. La protección local tiene límites ante la manipulación del sistema por un administrador. Las licencias con fecha usan el calendario local.

Cada archivo renombrado, trasladado, apartado o eliminado y cada aviso TXT creado consume un cambio. Se cuentan los anexos y las miniaturas de las carpetas de limpieza. Guardar o exportar una ficha consume un cambio, además de los archivos que se trasladen. Los archivos auxiliares de una ficha forman parte de esa exportación. Buscar, previsualizar, deshacer y restaurar no consume cupo. La activación no requiere conexión ni envía identificadores a ningún servidor.

## Renombrar una serie

Elige la carpeta de capítulos en **Renombrar**. También puedes hacer clic derecho sobre una carpeta de **Mis discos** para abrirla con un perfil guardado. Comprueba el título, la temporada y la numeración. Los NFO con el mismo nombre base se incluyen por defecto. Los subtítulos no se incluyen hasta que pulses **Incluir subtítulos** en el aviso o los actives en **Opciones**. Se conservan los sufijos de idioma.

Si ya cambiaste los nombres de los vídeos, abre **Opciones** y activa **Recuperar NFO por temporada y capítulo**. Revisa cada pareja en **Vista previa** antes de aplicar. La recuperación por número suelto requiere una única temporada detectada. Los NFO sin asociación y las fichas generales como `tvshow.nfo` permanecen en su sitio. Si hay conflictos, pulsa **Revisar** y luego la fila que quieres corregir. La vista previa se actualiza automáticamente al editar la plantilla, el título o la numeración. Cuando termine, podrás deshacer el lote, elegir otra carpeta o volver al inicio.

### Conflictos y capítulos pendientes

Los archivos con conflictos aparecen primero. Pulsa la fila, o haz clic derecho sobre ella o sobre el aviso superior, y elige **Mover a la carpeta Error**. Tras confirmar, solo el archivo indicado se mueve a la subcarpeta `Error` del lote. Puedes deshacerlo desde **Historial**. Los destinos ocupados se respetan.

**Opciones → Crear TXT de capítulos faltantes** viene activado. Si faltan capítulos entre dos episodios de la misma temporada, verás los nombres de los avisos antes de confirmar. Por ejemplo, si tienes S01E03 y S01E05, se propone `Serie S01E04.txt`. Deshacer conserva los avisos que hayas editado. Por precaución, la generación requiere un lote completo con numeración reconocida o corregida, sin conflictos y con un máximo de 100 avisos.

## Compilar la aplicación nativa

```powershell
cargo test --locked --manifest-path crates/desktop/Cargo.toml
cargo build --release --locked --manifest-path crates/desktop/Cargo.toml
```

Coloca el ejecutable en una carpeta propia con permisos de escritura. En **Mis discos** puedes explorar carpetas y abrir pestañas desde el menú contextual. **Analizar vídeos** incorpora la carpeta a la biblioteca SQLite. El filtro, el agrupamiento de temporadas y la comparación de duplicados funcionan sin conexión. Puedes cambiar entre galería y lista y abrir un vídeo con su reproductor asociado. Al iniciar por primera vez junto a Datos/catalog.sqlite3 se importan los vídeos indexados compatibles y las fichas reconocidas sin modificar el catálogo original. Revisa las preferencias y exclusiones antes de actualizar metadatos. Los perfiles, el historial y las operaciones pendientes de la versión 1 se mantienen separados. Completa las operaciones pendientes antes de actualizar.

En **Configuración** puedes reducir el movimiento, guardar tu clave de TMDB, excluir carpetas de las consultas y comprobar actualizaciones. Sin clave, TVmaze permite identificar series. La búsqueda en línea envía el título o el identificador al proveedor. Las exclusiones de metadatos no afectan a la limpieza. En cada ficha puedes revisar los destinos antes de guardar el NFO y el cartel. La limpieza utiliza cuarentena y permite restaurar los archivos. Los traslados de vídeos conservan la estructura relativa de subcarpetas.

Para renombrar, analiza una sola carpeta y revisa los destinos en la vista previa. La opción **Vincular subtítulos** incluye archivos que comparten el nombre base del vídeo. En **Historial** puedes consultar los lotes de la versión 2 y del archivo 1.x, y exportar cada lote a CSV sin sobrescribir archivos. **Deshacer lote** utiliza el último lote de esta versión nativa. Su historial se guarda en `Datos/Nativo` junto al ejecutable. Las operaciones afectan a archivos reales. Evita usar ambas versiones sobre la misma carpeta al mismo tiempo.

Para generar el instalador independiente, copia el ejecutable compilado como `GestorMedia.exe` en una carpeta de entrega externa. Ejecuta `makensis /DBUILD=<ruta-absoluta-de-entrega> crates\desktop\installer.nsi` con NSIS 3. La desinstalación conserva los datos locales.

## Publicar la versión nativa

Con los repositorios limpios y la clave de publicación configurada, ejecuta `tools/Publish-Release.ps1 -Website <repositorio-web> -Installer <instalador>`. La versión se obtiene de `crates/desktop/Cargo.toml`. Revisa [los criterios de interfaz](DESIGN.md) y las pruebas antes de publicar.

## Referencia histórica de la versión 1.x

Las siguientes instrucciones describen el cliente Tauri anterior y sus herramientas de desarrollo.

### Biblioteca y temporadas

En **Mis discos**, elige una carpeta y pulsa **Actualizar inventario**. Abre **Biblioteca** para navegar por títulos y filtrar por género, reparto, año o ubicación.

El inventario agrupa los episodios bajo la serie y la temporada correspondientes. Por ejemplo, esta estructura produce una sola ficha de *Puerto Sur*, con seis capítulos en la primera temporada y uno en la segunda.

```text
Series/
├── Puerto Sur T1/
│   ├── 1x1 - El regreso.mkv
│   ├── 1x2 - La carta.mkv
│   ├── 1x3 - El viaje.mkv
│   ├── 1x4 - El testigo.mkv
│   ├── 1x5 - La pista.mkv
│   └── 1x6 - El puerto.mkv
└── Puerto Sur/
    └── Temporada 2/
        └── S02E01 - La llegada.mkv
```

Para completar las fichas, configura tu propia clave de TMDB en **Configuración** y pulsa **Actualizar metadatos**. Las series también admiten TVmaze. Puedes revisar las coincidencias dudosas o corregir la ficha con un ID de IMDb.

### Herramientas

- **Renombrador** genera una vista previa, detecta conflictos, vincula subtítulos y permite deshacer el último lote.
- **Inspector** muestra episodios ausentes, copias repetidas y archivos asociados.
- **Duplicados** compara archivos y permite apartar las copias seleccionadas.
- **Limpieza** busca nombres y extensiones como `.nfo`, `thumb.jpg` y `.trickplay`. Revisa la selección antes de enviarla a cuarentena. El borrado definitivo es irreversible.

### Desarrollo en Windows x64

Instala Node.js 22.12 o posterior, npm, Rust estable con el entorno MSVC, las herramientas de compilación de Visual Studio para C++ con Windows SDK y WebView2. Consulta los [requisitos de Tauri](https://v2.tauri.app/start/prerequisites/).

Desde la raíz del proyecto, ejecuta en PowerShell

```powershell
npm.cmd ci
npm.cmd run tauri -- dev
```

Para compilar el instalador por usuario en español

```powershell
npm.cmd run tauri -- build --bundles nsis
```

El instalador se genera en `target/release/bundle/nsis/`.

### Pruebas

```powershell
cargo test --locked -p gestormedia-core -p gestormedia-app
node tests/metadata.mjs
npm.cmd run test:desktop
```

La prueba de escritorio utiliza Microsoft Edge y archivos de muestra temporales. Las pruebas de metadatos simulan las respuestas de los proveedores. El módulo de actualización tiene una prueba independiente que requiere la variable `FLUXAIR_TEST_CATALOG` con la ruta a un catálogo de versiones firmado.

### Rendimiento del renombrador

En 1.9.6, Biblioteca reúne las temporadas en la ficha de la serie. Abre una temporada para consultar los capítulos. La vista normaliza prefijos de orden como «001» y distingue títulos numéricos en carpetas de películas. Para revisar el inventario existente, abre Mis discos y selecciona Actualizar inventario.

En Configuración → Exclusiones de metadatos puedes añadir un nombre en todos los discos o elegir una ruta con sus subcarpetas. «Animados» viene incluido de inicio. Si alguna copia pertenece a una carpeta excluida, la ficha completa permanece en modo «Solo local». Puedes editarla sin consultas externas. La exclusión se aplica a los proveedores y a la descarga de carátulas, y no protege contra la limpieza de archivos.

Las actualizaciones se anuncian en la aplicación. La ventana indica el progreso de descarga y permite cancelar, reintentar e instalar después de la verificación. También puedes comprobar la versión desde Configuración.

Desde la versión 1.9.5, aplicar un lote deja el historial anterior en SQLite. Deshacer consulta solo el último lote y el historial se abre en páginas de 20. Para reproducir la comparación con 1.000 lotes de prueba, ejecuta

```powershell
cargo test -p gestormedia-core accumulated_history_timing -- --ignored --nocapture
```

### Publicación de versiones

El código fuente se publica en la rama `main` de GestorMedia. El instalador y el catálogo de actualizaciones se distribuyen desde la web de FluxAir. La aplicación consulta el catálogo al arrancar y pide confirmación antes de descargar e instalar.

Para los responsables de publicación, se requiere PowerShell 7.3 o posterior, una copia privada de trabajo de la web, acceso a ambos repositorios y el perfil de firma configurado en Windows. Tras revisar y confirmar el código en un commit, compilar y probar la versión, usa el siguiente comando desde la copia limpia de GestorMedia. Sustituye las rutas y la versión por las de la entrega.

```powershell
./tools/Publish-Release.ps1 -Website ../webfluxairenterprise -Installer ../releases/GestorMedia-1.9.7-Instalador.exe
```

El script publica el commit revisado, ejecuta la firma local del catálogo, comprueba las versiones, sube los dos archivos de la entrega a la web y verifica la descarga pública. No incluyas material privado de firma en ninguno de los repositorios.

### Estructura del código

| Carpeta | Contenido |
| --- | --- |
| `crates/gestormedia-core/` | Motor de archivos, inventario, historial, análisis de nombres y fichas |
| `src-tauri/` | Integración de escritorio, comandos nativos y configuración del instalador |
| `src/` | Interfaz, agrupación del catálogo y consultas de metadatos |
| `tests/` | Pruebas de integración, interfaz y rendimiento |

### Datos y privacidad

Usa una carpeta de instalación propia con permisos de escritura. GestorMedia protege su carpeta durante el escaneo y la limpieza. Antes de actualizar o trasladar una instalación, cierra la app y respalda `Datos/` y `Biblioteca/`. Contienen bases de datos, rutas de archivos, historial y fichas locales.

Las consultas de metadatos envían títulos o identificadores al proveedor elegido. La clave de TMDB se guarda en el almacén de credenciales de Windows. El programa consulta el catálogo de versiones al arrancar. El repositorio incluye la clave pública para comprobar las firmas de las actualizaciones.

No publiques credenciales, datos de usuario, bibliotecas, registros ni copias de instalaciones.

### Proveedores

This product uses the TMDB API but is not endorsed or certified by TMDB.

[TMDB](https://www.themoviedb.org/) · [TVmaze](https://www.tvmaze.com/api) ([CC BY-SA](https://creativecommons.org/licenses/by-sa/4.0/)) · [Datos de IMDb para uso no comercial](https://developer.imdb.com/non-commercial-datasets/)
