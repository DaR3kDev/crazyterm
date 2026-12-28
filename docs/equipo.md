# Tu equipo

[← Volver al README](../README.md)

## Equipo: cómo está cada pieza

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
