# Brisa

Interfaz táctil ligera, escrita en Rust con [Smithay](https://github.com/Smithay/smithay), para el OnePlus One con Nura (postmarketOS) v25.12.

**Fase 1:** pantalla de inicio con iconos y widget de reloj, dock, barra de estado (hora, Wi-Fi, batería), apps que se abren desde su icono y gesto de deslizar desde abajo para volver al inicio, todo con animaciones de muelle. La app **Ajustes** muestra datos reales del sistema, incluida la RAM que usa Brisa.

## Ahorro de memoria

- Todo se pinta una vez en CPU, se sube a la GPU como textura y el búfer de CPU se libera.
- El fondo se guarda a 1/4 de resolución y la GPU lo escala.
- La pantalla de una app solo existe mientras está abierta.
- En reposo no se pinta nada (0 % de CPU); solo se redibuja con un toque, una animación o el cambio de minuto.
- Las fuentes se leen directamente del binario, sin copiarlas a RAM.

## Centro de control y notificaciones

- **Deslizar hacia abajo desde la mitad derecha de arriba: centro de control.** Todo actúa de verdad sobre el móvil, y lo que el móvil no tiene no se muestra:
  - Modo avión, Wi-Fi y Bluetooth (rfkill; NetworkManager reacciona solo), linterna (LED del flash) y «No molestar».
  - Deslizadores de brillo (retroiluminación) y volumen (ALSA con `amixer`).
  - Batería, red Wi-Fi conectada y memoria, y accesos a Ajustes y al menú de apagado.
- **Deslizar hacia abajo desde la mitad izquierda: notificaciones.** Hora grande, tarjetas (se descartan deslizándolas a la izquierda) y «Borrar».
- Los dos siguen al dedo y se cierran deslizando hacia arriba o tocando fuera.
- **Avisos:** al llegar uno baja un banner (no con «No molestar») y, si la pantalla estaba apagada, se enciende. Brisa avisa sola de batería baja, cargador, Wi-Fi y fin del arranque. Cualquier programa puede enviar uno:

```sh
brisa --notificar "Título" "Texto"
```

## Botón de encendido y arranque automático

- **Pulsación corta:** apaga o enciende la pantalla.
- **Pulsación larga:** ventana con **Apagar** y **Reiniciar** (tocar fuera la cierra).
- La pantalla se apaga sola tras **30 s** sin uso (`BRISA_APAGADO`).

Para que arranque sola al encender el móvil:

```sh
doas ./brisa --instalar        # servicio OpenRC, permisos de brillo y de apagado
doas rc-service brisa start    # arrancarla ya, sin reiniciar
```

Además deja el arranque **sin logos ni textos de postmarketOS**: pone `brisa-logo` en lugar de `pbsplash`, añade `quiet loglevel=1 vt.global_cursor_default=0 console=tty2` en `/etc/deviceinfo`, quita el login de `tty1` y regenera el arranque con `mkinitfs`. Brisa arranca en el nivel `sysinit` de OpenRC, en cuanto la pantalla está disponible (la táctil se incorpora cuando udev la detecta); como lk2nd arranca el boot.img grabado a 512 KiB en la partición boot, el instalador también lo actualiza ahí (comprobando antes que lk2nd está en su sitio), y muestra el logo **Gema** con una barra de carga que avanza según los servicios que van arrancando.

La configuración queda en `/etc/conf.d/brisa` y el registro en `/run/brisa.log`. `doas brisa --desinstalar` lo deshace todo.

## brisa-logo (sustituye a pbsplash)

`brisa-logo/` es un programa pequeño y estático que dibuja el Gema en `/dev/fb0`, sin ningún texto, exactamente en el mismo sitio que la pantalla de carga de Brisa. `brisa --instalar` lo pone en `/usr/bin/pbsplash` (el original queda en `/usr/bin/pbsplash.pmos`), así que postmarketOS lo usa en el initramfs y al apagar o reiniciar. Si una actualización de `pbsplash` lo sobrescribe, basta con volver a ejecutar `doas brisa --instalar`.

## Logo del bootloader (sustituye al de OnePlus)

```sh
doas brisa --logo-oneplus             # guarda una copia y pone el Gema en gris
doas brisa --logo-oneplus-restaurar   # vuelve a poner el logo original de OnePlus
```

La partición `LOGO` usa el formato «SPLASH!!» de OnePlus: cabecera de 512 bytes y los bytes R,G,B comprimidos en pares (valor, veces). Como solo se agrupan bytes iguales, una imagen en color no cabe en el hueco del logo (69 KB): por eso el Gema del bootloader es gris, y se «ilumina» en color cuando arranca Brisa, en el mismo sitio. Solo se reescribe la primera imagen; las demás (cargador, fastboot…) no se tocan. La copia del original queda en `/var/lib/brisa/logo-original.bin`.

## Probar en el móvil

Una sola vez:

```sh
doas apk add libinput eudev libseat mesa-gbm mesa-egl mesa-gles mesa-dri-gallium
doas addgroup user video; doas addgroup user input
# cerrar la sesión SSH y volver a entrar para que se apliquen los grupos
```

Copiar el binario desde el PC y lanzarlo:

```sh
scp brisa user@IP_DEL_MOVIL:
ssh user@IP_DEL_MOVIL
chmod +x brisa
LIBSEAT_BACKEND=noop ./brisa
```

Para salir: botón de encendido o Ctrl+C en la sesión SSH.

Tamaño del texto sin recompilar (de 0.7 a 2.0; por defecto 1.2):

```sh
BRISA_TEXTO=1.0 LIBSEAT_BACKEND=noop ./brisa
```

## Probar en un PC sin pantalla

```sh
cargo run -- --captura capturas            # fotogramas clave en PNG
cargo run -- --captura video --todas       # todos los fotogramas (30 fps)
```

Usa EGL «surfaceless» con el render por software de Mesa y un guion de toques simulados.

## Licencias

Código: GPL-3.0-or-later. Fuente Inter: SIL Open Font License 1.1 (`recursos/OFL.txt`).
