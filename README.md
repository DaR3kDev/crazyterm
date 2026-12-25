# crazyterm

[![CI](https://github.com//crazyterm/workflows/CI/badge.svg)](https://github.com//crazyterm/actions)

A cross-platform system monitor and terminal dashboard built with Rust and Ratatui.

Es un administrador de tareas para la terminal, con ventanas en mosaico y temas al estilo de
Hyprland.

```powershell
cargo run --release
```

## Secciones

| Tecla | Sección | Qué muestra |
| --- | --- | --- |
| `1` | Procesos | CPU, memoria, gráfica y E/S de cada proceso; permite finalizarlos o que cedan el paso |
| `2` | Rendimiento | CPU, memoria, cada gráfica (AMD, Intel o NVIDIA), cada disco y cada red |
| `3` | Inicio | Programas que arrancan con la sesión y cuánto la frenan (Windows) |
| `4` | Optimizar | Qué frena el equipo y cómo mejorarlo (Windows) |
| `5` | Mantenimiento | Qué toca hacer, y hacerlo de una vez (Windows) |
| `6` | Red | Qué programas se conectan, con quién y qué puertos abren (Windows) |
| `7` | Almacenamiento | Qué carpetas y archivos ocupan más en cada disco |
| `8` | Qué pasó | Picos y comportamientos raros, explicados, y qué cambió entre dos momentos |
| `9` | Equipo | Todas las piezas, de cualquier marca, y cómo está cada una (Windows) |
| `Tab` | Historial | Consumo por app y sucesos de hoy, la semana, el mes o un día concreto |
| `Tab` | Servicios | Servicios y su estado (Windows) |
| `Tab` | Sistema | Ficha del equipo y espacio en disco |

Usuarios, con el consumo sumado de cada uno, está oculta de fábrica: actívala con `t`, en Secciones.

## Línea de tiempo

crazyterm graba los últimos 30 minutos mientras está abierto. Con `,` y `.` retrocedes o avanzas 5
segundos, con `<` y `>` un minuto, y con `0` vuelves al presente. Procesos, Rendimiento, Usuarios y
Sistema muestran lo que había en ese momento, incluidos los procesos que ya se cerraron.

La sección Qué pasó explica lo que se sale de lo normal, y `Enter` te lleva a ese momento:

- subidas de CPU y qué app las causó;
- memoria casi llena, y apps que llevan al menos 5 minutos ocupando cada vez más;
- apps que se abren y se cierran en bucle;
- apps grandes que se cerraron;
- programas que nunca se habían visto. Antes aprende cuáles usas durante 10 minutos.

Son reglas fijas sobre los datos locales: no usa internet ni IA. La grabación detallada solo vive en
memoria.

En Qué pasó, `v` compara lo que hay ahora con hace 10 minutos: qué se abrió, qué se cerró y qué usa más
memoria o CPU. `←` y `→` cambian los minutos. Si estás viendo un momento pasado, se compara ese.

## Prioridad

En Procesos, `b` baja la prioridad del programa elegido y de su grupo: sigue abierto, pero deja pasar
antes a lo demás, y se marca con `↓`. Otra pulsación le devuelve la que tenía. Los procesos de Windows no
se tocan.

## Inicio

«Al arrancar» dice cuántos segundos después de iniciar sesión se abrió cada programa, si sigue abierto.
Como administrador, muestra en su lugar el impacto que midió Windows en el último arranque (bajo, medio o
alto), si lo guardó.

## Almacenamiento

`Enter` lee un disco y, cuando acaba, entra en él. `→` entra en una carpeta, `←` sale, `a` muestra los
archivos más grandes de ahí para abajo y `o` abre el Explorador en lo elegido. Solo mira: no borra nada.
Mientras lee, `Retroceso` lo cancela.

No se cuentan las carpetas que Windows no deja leer ni lo que solo está en la nube. Los archivos que
aparecen en dos carpetas a la vez, como muchos de `Windows\WinSxS`, se cuentan en las dos.

## Equipo

Lista el procesador, la placa, cada módulo de RAM, las gráficas AMD, Intel y NVIDIA, los discos, la
red, las pantallas y el sonido, con sus datos principales. También avisa si la RAM funciona por
debajo de la velocidad de su modelo.

Resume cómo está cada componente y qué hacer si algo va mal: fallos y temperatura de los discos,
espacio y errores de cada unidad, errores de hardware, reinicios de la gráfica, capacidad de la
batería, dispositivos sin controlador y apagados inesperados de los últimos 30 días.

Cada pieza que se gasta muestra su vida útil y cuándo conviene cambiarla. El porcentaje solo existe
en los SSD y en la batería; en el resto ningún sensor lo mide, y se dice.

Solo lee: las temperaturas se actualizan cada 10 segundos y el resto cada 5 minutos. El desgaste y las
horas de uso de los discos requieren abrir la terminal como administrador. La temperatura de la
gráfica depende de que su controlador la publique, y Windows no ofrece la del procesador. Lo que no se
puede leer aparece como no disponible.

## Mantenimiento

`Enter` en «Hacerlo todo ahora» borra los temporales antiguos, busca actualizaciones, revisa los
errores de todas las unidades y comprueba los archivos de Windows. Antes enseña lo que va a hacer, y
Windows pide permiso de administrador una sola vez. Las revisiones no reparan nada: si algo está mal,
explica cómo arreglarlo. Los archivos dañados de Windows se reparan desde aquí con `Enter`, tras confirmar:
usa copias sanas de Windows Update (DISM) y luego revisa las que están en uso (sfc). También se puede hacer cada tarea por separado.

La copia de seguridad, el polvo y la pasta térmica son a mano, con sus pasos. `Enter` anota que ya
está hecho, `-` y `+` cambian la fecha un mes y `Retroceso` la quita. Cuando una tarea vuelve a tocar, la
pestaña avisa.

## Red

Cada programa, con sus conexiones a internet y a tu red, y los puertos a los que se puede llegar desde
otros equipos. A la derecha, con quién habla. `Enter` muestra sus procesos, para finalizarlos si hace
falta, y `/` busca por programa, dirección o puerto.

`n` busca los nombres de las direcciones del programa elegido. Solo ocurre al pulsarla, porque se lo
pregunta a tu servidor DNS; muchas no tienen nombre o muestran el de la empresa que aloja el servicio.

La bajada y la subida de cada programa requieren abrir la terminal como administrador, y solo cuentan
TCP: las videollamadas, los juegos y parte de la web (QUIC) usan UDP.

## Optimizar

Revisa la memoria, el procesador, los programas de inicio, el plan de energía, los archivos
temporales, los hercios de la pantalla, el modo de juego, el espacio en disco y la velocidad de la RAM.
Explica qué gana cada cambio, y `Enter` lo aplica o te lleva a donde se hace.

Todo cambio pide confirmación. Los temporales solo se borran si tienen más de 7 días y son anteriores
al último encendido, y no se pueden recuperar.

## Avisos

Mientras crazyterm está abierto, aunque no lo estés mirando, Windows te avisa si:

- la memoria pasa del 90% durante 30 segundos, o el procesador durante 2 minutos;
- la gráfica llega a 85 °C;
- queda menos del 10% libre en un disco de 20 GB o más;
- un componente empieza a fallar;
- toca una tarea de mantenimiento con fecha anotada.

Cada problema se avisa una vez, no cada vez que se comprueba. En `t`, Avisos, se cambian los límites,
se desactiva cualquiera, se silencian todos 1 u 8 horas y se envía uno de prueba. En pausa no se leen
datos, así que los límites no avisan. El modo No molestar de Windows también los oculta.

## Historial

Mientras está abierto, crazyterm guarda cada minuto un resumen por hora: CPU, memoria, E/S y tiempo
abierta de cada app, además de los sucesos. En la sección Historial, `←` y `→` cambian de periodo y
`Enter` pasa de las apps a los sucesos. Si abres varias ventanas, solo guarda una.

Se conservan 30 días; cámbialo con `history_days` en la configuración, o pon `0` para no guardar
nada. Todo queda en tu equipo, en la carpeta de datos que indica `crazyterm --version`: el historial
en `history`, con nombres de apps y rutas de programas nuevos, y los programas vistos en
`known-programs.json`. Puedes borrarlos cuando quieras con crazyterm cerrado.

## Ratón

Un clic elige una fila, abre una sección, ordena por el título de una columna o hace lo que dice una
indicación. Doble clic equivale a `Enter`, y la rueda mueve la selección. Un clic en la grabación lleva a
ese momento. Para seleccionar texto, mantén `Mayús`, o abre crazyterm con `--no-mouse`.

## Teclas

| Tecla | Acción |
| --- | --- |
| `1`-`9`, `Tab` | Cambiar de sección |
| `↑` `↓` / `k` `j`, `RePág` `AvPág`, `Inicio` `Fin` | Mover la selección |
| `/` | Filtrar la lista |
| `c` `m` `g` `e` `n` `u` `p` | Ordenar procesos por CPU, memoria, gráfica, E/S, nombre, usuario o PID (repetir invierte el orden) |
| `→` `←` | Abrir o cerrar una rama del árbol de procesos |
| `o` | Abrir o cerrar todas las ramas |
| `a` | Ver los procesos en árbol o en lista |
| `Enter` | Detalles del proceso |
| `x` / `Supr` | Finalizar el proceso o todo su grupo (pide confirmación) |
| `b` | Bajar o devolver la prioridad del proceso y su grupo |
| `v` en Qué pasó | Comparar dos momentos |
| `Enter` en Inicio | Activar o desactivar el programa |
| `i` `d` `r` en Servicios | Iniciar, detener o reiniciar el servicio |
| `f` | Ampliar la ventana principal |
| `t` | Personalizar: apariencia, colores, secciones, columnas y teclas |
| `Espacio` | Pausar |
| `?` / `q` | Ayuda / salir |

## Personalización

Pulsa `t` para adaptarlo a tu gusto sin editar archivos. Los cambios se ven al momento y se recuerdan
al cerrar el panel; `Tab` cambia de pestaña y `r` restablece la que estés viendo:

- **Apariencia:** tema, bordes, separación, transparencia y barra arriba o abajo.
- **Colores:** cualquiera de los 11, eligiéndolo o escribiéndolo, como `#33ccff`.
- **Secciones:** cuáles se ven y en qué orden. La primera es la que se abre al empezar.
- **Columnas:** las de Procesos, incluidas lectura, escritura, tiempo activo y ruta.
- **Teclas:** la de cada acción. Si eliges una ocupada, las dos se intercambian.
- **Avisos:** de qué te avisa Windows y a partir de qué límite.

Para fijar la apariencia en un archivo, por ejemplo para llevarla a otro equipo, copia [.config/config.json5](.config/config.json5) a la carpeta de
configuración que indica `crazyterm --version` y edita `appearance`:

```json5
"appearance": {
  "theme": "nord",
  "border": "thick",
  "gap": 2,
  "transparent": true,
  "colors": { "accent": "#33ccff", "accent2": "#00ff99" }
}
```

Temas: `catppuccin`, `tokyo-night`, `gruvbox`, `nord`, `dracula`, `rose-pine`, `everforest`,
`cyan-verde` y `terminal`, que usa los colores de tu terminal. Si editas `appearance`, sustituye a lo
elegido con `t`.

`--refresh-ms <MS>` cambia cada cuánto se leen los datos (1000 por defecto).

## Notas

- En el árbol, cada proceso con hijos muestra el consumo sumado de todo su grupo. Lo que abren el
  Explorador o `svchost.exe` forma un grupo propio, para que cada aplicación quede separada.
- Para ver todos los datos de los procesos del sistema, o finalizarlos, abre la terminal como
  administrador.
- Controlar servicios y cambiar los programas de inicio de todo el equipo también suele requerir
  administrador. Un servicio no se detiene si otros en ejecución dependen de él.
- En Windows, la E/S suma toda la actividad de lectura y escritura del proceso, no solo la de disco.
- La memoria es el conjunto de trabajo completo, por lo que puede ser mayor que la que muestra el
  Administrador de tareas.
- Inicio no incluye las aplicaciones de Microsoft Store ni las tareas programadas.

## Cómo está organizado el código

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
