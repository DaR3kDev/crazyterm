# Cómo se usa

[← Volver al README](../README.md)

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

Usuarios, con el consumo sumado de cada uno, está oculta de fábrica: actívala con `t`, en Secciones.

## Ratón

Un clic elige una fila, abre una sección, ordena por el título de una columna o hace lo que dice una
indicación. Doble clic equivale a `Enter`, y la rueda mueve la selección. Un clic en la grabación lleva a
ese momento. Para seleccionar texto, mantén `Mayús`, o abre crazyterm con `--no-mouse`.

## Prioridad de un programa

En Procesos, `b` baja la prioridad del programa elegido y de su grupo: sigue abierto, pero deja pasar
antes a lo demás, y se marca con `↓`. Otra pulsación le devuelve la que tenía. Los procesos de Windows no
se tocan.

## Línea de tiempo y Qué pasó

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

## Historial

Mientras está abierto, crazyterm guarda cada minuto un resumen por hora: CPU, memoria, E/S y tiempo
abierta de cada app, además de los sucesos. En la sección Historial, `←` y `→` cambian de periodo y
`Enter` pasa de las apps a los sucesos. Si abres varias ventanas, solo guarda una.

Se conservan 30 días; cámbialo con `history_days` en la configuración, o pon `0` para no guardar
nada. Todo queda en tu equipo, en la carpeta de datos que indica `crazyterm --version`: el historial
en `history`, con nombres de apps y rutas de programas nuevos, y los programas vistos en
`known-programs.json`. Puedes borrarlos cuando quieras con crazyterm cerrado.

## Inicio

«Al arrancar» dice cuántos segundos después de iniciar sesión se abrió cada programa, si sigue abierto.
Como administrador, muestra en su lugar el impacto que midió Windows en el último arranque (bajo, medio o
alto), si lo guardó.

## Red

Cada programa, con sus conexiones a internet y a tu red, y los puertos a los que se puede llegar desde
otros equipos. A la derecha, con quién habla. `Enter` muestra sus procesos, para finalizarlos si hace
falta, y `/` busca por programa, dirección o puerto.

`n` busca los nombres de las direcciones del programa elegido. Solo ocurre al pulsarla, porque se lo
pregunta a tu servidor DNS; muchas no tienen nombre o muestran el de la empresa que aloja el servicio.

La bajada y la subida de cada programa requieren abrir la terminal como administrador, y solo cuentan
TCP: las videollamadas, los juegos y parte de la web (QUIC) usan UDP.

## Almacenamiento

`Enter` lee un disco y, cuando acaba, entra en él. `→` entra en una carpeta, `←` sale, `a` muestra los
archivos más grandes de ahí para abajo y `o` abre el Explorador en lo elegido. Solo mira: no borra nada.
Mientras lee, `Retroceso` lo cancela.

No se cuentan las carpetas que Windows no deja leer ni lo que solo está en la nube. Los archivos que
aparecen en dos carpetas a la vez, como muchos de `Windows\WinSxS`, se cuentan en las dos.

## Cómo se cuentan los datos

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
