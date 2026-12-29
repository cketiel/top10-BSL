<div align="center">

# top10-BSL

**Widget de escritorio para Windows con el Top 10 de la BSL de StarCraft: Brood War.**

[![Licencia: MIT](https://img.shields.io/badge/licencia-MIT-blue.svg)](LICENSE)
![Plataforma: Windows 10/11](https://img.shields.io/badge/plataforma-Windows%2010%20%7C%2011-0078D6)

[English](README.md) · **Español**

<img src="assets/screenshot.png" width="320" alt="Widget top10-BSL con el Top 10 de la BSL">

</div>

Widget de escritorio para **Windows** que muestra siempre actualizado el **Top 10 de jugadores activos del ranking de la [BSL (Bombastic StarLeague)](https://bombasticstarleague.com/rankings)**, la liga internacional de **StarCraft: Brood War / StarCraft: Remastered**.

Es una aplicación nativa y ligera, hecha en **Rust** con la API de Windows (Win32, Direct2D y DirectWrite): un solo `.exe` de menos de 1 MB, sin instalador ni dependencias.

## Un widget, no una ventana más

- **Vive en el escritorio.** Se queda pegado al fondo de pantalla, como un gadget: las ventanas abiertas quedan por encima, y las carpetas e iconos del escritorio se ven siempre sobre él. No ocupa sitio en la barra de tareas.
- **Visible con Win+D.** Al pulsar «Mostrar escritorio», el widget sigue ahí.
- **Siempre al día.** Descarga el ranking automáticamente cada 12 horas, así que siempre tienes el Top 10 actual sin hacer nada. También se puede actualizar a mano.
- **Funciona sin conexión.** Si no hay internet, muestra la última clasificación guardada y lo indica en el subtítulo.

## Qué muestra

- **Columnas:** puesto, jugador (icono de raza, nick y bandera del país), rating y cambio de rating en su último partido (▲ verde / ▼ rojo).
- **Filtro de región:** World, Europe, North America y South America.
- **Filtro de raza:** All, Protoss, Terran y Zerg. El Top 10 se recalcula con todos los jugadores activos de la región.
- **Diseño inspirado en los menús de StarCraft: Remastered:** marco con forma propia y bordes suavizados, barra metálica con franja de peligro, líneas rojas, tipografía cuadrada y botones con resaltado y tooltip al pasar el ratón.

## Descarga

**[⬇ Descargar top10-BSL.exe](https://github.com/cketiel/top10-BSL/releases/latest/download/top10-BSL.exe)** (Windows 10/11, x64)

Es un único ejecutable portable: no necesita instalación. Descárgalo y ábrelo. Las versiones anteriores y sus notas están en [Releases](https://github.com/cketiel/top10-BSL/releases).

Como el ejecutable no está firmado, Windows SmartScreen puede avisar la primera vez: pulsa «Más información» → «Ejecutar de todas formas».

## Uso

- **Arrastrar:** mueve el widget; la posición se recuerda.
- **⟳ / ✕:** actualiza o cierra.
- **«BSL» del título:** abre el ranking completo en bombasticstarleague.com.
- **Icono de GitHub:** abre este repositorio.
- **Clic derecho:** actualizar ahora, iniciar con Windows y salir.
- **Instancia única:** abrirlo dos veces no duplica el widget.

Los datos se guardan en `%LOCALAPPDATA%\BslTop10\`.

## Compilar

Requiere [Rust](https://rustup.rs/) en Windows 10/11. Si está instalado el Windows SDK, el icono se incrusta en el `.exe`.

```powershell
cargo build --release
```

El ejecutable queda en `target\release\bsl-top10.exe`.

## Créditos

- Datos: [bombasticstarleague.com](https://bombasticstarleague.com/rankings). Logo de la BSL como icono de la aplicación.
- Banderas: [flagcdn.com](https://flagcdn.com).
- StarCraft es una marca de Blizzard Entertainment. Proyecto no oficial, sin relación con Blizzard ni con la BSL.

## Licencia

[MIT](LICENSE)
