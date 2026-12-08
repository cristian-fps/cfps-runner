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

## Cambios frente a Larp 1.1.8

Todo medido en el mismo PC (RTX 3080 10 GB, Ryzen 9 5900X, 32 GB, 1080p, DLSS calidad, MVFG 3x), en la misma
escena (la casa del inicio). Los fps son los del fotograma real del juego, sin contar los generados.

**fps, con honestidad:** los arreglos de fidelidad y estabilidad no tienen pérdida medible (~21–24 fps con y sin
generación de fotogramas, dentro del ruido de ±1–2 fps). El juego va limitado por la GPU (~35 ms de GPU en
~45 ms por fotograma), así que quitar trabajo de la CPU o del driver no sube los fps por sí solo.

### Rendimiento y tirones

| Cambio | Efecto medido |
|---|---|
| PRs de la comunidad integrados (#936, #966, #967, #995, #996, #998, #1065, #1067, #1070) y envíos a GPU sin diagnósticos ni asignaciones por lista | Base de 19,9 → ~22,5 fps |
| `LARP_KEEP_USED=all`: crea y conserva todos los pipelines en la espera del menú | Tirones de 0,3–3 s al entrar al mundo y al ver cosas nuevas: **0 tirones > 250 ms** en 3,5 min (cuesta ~16,5 GB de RAM y ~3,5 min de espera en el menú) |
| `LARP_PREMAKE_COPIES` (activo): la copia de un buffer se prepara antes de tomar el candado de descriptores | Retenciones largas 600 → 24; 19,2–19,7 → 21,1 fps en su prueba |
| `LARP_MIRROR_DEDUP` (activo): cada descriptor se rehace una vez por envío | Envíos lentos 18 → 9 en 2,5 min |
| `LARP_PREMAKE_MIP_TEXTURES` (activo): texturas de mips hechas por adelantado en un hilo propio | Menos saltos de `texture_send` |
| `LARP_PRESENT_QUEUE=1`: cola de presentación propia y doble juego de imágenes para el generador de fotogramas | Imagen más estable con MVFG |
| `LARP_HEAP_SPARES` (activo): un montón de memoria de subida vacío se libera tras 5 s sin uso, no al instante | Montones de 128 MB creados por el driver: 127–157 → 10–25 cada 30 s. Los fps no cambian de forma medible |
| `LARP_RESOURCE_POOL` (**apagado** por defecto): reutiliza las copias en la tarjeta de los «buffer objects» del juego en vez de crearlas y destruirlas | Reutiliza el 75–90 %; tiempo de creación en el driver 0,55–1,3 → 0,14–0,69 s cada 30 s. Sin ganancia de fps demostrable (A/B con y sin generación de fotogramas), por eso queda apagado |

### Fidelidad (arreglos portados de Larp upstream)

| Cambio | Efecto |
|---|---|
| Sombras de luces locales como en consola en tarjetas de 32 carriles ([larpcity/larp@a813d79](https://github.com/larpcity/larp/commit/a813d790490fde9cd384376fd92dccf3abd5dd4d)) | Sin los bloques de 16×16 píxeles en las sombras locales (NVIDIA) |
| Formas wave32 exactas para 9 pases de reflejos, sondas y sombras ([larpcity/larp@3782be1](https://github.com/larpcity/larp/commit/3782be1c21e4f02f2048c3287594381c0a71ef5e), PR #1691) | Sin los reflejos e iluminación «cuadrados» en NVIDIA |
| Orden fijo de los samplers estáticos en NVIDIA ([larpcity/larp@3a4c0c7](https://github.com/larpcity/larp/commit/3a4c0c7829b8d07d7fb9cdcdf45763f685686468), #1858) | Sin sombras del sol cuadradas al volver a arrancar con la caché de pipelines |
| HDR10 con resolución propia ([larpcity/larp@0271a2a](https://github.com/larpcity/larp/commit/0271a2a76b244bcfa385109c499373a5ccdaa9a7), #1146) | Con `LARP_HDR=1` y otra resolución, el HDR se activa en vez de verse lavado |
| Caché acotada para el arreglo de reflejos | De 19.069 shaders, solo cambian 12 (comprobado traduciéndolos todos con el traductor de antes y de después): solo esos se retraducen. Sin esto, la primera partida tras actualizar se quedaba ~5 h en el menú. Medido: menú en ~2 min y mundo en 35 s con la caché existente |

### Estabilidad

| Cambio | Efecto |
|---|---|
| Generación de fotogramas: una espera vencida (más de 2 s) ya no se toma como si la GPU hubiese terminado | Al apagarla o al cambiar el tamaño no se liberan recursos que la tarjeta aún usa |
| Generación de fotogramas: una lista enviada cuyo `Signal` falla cuenta como enviada | No se reutiliza ni se libera lo que la tarjeta podría seguir leyendo |
| Generación de fotogramas: una imagen atrasada espera solo la generación de su propio juego de imágenes | No espera la del fotograma siguiente |
| Texturas de mips hechas por adelantado: cola acotada (64 lotes) y sin repetidas | Sin crecimiento sin límite en ráfagas de texturas nuevas; si se llena, se crean como antes (misma calidad) |
| Cambiar ajustes en partida: la memoria del grupo de alias que el juego suelta en cada reinicio de fotogramas se saca de la VRAM (`Evict`) unos fotogramas después | Antes, cada cambio de DLSS, GI, reflejos o sombras dejaba ~630 MB ocupados; al 2.º o 3.º cambio la 3080 se quedaba sin VRAM y caía a ~3 fps (o se cerraba). Ahora, en 20 min con generación de fotogramas 3x y 6 cambios (DLSS, GI, reflejos): 21–25 fps reales, VRAM estable en ~8,5 GB y sin cierres. `LARP_ALIAS_EVICT=0` lo desactiva |

Prueba de estabilidad: 15 min en el mundo apagando y encendiendo la generación de fotogramas 4 veces, sin cierres.

### Ajustes del juego (F10) para una tarjeta de 10 GB

Medido arrancando el juego ya con cada configuración (no solo cambiándola en vivo: en vivo la VRAM sube menos y
engaña), con la cámara girando en la casa del inicio. La VRAM es lo que manda en una 3080 de 10 GB: por encima de
~9,3 GB el juego cae a 3–15 fps.

| Configuración | VRAM | fps reales | Resultado |
|---|---|---|---|
| DLSS calidad, MVFG 3x, luz/GI/reflejos/sombras en alto, resto en medio | 8,4–8,5 GB | 21,7–23,5 | bien |
| Lo anterior + partículas, teselado, pelaje, POM, sombras alfa y de hierba y árboles en **alto** | 8,55 GB | 21,2–21,4 | **recomendada** |
| … + luz, GI, reflejos, SSS, BVH y ciclo horario en **ultra** | 8,8 GB | 18–20 | cuesta ~2 fps |
| … + sombras del sol, locales y suaves en **ultra** | 9,8 GB | ~15 | no cabe |
| Todo en ultra (agua, volumétricos, coches HD 8…) | 9,9 GB | ~3 | no cabe |

El espejo y el streaming de texturas se quedan en medio: en alto suben la VRAM al arrancar. Bajar ajustes no sube
los fps de forma apreciable (la GPU no va limitada por la calidad); solo el modo de DLSS los mueve.

### Identificador del PC y ajustes rápidos en el primer inicio

Cada arranque escribe en el registro una línea con el tipo de PC, para que cualquier informe diga en qué se midió:

```
pc             nvidia-rtx-10gb: NVIDIA GeForce RTX 3080, 10051 MB VRAM; AMD Ryzen 9 5900X 12-Core Processor; 32 GB RAM
```

En el **primer inicio** (cuando aún no existe `settings.ini`), el runner escribe los ajustes medidos para ese tipo
de tarjeta en lugar de los del juego por defecto:

| Tipo de PC | Ajustes del primer inicio |
|---|---|
| NVIDIA RTX con 10 GB o más | La configuración recomendada de arriba (DLSS calidad, MVFG 3x, Reflex boost, calidad en alto, espejo y streaming de texturas en medio) |
| NVIDIA RTX con 8 GB | Solo DLSS calidad (sin generación de fotogramas, que cuesta ~1 GB de VRAM). No medido |
| Resto (AMD, Intel, GTX…) | Los del juego, sin cambios: no hay perfil medido |

Después todo se cambia como siempre con F10. `LARP_NO_FIRST_START_TUNE=1` deja los valores del juego. Si tienes
otro tipo de PC y mides tus ajustes, tu informe sirve para añadir su perfil.

### Comparación con Xbox Series X

| | Xbox Series X (consola) | Este fork en RTX 3080 + Ryzen 9 5900X |
|---|---|---|
| Resolución interna | ~1440p | 720p (1080p con DLSS calidad) |
| Fotogramas reales | 30 fps la mayor parte del tiempo; ~20–22 en escenas muy cargadas | 21–23 fps en la casa del inicio |
| Imágenes en pantalla | 30 (VRR a 120 Hz suaviza las caídas) | ~65 con MVFG 3x (la latencia sigue siendo la de un fotograma real) |
| Estabilidad | — | Sin cierres en 45 min; cambiar ajustes en partida ya no hunde los fps |

Con honestidad: hoy la consola sigue por delante en fotogramas reales y en resolución; el PC ofrece más imágenes
por segundo gracias a la generación de fotogramas. Datos de la consola según los resúmenes publicados del análisis
de Digital Foundry (p. ej. [PlayDay](https://playday.one/2026/11/25/gta-6-on-xbox-series-x-holds-30fps-better-than-ps5-says-digital-foundry/),
[GGRecon](https://www.ggrecon.com/articles/gta-6-resolution-every-console/)); no son mediciones propias.

### Resistencia: 45 min en el mundo, sin generación de fotogramas

Build de `74374a5`, 1080p, DLSS calidad, generación de fotogramas apagada, cámara girando sin parar en la casa del
inicio, 5 tramos de 9 min (con `LARP_D3D12_DRED=1`, que encarece algo la GPU):

| Tramo | fps | GPU ms/fotograma | p95 ms entre imágenes |
|---|---|---|---|
| 0–9 min | 20,8 | 40,6 | 60,2 |
| 9–18 min | 21,5 | 41,0 | 58,1 |
| 18–27 min | 21,7 | 41,2 | 58,0 |
| 27–36 min | 21,6 | 41,3 | 58,1 |
| 36–45 min | 21,4 | 41,7 | 59,7 |

**0 cierres en 45 min**, con el proceso vivo al final. Antes de eso hubo 2 cierres `0x887A0005`, a los 46 y a los
10 min: el «shader heap» del driver de NVIDIA seguía en sus 512 MiB por defecto para el ejecutable renombrado (ver
[Si se cierra con 0x887A0005](#si-se-cierra-con-0x887a0005)). DRED confirmó que la retirada venía de fuera de las
listas de comandos.

| | | |
|---|---|---|
| ![Reflejos al atardecer](docs/capturas/resistencia-45min-vista-1.jpg) | ![Sombras y reflejos en el muelle](docs/capturas/resistencia-45min-vista-2.jpg) | ![Exterior de la casa](docs/capturas/resistencia-45min-vista-3.jpg) |

Capturas al final de la prueba, en la misma sesión (generación apagada; el contador de fps del overlay es el del
fotograma real).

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

### Si se cierra con 0x887A0005

En NVIDIA, la causa más común es el «shader heap» del driver, que por defecto tiene 512 MiB. `nv-profile` lo sube a
2048 MiB (o a 1024 en tarjetas de 8 GB) en un perfil propio del driver. **El perfil va por nombre de ejecutable**:
si renombras el exe (como hace este fork, `larp-1.1.8-rtx3080-pq2.exe`), ejecuta la orden con ese exe y añade con
`--exe` cualquier otro nombre que uses. Una vez, desde un PowerShell de **administrador**:

```powershell
& "<carpeta de Larp>\bin\larp-1.1.8-rtx3080-pq2.exe" nv-profile --mb 2048 --exe otro-nombre.exe
```

Sin `--mb` (y sin administrador) muestra el tamaño de cada exe; `nv-profile --remove` borra el perfil. Si el
juego se cierra con el heap a 512 MiB, la línea del error lo dice con el nombre exacto del exe.

## Créditos y licencia

Todo el mérito del runner es de los autores de VIctory, Larp y el fork CNF y de quienes enviaron los PRs integrados;
la historia de git conserva su autoría. Los arreglos de fidelidad portados son de sus autores en
[larpcity/larp](https://github.com/larpcity/larp) (enlazados arriba, con su commit). Este fork solo añade los cambios
de las tablas.

Licencia **GPL-3.0-or-later**, la misma de Larp: ver [LICENSE](LICENSE). Puedes usar, modificar y redistribuir este
código bajo esa licencia, publicando también tu código fuente.
