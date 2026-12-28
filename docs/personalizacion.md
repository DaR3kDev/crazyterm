# Personalización

[← Volver al README](../README.md)

Pulsa `t` para adaptarlo a tu gusto sin editar archivos. Los cambios se ven al momento y se recuerdan
al cerrar el panel; `Tab` cambia de pestaña y `r` restablece la que estés viendo:

- **Apariencia:** tema, bordes, separación, transparencia y barra arriba o abajo.
- **Colores:** cualquiera de los 11, eligiéndolo o escribiéndolo, como `#33ccff`.
- **Secciones:** cuáles se ven y en qué orden. La primera es la que se abre al empezar.
- **Columnas:** las de Procesos, incluidas lectura, escritura, tiempo activo y ruta.
- **Teclas:** la de cada acción. Si eliges una ocupada, las dos se intercambian.
- **Avisos:** de qué te avisa Windows y a partir de qué límite.

Para fijar la apariencia en un archivo, por ejemplo para llevarla a otro equipo, copia [.config/config.json5](../.config/config.json5)
a la carpeta de configuración que indica `crazyterm --version` y edita `appearance`:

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
