# CFPS's runner — RTX 30 · Ryzen 5000 · DDR4 Edition

![RTX 30](https://img.shields.io/badge/NVIDIA-RTX%2030-76B900?logo=nvidia&logoColor=white)
![Ryzen 5000](https://img.shields.io/badge/AMD-Ryzen%205000-ED1C24?logo=amd&logoColor=white)
![DDR4](https://img.shields.io/badge/RAM-DDR4%2032%20GB-555)
![DLSS + MVFG](https://img.shields.io/badge/DLSS%20%2B%20MVFG-3x-76B900)
![Licencia](https://img.shields.io/badge/licencia-GPL--3.0-blue)

Fork de **[Larp](https://github.com/larpcity/larp)** (rama CNF / «Community Enhanced Fork», a su vez basada en
[VIctory](https://github.com/Marvisak/VIctory)) **afinado y medido en un PC de gama RTX 30 + Ryzen 5000 + DDR4**
(RTX 3080 10 GB, Ryzen 9 5900X, 32 GB DDR4). Es una capa de compatibilidad que ejecuta un título de Xbox Series en
Windows a partir de archivos que aporta el usuario.

Hecho para el PC de gama alta de la generación anterior: no pierde calidad gráfica ni pone limitador de fps; ataca
los tirones y el trabajo que el driver de NVIDIA hace lento. Si lo pruebas en otra tarjeta o procesador, tu informe
ayuda (fps, tarjeta, CPU, RAM).

**Este repositorio no contiene archivos, código ni recursos del juego.** Necesitas tu propia copia. No está
afiliado ni respaldado por el desarrollador ni el editor del juego.

> Descarga solo desde este repositorio. Hay copias con nombres parecidos de runners de GTA VI que han traído
> mineros y malware: no ejecutes builds de terceros que digan ser este.

## Qué cambia frente a Larp v1.1.8

Todo medido en el mismo PC (RTX 3080 10 GB, Ryzen 9 5900X, 32 GB, 1080p, DLSS calidad, MVFG 3x), en la misma
escena (la casa del inicio). Los fps son los del fotograma real del juego, sin contar los generados.

| Cambio | Efecto medido |
|---|---|
| PRs de la comunidad integrados (#936, #966, #967, #995, #996, #998, #1065, #1067, #1070) y envíos a GPU sin diagnósticos ni asignaciones por lista | Base de 19,9 → ~22,5 fps |
| `LARP_KEEP_USED=all`: crea y conserva todos los pipelines en la espera del menú | Tirones de 0,3–3 s al entrar al mundo y al ver cosas nuevas: **0 tirones > 250 ms** en 3,5 min (cuesta ~16,5 GB de RAM y ~3,5 min de espera en el menú) |
| `LARP_PREMAKE_COPIES` (activo): la copia de un buffer se prepara antes de tomar el candado de descriptores | Retenciones largas 600 → 24; 19,2–19,7 → 21,1 fps en su prueba |
| `LARP_MIRROR_DEDUP` (activo): cada descriptor se rehace una vez por envío | Envíos lentos 18 → 9 en 2,5 min |
| `LARP_PREMAKE_MIP_TEXTURES` (activo): texturas de mips hechas por adelantado en un hilo propio | Menos saltos de `texture_send` |
| `LARP_PRESENT_QUEUE=1`: cola de presentación propia y doble juego de imágenes para el generador de fotogramas | Imagen más estable con MVFG |
| `LARP_HEAP_SPARES` (activo): un montón de memoria de subida vacío se libera tras 5 s sin uso, no al instante | Montones de 128 MB creados por el driver: 127–157 → 10–25 cada 30 s. Los fps no cambian de forma medible |

Herramientas nuevas para medir: `LARP_SETTINGS_LIVE=<archivo>` (cambiar opciones con el juego abierto, para A/B en
una sola partida), `LARP_SLOW_SUBMIT_MS`, `LARP_CPU_SAMPLE` y `LARP_STALL_SAMPLE` (muestreo de hilos en cada tirón).

Detalle técnico: [docs/MEJORAS-RUNNER-20261206.md](docs/MEJORAS-RUNNER-20261206.md) y
[docs/PRS-NOCHE-20261206.md](docs/PRS-NOCHE-20261206.md).

## Instalación y uso

Igual que Larp: estructura de carpetas, perfiles de VRAM, controles y solución de problemas están en la
documentación original, que se conserva: [docs/README-larp-original.md](docs/README-larp-original.md),
[docs/setup-and-quickstart.md](docs/setup-and-quickstart.md),
[docs/troubleshooting-and-crashes.md](docs/troubleshooting-and-crashes.md) y
[docs/environment-variables.md](docs/environment-variables.md).

Compilar:

```
cargo build --release -p larp
```

## Créditos y licencia

Todo el mérito del runner es de los autores de VIctory, Larp y el fork CNF y de quienes enviaron los PRs integrados;
la historia de git conserva su autoría. Este fork solo añade los cambios de la tabla.

Licencia **GPL-3.0-or-later**, la misma de Larp: ver [LICENSE](LICENSE). Puedes usar, modificar y redistribuir este
código bajo esa licencia, publicando también tu código fuente.
