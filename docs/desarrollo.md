# Desarrollo

[← Volver al README](../README.md)

## Compilar

Hace falta [Rust](https://rustup.rs); la versión sale de `rust-toolchain.toml`.

```sh
cargo run --release
```

## Comprobar y subir cambios

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

### Ramas

`rama → developer → main`, siempre con pull request. A `main` solo llega `developer` (o `hotfix/…` en una
urgencia). Una vez por equipo, activa la comprobación que se hace antes de subir: impide subir directo a `main` o
`developer`, y pasa formato, clippy y pruebas si cambió el código.

```sh
git config core.hooksPath .githooks
```

Para que GitHub también lo exija: **Settings → Rules → Rulesets → New ruleset → Import a ruleset** y elige
`.github/rulesets/ramas.json`.

Dependabot (`.github/dependabot.yml`) busca versiones nuevas y abre pull requests hacia `developer`: cada lunes las de
Cargo (las pequeñas juntas; las mayores y ratatui, aparte) y cada mes las de GitHub Actions y Rust. No une nada solo.

Cada cambio en `developer` o `main`, y cada pull request, pasa por `.github/workflows/ci.yml`: formato, clippy y pruebas
en Windows, macOS y Linux.

## Arquitectura

Cada carpeta de `src` se ocupa de una cosa, y su `mod.rs` dice de cuál:

```text
src
├── app            terminal, eventos, opciones de la línea de comandos y errores
├── settings       configuración y temas
│   └── customize  secciones, columnas y teclas elegidas por el usuario
├── system         leer el equipo y actuar sobre él; no dibuja nada
│   ├── monitor    hilo que toma las muestras y ejecuta las órdenes
│   ├── hardware   gráfica, discos, red y salud de las piezas
│   ├── programs   servicios, programas de inicio y prioridades
│   ├── care       mantenimiento y optimización
│   └── notify     avisos de Windows
├── activity       lo que pasa con el tiempo
│   ├── recording  últimos 30 minutos y comparación de dos momentos
│   ├── archive    historial en disco
│   ├── insights   explicaciones de Qué pasó
│   └── alerts     cuándo avisar
└── ui             lo que se ve
    ├── home       pantalla principal: teclas, ratón, barras y diálogos
    ├── sections   una por pestaña
    ├── panels     lo que se abre encima, como Personalizar
    └── widgets    piezas comunes: ventanas, tablas, gráficas y clics
```

Lo que llama a Windows está en un `win32.rs`, y fuera de Windows se sustituye por una versión vacía. Las
pruebas largas están en el `tests` de cada carpeta.

Para añadir una sección: su lectura va en `system`, su vista en `ui/sections` y su nombre en
`settings/customize/items.rs`.
