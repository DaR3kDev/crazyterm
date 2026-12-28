<h1 align="center">
  <img src="assets/crazyterm.svg" width="144" alt=""><br>
  crazyterm
</h1>

<p align="center"><strong>Un administrador de tareas para la terminal que te explica qué le pasa a tu equipo.</strong></p>

<p align="center">
  <a href="#instalar-y-empezar"><strong>Instalar y empezar</strong></a> ·
  <a href="#dentro-de-crazyterm">Dentro de crazyterm</a> ·
  <a href="#actualizaciones-y-archivos">Actualizaciones y archivos</a> ·
  <a href="#desarrollo">Desarrollo</a>
</p>

![Procesos: cada programa con su CPU, memoria, gráfica y disco, y las gráficas de CPU y memoria arriba](docs/images/procesos.png)

crazyterm muestra qué usa tu equipo, graba los últimos 30 minutos y te cuenta qué causó cada pico, con ventanas en mosaico y
temas al estilo de Hyprland. Es gratis, y tus datos no salen de tu equipo.

## Instalar y empezar

Necesitas [Rust](https://rustup.rs). Instala crazyterm con un comando:

```sh
cargo install --locked --git https://github.com/DaR3kDev/crazyterm
```

1. Escribe `crazyterm` en la terminal, desde cualquier carpeta.
2. Cambia de sección con los números, con `Tab` o con el ratón.
3. Pulsa `?` para ver las teclas, `t` para ponerlo a tu gusto y `q` para salir.

| Windows | macOS y Linux |
| --- | --- |
| Todas las secciones. Como administrador muestra además el desgaste de los discos y el tráfico de cada programa. | Procesos, Rendimiento, Almacenamiento, Qué pasó, Historial y Sistema. Todavía sin probar a mano. |

## Dentro de crazyterm

| Dónde | Qué puedes hacer |
| --- | --- |
| **Procesos** | Ver los programas en árbol, finalizarlos o bajarles la prioridad sin cerrarlos. [Cómo se usa](docs/uso.md) |
| **Rendimiento** | Seguir la CPU, la memoria, las gráficas AMD, Intel y NVIDIA, los discos y la red. |
| **Inicio** | Activar o desactivar lo que arranca con la sesión, y ver cuánto la frena. [Inicio](docs/uso.md#inicio) |
| **Optimizar** | Saber qué frena el equipo y mejorarlo. Todo cambio pide confirmación. [Optimizar](docs/equipo.md#optimizar) |
| **Mantenimiento** | Limpiar, buscar actualizaciones y revisar Windows de una vez. [Mantenimiento](docs/equipo.md#mantenimiento) |
| **Red** | Ver qué programas se conectan, con quién y qué puertos abren. [Red](docs/uso.md#red) |
| **Almacenamiento** | Encontrar las carpetas y los archivos que más ocupan. No borra nada. [Almacenamiento](docs/uso.md#almacenamiento) |
| **Qué pasó** | Entender los picos, volver a ese momento y comparar dos instantes. [Línea de tiempo](docs/uso.md#línea-de-tiempo-y-qué-pasó) |
| **Equipo** | Ver cómo está cada pieza y cuándo conviene cambiarla. [Tu equipo](docs/equipo.md) |
| **Historial** | Consultar el consumo de cada programa hoy, esta semana o este mes. [Historial](docs/uso.md#historial) |
| **Servicios** | Iniciar, detener o reiniciar los servicios de Windows. |
| **Sistema** | Ver la ficha del equipo y el espacio en disco. |

![Qué pasó: la grabación de CPU, la lista de sucesos y la explicación de cada uno](docs/images/que-paso.png)

### A tu gusto

Temas, colores, bordes, secciones, columnas, teclas y avisos se cambian con `t`, sin editar archivos.
[Personalización](docs/personalizacion.md)

### Privacidad

Todo se lee y se guarda en tu equipo, sin internet ni IA. Hay dos excepciones, y solo cuando las pides: buscar el nombre de una
dirección en Red, que pregunta a tu servidor DNS, y buscar actualizaciones o reparar Windows en Mantenimiento.

![Rendimiento: la CPU con sus núcleos y, a la izquierda, la memoria, la gráfica, los discos y la red](docs/images/rendimiento.png)

## Actualizaciones y archivos

| Para | Comando |
| --- | --- |
| Actualizar | `cargo install --locked --force --git https://github.com/DaR3kDev/crazyterm` |
| Quitar | `cargo uninstall crazyterm` |
| Ver las opciones | `crazyterm --help` |

Lo que personalizas y el historial, que dura 30 días, están en:

| Sistema | Carpeta |
| --- | --- |
| Windows | `%LOCALAPPDATA%\kdheepak\crazyterm` |
| macOS | `~/Library/Application Support/com.kdheepak.crazyterm` |
| Linux | `~/.local/share/crazyterm` y `~/.config/crazyterm` |

`crazyterm --version` muestra la ruta exacta. Al quitar crazyterm, esa carpeta se queda: bórrala si no la quieres.

## Desarrollo

crazyterm está hecho en Rust, con la interfaz en [Ratatui](https://ratatui.rs).

```sh
git clone https://github.com/DaR3kDev/crazyterm.git
cd crazyterm
cargo run --release
```

- [Compilar, comprobar y subir cambios](docs/desarrollo.md), con la arquitectura del proyecto.

## Licencia

[MIT](LICENSE): cualquiera puede usar, copiar, cambiar y vender el código, siempre que conserve el aviso de autoría.
