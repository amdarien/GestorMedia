# GestorMedia

Aplicación de escritorio para Windows que organiza películas, series y novelas almacenadas en discos locales. La interfaz usa React y TypeScript, y el motor de archivos usa Rust, SQLite y Tauri 2.

## Biblioteca y temporadas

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

## Herramientas

- **Renombrador** genera una vista previa, detecta conflictos, vincula subtítulos y permite deshacer el último lote.
- **Inspector** muestra episodios ausentes, copias repetidas y archivos asociados.
- **Duplicados** compara archivos y permite apartar las copias seleccionadas.
- **Limpieza** busca nombres y extensiones como `.nfo`, `thumb.jpg` y `.trickplay`. Revisa la selección antes de enviarla a cuarentena. El borrado definitivo es irreversible.

## Desarrollo en Windows x64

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

## Pruebas

```powershell
cargo test --locked -p gestormedia-core -p gestormedia-app
node tests/metadata.mjs
npm.cmd run test:desktop
```

La prueba de escritorio utiliza Microsoft Edge y archivos de muestra temporales. Las pruebas de metadatos simulan las respuestas de los proveedores. El módulo de actualización tiene una prueba independiente que requiere la variable `FLUXAIR_TEST_CATALOG` con la ruta a un catálogo de versiones firmado.

## Estructura del código

| Carpeta | Contenido |
| --- | --- |
| `crates/gestormedia-core/` | Motor de archivos, inventario, historial, análisis de nombres y fichas |
| `src-tauri/` | Integración de escritorio, comandos nativos y configuración del instalador |
| `src/` | Interfaz, agrupación del catálogo y consultas de metadatos |
| `tests/` | Pruebas de integración, interfaz y rendimiento |

## Datos y privacidad

Usa una carpeta de instalación propia con permisos de escritura. GestorMedia protege su carpeta durante el escaneo y la limpieza. Antes de actualizar o trasladar una instalación, cierra la app y respalda `Datos/` y `Biblioteca/`. Contienen bases de datos, rutas de archivos, historial y fichas locales.

Las consultas de metadatos envían títulos o identificadores al proveedor elegido. La clave de TMDB se guarda en el almacén de credenciales de Windows. El programa consulta el catálogo de versiones al arrancar. El repositorio incluye la clave pública para comprobar las firmas de las actualizaciones.

No publiques credenciales, datos de usuario, bibliotecas, registros ni copias de instalaciones.

## Proveedores

This product uses the TMDB API but is not endorsed or certified by TMDB.

[TMDB](https://www.themoviedb.org/) · [TVmaze](https://www.tvmaze.com/api) ([CC BY-SA](https://creativecommons.org/licenses/by-sa/4.0/)) · [Datos de IMDb para uso no comercial](https://developer.imdb.com/non-commercial-datasets/)
