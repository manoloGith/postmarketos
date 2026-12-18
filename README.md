# postmarketOS para el OnePlus One (bacon)

Este repositorio genera con GitHub Actions una imagen de postmarketOS para el OnePlus One (`oneplus-bacon`).

## Generar la imagen

1. (Opcional) En *Settings → Secrets and variables → Actions*, crea el secreto `PMOS_PASSWORD` con la contraseña que quieras para el usuario `user`. Si no lo creas, se usa la contraseña provisional `147147`, que conviene cambiar con `passwd` nada más entrar.
2. Ve a *Actions → Imagen postmarketOS OnePlus One → Run workflow*. Puedes elegir el canal (`v25.12` estable o `master`) y la interfaz (`console` por defecto).
3. Cuando termine, descarga el artefacto `postmarketos-oneplus-bacon-...`. Contiene:
   - `lk2nd.img`: cargador de arranque secundario. El OnePlus One lo necesita y se flashea primero.
   - `boot.img`: el kernel y el initramfs.
   - `oneplus-bacon-rootfs-sparse.img`: el sistema, en formato sparse para fastboot.
   - `deviceinfo.txt`: la configuración del dispositivo en pmaports (incluye en qué particiones se flashea).
   - `info.txt` y `SHA256SUMS.txt`.

## Flashear (con el móvil en modo fastboot)

1. `fastboot flash boot lk2nd.img` y `fastboot reboot`. Mantén pulsado Volumen abajo al arrancar para entrar en el fastboot de lk2nd.
2. Desde el fastboot de lk2nd: `fastboot flash userdata oneplus-bacon-rootfs-sparse.img`.
3. `fastboot flash boot boot.img` (lk2nd lo guarda detrás de sí mismo) y `fastboot reboot`.

## Próximo paso

La interfaz táctil en Rust (Smithay) irá en este mismo repositorio.
