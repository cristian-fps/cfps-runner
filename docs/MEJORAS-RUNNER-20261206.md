# Mejoras del runner, 6 de diciembre de 2026

Rama `claude-prs-noche` (sin confirmar en git: falta la identidad de git en este PC). Binario instalado:
`%LOCALAPPDATA%\CNF-Larp\bin\larp-1.1.8-rtx3080-prs-keep.exe`, usado por `launch-1.1.8-rtx3080.ps1`
(copias del lanzador: `.bak-20261206-122113`, `.bak-20261206-keep`, `.bak-20261206-keep-all`).

## Qué se encontró (medido en la escena de salida, RTX 3080, 1080p, DLSS calidad, MVFG 3x)

- La GPU tarda ~37 ms por fotograma y **no depende de la calidad ni de la resolución**: DLSS equilibrado
  (−24 % de píxeles), sombras RT, GI, TAA, VRS, hierba, árboles, teselado y BVH no la mueven (±1 FPS).
- Depende del **número de dibujos**: ~2 µs fijos por dibujo (`lod_scale` 0.5 quitó 1.700 dibujos y 3,7 ms).
  El coste es del traductor (cada dibujo es un mesh shader con un prólogo grande de descriptores).
- Las marcas de tiempo de `LARP_CARD_TIMES` no inflan la medida (sin ellas, los mismos FPS).
- Los tirones de 0,3–3 s al entrar al mundo y al ver cosas nuevas eran **pipelines recreados en el primer dibujo**
  (`PipelineMake`/`PipelineWait` en el informe de tirones).
- Los saltos de 40–100 ms que quedan en el mundo son del envío al GPU: `texture_send`
  (re-hacer 1.000–5.000 descriptores de texturas por envío, ~6 µs cada uno, serializados por los candados del
  registro de texturas; y las operaciones de los mips, a veces creando texturas grandes).

## Opciones nuevas (variables de entorno)

| Variable | Qué hace | Estado |
|---|---|---|
| `LARP_KEEP_USED=1` | Anota en `pipelines\drawn-keys.txt` cada pipeline con el que se dibuja y, al arrancar, los crea y **conserva** en la espera del menú. Quita los tirones de 3 s al entrar. | Implementado |
| `LARP_KEEP_USED=all` | Crea y conserva **todos** los pipelines del juego (~89.000). Ningún tirón de pipeline en el mundo. ~16,5 GB de RAM y ~3,5 min de espera en el menú. | **Activo en el lanzador** |
| `LARP_SETTINGS_LIVE=<archivo>` | Aplica líneas `clave = valor` de ese archivo con el juego abierto, como el menú F10; una clave `LARP_…` cambia esa variable de entorno (para opciones que se leen en marcha, como `LARP_COPIES_ON_GRAPHICS`). Para medir en una sola partida. | Herramienta |
| `LARP_STALL_MS=<ms>` | El informe de tirones (`data\stalls.log`) avisa desde ese umbral (mín. 100) en lugar de 1 s. | Diagnóstico |
| `LARP_SLOW_SUBMIT_MS=<ms>` | Un envío más lento se escribe en el registro con su tiempo por fase, y `texture_send` con sus partes. | Diagnóstico |
| `LARP_POLL_SLEEP_US=<µs>` | Los `Sleep(1/2)` del juego duermen menos. No mejoró. | Apagado |
| `LARP_REFLEX_LIMIT_FPS=<n>` | Limitador por Reflex. El usuario no lo quiere. | Apagado |
| `LARP_MIRROR_DEDUP` (por defecto activo; `=0` lo apaga) | En cada envío rehace cada descriptor una sola vez (se rehace desde su estado actual: mismo resultado). Quita 0–30 % de repetidos; envíos lentos 18 → 9, `texture_send` lentos 47 → 30 en 2,5 min. | **Instalado** (copia: `prs-keep.exe.bak-20261206-predup`) |
| `LARP_PREMAKE_COPIES` (por defecto activo; `=0` lo apaga) | Al dibujar, la copia de un buffer colocado (que se crea en su primer uso, 4–21 ms) se busca **antes** de tomar el candado de la franja de descriptores. Antes, el envío esperaba esas franjas: hasta 74 ms de un salto de 85 ms. Retenciones largas 600 → 24; espera del envío en franjas → 0 ms; FPS 21,1 en la prueba (antes 19,2–19,7). | **Instalado** (copia: `prs-keep.exe.bak-20261206-prepremake`) |
| `LARP_COPIES_ON_GRAPHICS=1` | Las copias de buffers que van antes de un envío gráfico se graban al principio de sus propias listas en la cola gráfica, en vez de la cola de copias (si la cola de cómputo se usa, vuelve a la cola de copias y la cómputo espera a la gráfica). Quita la espera por la cola de copias (1,8 ms/fotograma de GPU parada), pero el A/B en una sola partida no mostró ganancia (cola de copias 21,6 / 22,2 FPS; gráfica 22,1 / 20,9). | Apagado |
| `LARP_PAR_TEXTURES=1` | Reparte en hilos los descriptores y texturas de un envío. No mejoró; probado otra vez tras `PREMAKE_COPIES`: peor (38 envíos lentos frente a ~17). | Apagado |

## Resultados

| Configuración | FPS base | Tirones en el mundo |
|---|---|---|
| Original 96b017d | 19,9 | pocos, pero 1–9 s con #998 en los PR |
| PR de GitHub sin #998 | ~22,5 | 0–1 > 250 ms; 3 s al entrar |
| + `KEEP_USED=1` | ~22 | sin los de 3 s al entrar |
| + `KEEP_USED=all` | ~20 (a confirmar) | **0 > 250 ms** en 3,5 min |

## Pendiente

- Confirmar si `KEEP_USED=all` cuesta FPS frente a `=1` (A/B en curso).
- Saltos de `texture_send`: la causa principal (franjas retenidas al crear copias de buffers) está corregida.
  El candado del registro (`texevents`) no influía (espera ~0 ms). Quedan: operaciones de mips que crean
  texturas grandes (hasta 100 ms con 34 operaciones) y algunos `SmallSend`/`Begin` lentos.
- El prólogo de descriptores de los mesh shaders del traductor (~2 µs por dibujo).

## Diagnóstico con `LARP_SLOW_SUBMIT_MS` (lo que dice el registro)

- `slow texture_send`: partes de mips (envío previo, lista, texturas creadas, ranuras rehechas) y del drenaje (descriptores, espera del candado del registro, y por parte: franja, retención, vista, liberación).
- `slot making held its stripe`: una creación de descriptor que retuvo su franja ≥ 4 ms, con su tipo de vista y partes (búsqueda de la copia del buffer, vista sobre ella).
- `title buffer table`: esperas ≥ 2 ms del candado de la tabla de buffers del título, y escrituras que lo retienen ≥ 2 ms.
- `slow small_send` / `slow small_and_heap_send` / `slow copy_send`: partes de la subida de buffers a la cola de copias.

Estado tras `PREMAKE_COPIES`: los `texture_send` de 20–40 ms que quedan son volumen constante (~4.500 descriptores a ~3 µs y ~3.000 operaciones de mips por envío), no esperas. Hubo saltos de `SmallSend` de 40–110 ms (todo en `copy_send_refs`) que no se repitieron en la partida siguiente; quedan instrumentados.

## Ruido de medida

Entre partidas la escena varía (9.000–12.800 dibujos) y los FPS con ella; dentro de una misma partida, con la misma configuración, las ventanas de 60 s varían ±0,5 FPS y más si cambia la escena. Solo un A/B alternado en una partida (`vivo.ps1 -Variants`, con `LARP_SETTINGS_LIVE` en `-ExtraEnv`) separa cambios de 1 FPS.

A/B en vivo de `LARP_PREMAKE_COPIES` (escena quieta, ventanas de 60 s): con 22,4 / 20,7 / 22,0 FPS (p99 70 / 91 / 84 ms), sin 21,5 / 21,2 FPS (p99 78 / 74 ms). Dentro del ruido: en una escena quieta casi todas las copias ya existen. Se mantiene por el mecanismo medido (quita las esperas de franja de hasta 74 ms al aparecer buffers nuevos), no por FPS. `LARP_PREMAKE_COPIES` y `LARP_MIRROR_DEDUP` se pueden cambiar en vivo (`crates/larp-gpu/src/live.rs`).

## Qué queda de los tirones (informe de tirones, umbral mínimo 100 ms)

- La mayoría: el hilo de envío está **entre envíos** ~100 ms, sin ninguna espera de la capa y con sus hilos ociosos: es tiempo de CPU del propio juego (lógica, streaming), no del camino de GPU de la capa.
- El resto: el relay espera a la GPU (`CardWait` ~100 ms): momentos limitados por GPU (~2 µs por dibujo del traductor).
- Ritmo entre presentaciones en el mundo: mediana ~43–47 ms, p95 ~55–65, p99 ~70–110 según escena.

Siguientes vías (más profundas): el coste por descriptor del drenaje (~3 µs, la mitad en `texevents::hold`), y el prólogo de descriptores de los mesh shaders en el traductor.

## Diagnóstico al caminar (1.1.8, `LARP_SLOW_SUBMIT_MS=25`, ruta junto a la casa)

Dos partidas, unos 3,5 min en el mundo cada una. Los envíos de más de 25 ms (los tirones de la capa) se reparten así:

- **El envío de copias se bloquea dentro de `ExecuteCommandLists` de la cola de copia.** Son de 21 a 56 ms para solo 8–200 copias (~3 MB). Conseguir la lista, grabarla y cerrarla cuesta 0 ms. La medición nueva en `copy_send_refs` muestra que, al empezar, la cola de copia no tiene señales pendientes (0) y que ninguna se alcanza durante el bloqueo. No es una cola de copia llena: la llamada queda retenida en el driver o el sistema, fuera de la capa. Fueron 22 casos en la primera partida y 3 en la segunda.
- **`texture_send`, manejo de mips, 20–60 ms en ráfagas al entrar texturas nuevas.** Unos dos tercios se van en crear las texturas (`hosted.texture`, ~4 µs por operación). Hacerlas en paralelo (`LARP_PAR_TEXTURES`) ya se probó y fue peor.
- **Arreglo aplicado:** la búsqueda de texturas ya vistas en `mips: the handles' copies` era lineal por operación, cuadrática con 3.000–8.000 operaciones. Ahora usa un índice (`HashMap`). La parte que no es crear texturas bajó de ~1,5–2,1 µs a ~1,1–1,3 µs por operación, entre 1 y 7 ms menos por ráfaga. El resultado es el mismo y solo cambia el coste de CPU. Instalado el 2026-12-06 como `larp-1.1.8-rtx3080-mipindex.exe`. El anterior, `larp-1.1.8-rtx3080-prs-keep.exe`, sigue en `bin`, y el lanzador previo está en `launch-1.1.8-rtx3080.ps1.bak-20261206-220246-prs-keep`.

El clic de captura del ratón no capturó en ninguna de las dos partidas (71 giros saltados), así que la ruta solo dio toques de W/S. Queda pendiente revisarlo.

## `LARP_PREMAKE_MIP_TEXTURES`: texturas de mips hechas por adelantado (encendido por defecto, se puede cambiar en vivo)

Al encolar operaciones de mips (`crate::mips::queue`, `exchange` y el camino de texturas cargadas), las texturas de host que aún no existen se mandan a un hilo propio ("larp mip textures"). Ese hilo las crea antes del envío. Cada textura se crea una sola vez (`Hosted::texture` es un once-cell): si el envío llega antes, la crea él o espera a la que ya está en curso. Lo que cambia es dónde se hace el trabajo, no cuánto se hace.

Se midió en cuatro partidas nuevas alternadas, con la ruta junto a la casa (pasos W/S y giros de cámara), 2 min de medida cada una:

| | apagado 1 | encendido 1 | apagado 2 | encendido 2 |
|---|---|---|---|---|
| envíos de más de 25 ms | 29 | 10 | 26 | 6 |
| tiempo total de esos envíos | 1.353 ms | 380 ms | 1.363 ms | 248 ms |
| peor envío | 131 ms | 51 ms | 320 ms | 65 ms |
| creación de texturas dentro del envío | 501 ms | 36 ms | 659 ms | 0 ms |
| fps medios | 24,1 | 22,4 | 20,7 | 21,3 |

Los FPS medios están dentro del ruido. Los errores y avisos del registro son los mismos en todas las partidas.

En una A/B en vivo anterior apareció una vez un envío de 338 ms con solo 15 operaciones: esperaba una textura que estaba creando el hilo. Parece el crecimiento de un heap, que ocurre igual sin el hilo. No se repitió en estas cuatro partidas.

El 2026-12-06 se instaló `larp-1.1.8-rtx3080-premip.exe`, que lleva también el índice de mips. El lanzador anterior está en `launch-1.1.8-rtx3080.ps1.bak-20261206-224253-mipindex`.

Otros hallazgos:
- La captura del ratón con Larp 1.1.8 recorta el cursor a la ventana del juego, no a 1×1. `vivo.ps1` ahora da por capturado cualquier recorte menor que el escritorio, y los giros vuelven a funcionar.
- El registro dice "shader replacement skipped on NVIDIA 616.x driver to avoid compiler OOM (#249)": con este driver la carpeta `shader-replace` no se usa.
- Algunos `ExecuteCommandLists` de la cola gráfica también se bloquean ~38 ms sin trabajo propio. Encaja con un bloqueo del driver o del sistema compartido con la creación de recursos y heaps.

## Estabilidad de lo que se ve: cola de presentación propia (`LARP_PRESENT_QUEUE=1`)

**Medida nueva.** La línea `frame generation pacing`, cada 5 s, da los tiempos entre las imágenes presentadas (generadas y del juego): mediana, p95, p99, máximo, el cambio de una a la siguiente, las descartadas y las mostradas tarde. Se toman en el momento de la llamada a `Present`.

**Problema.** Con MVFG 3x a ~20 fps base, el ritmo de salida era muy irregular: el cambio medio entre una imagen y la siguiente era de ~17–18 ms, con una imagen ideal cada 16,7 ms. Había dos causas:
1. Las copias y los `Present` de las imágenes generadas iban a la cola gráfica, detrás del fotograma siguiente del juego (~40 ms de GPU).
2. El desplazamiento por "hecho" (`pace_from_made`) tenía tope y la imagen del juego salía tarde en el 40–60 % de los fotogramas, pegada a la siguiente.

`LARP_FG_STEP_SCALE` (0,8–1,0) apenas cambiaba nada.

**Cambio** (`host.rs`, `dlssfg.rs`):
- Cola DIRECT de prioridad alta. La swap chain se crea sobre ella y solo ella escribe los búferes de la swap chain.
- El camino normal del juego compone su imagen en una textura propia en la cola gráfica (`Presenter::staging`). La cola de presentación espera a la gráfica (`present_behind_graphics`), copia esa textura al búfer y presenta. Escribir el búfer desde la cola gráfica provocaba que se quitara el dispositivo (0x887A002B).
- Las imágenes generadas se copian y presentan en la cola de presentación. Antes esperan solo a las listas de generación (`run_present`), no al resto del juego.
- Hay dos juegos de imágenes que se turnan por fotograma (`pictures_alt`, `set`). Así las imágenes pendientes de un fotograma no se sobrescriben con la generación del siguiente. Solo se vacía lo pendiente del juego que se va a reescribir (`catch_up_set`).
- Cada imagen se programa desde `present + lead`, donde `lead` es el tiempo medido hasta que la tarjeta termina la primera imagen generada (media suavizada), y siempre detrás de lo que aún espera.
- La generación en la cola gráfica espera a las copias de presentación ya enviadas (`graphics_behind_present`).
- Las vallas de la cola de presentación se señalan bajo un candado para que su valor solo suba.

**Resultado.** Cuatro partidas alternadas, ruta junto a la casa, 2 min de medida cada una:

| | cola propia 1 | normal 1 | cola propia 2 | normal 2 |
|---|---|---|---|---|
| tiempo entre imágenes, mediana / p95 / p99 | 16,7 / 24,1 / 35,4 ms | 14,0 / 38,1 / 44,2 ms | 16,7 / 23,1 / 30,6 ms | 13,9 / 36,8 / 40,9 ms |
| cambio entre imágenes seguidas, mediana / p95 | 2,8 / 14,5 ms | 18,1 / 36,3 ms | 2,5 / 11,6 ms | 17,8 / 35,0 ms |
| imágenes del juego mostradas tarde | 1 % | 60 % | 1 % | 59 % |
| imágenes descartadas | 8 | 58 | 14 | 40 |
| fps base | 20,1 | 20,3 | 21,0 | 21,1 |

- Los fps base no cambian. El tiempo de GPU por fotograma sube ~1,5 ms.
- El hueco máximo puntual fue algo mayor (242 y 186 ms frente a 152 y 125). Queda por revisar.
- No se quitó el dispositivo en ninguna partida (con DRED activado en las pruebas).
- Las bandas de color de las capturas también aparecen sin el cambio.

**Limitación de la medida:** los tiempos son de la llamada a `Present` en la CPU. Con la cola propia se acercan a lo que se ve, porque la copia solo espera a la generación, pero no es una medida de la pantalla (no se usó PresentMon).

Se instaló el 2026-12-06: `larp-1.1.8-rtx3080-pq2.exe` y `$env:LARP_PRESENT_QUEUE = '1'` en el lanzador. Copia del lanzador anterior: `launch-1.1.8-rtx3080.ps1.bak-20261206-235044-premip`. Con `0` vuelve el comportamiento anterior.

## Más fps: dónde se va el fotograma (7 dic 2026)

Mediciones en la casa de aparición, ruta corta, ejecutable `pq2` (sin cambios instalados en esta ronda).

- **Tarjeta**: en juego va a 1.875–1.890 MHz, 100 % ocupada, 220–230 W de 296 W, PCIe 4.0 x16; sin límite de potencia ni de temperatura (`nvidia-smi`, motivos 0x600). Nada de la tarjeta frena.
- **Tiempo de GPU por fotograma** (~43 ms en 1.700 tipos de trabajo): ningún sombreador domina (el mayor, 1,4 ms). Construcciones de estructuras de trazado de rayos: 2,2–2,5 ms.
- **Trazado de rayos**: censo de construcciones por banderas: ~300 actualizaciones (refit, banderas 0x2b) por fotograma y ~30 construcciones completas; ya van en un solo lote sin barreras entre ellas. Probado no escribir el tamaño compactado de las actualizaciones que el título no pidió (A/B alternado, 4 ejecuciones): 2,19/2,28 ms contra 2,28/2,25 ms; sin efecto. Descartado y retirado.
- **Huecos de la tarjeta** (la columna «parada» de `vivo.ps1`, 8–12 ms por fotograma): el título graba sus dibujos repartidos por todo el fotograma (~300 por ms) y envía casi todo al final; la tarjeta espera.
- **CPU** (muestreador nuevo, `LARP_CPU_SAMPLE=<inicio s>,<segundos>[,<ms>]`, en `larp-loader/src/stacks.rs`; escribe las pilas en `%TEMP%\larp-cpu-<pid>.txt`): los 8 hilos que graban dibujos están 37,5 % trabajando, ~60 % dormidos en esperas del propio título (sus trabajadores sin trabajo) y solo ~3 % esperando cerrojos de la capa (`heapfeed::written` 1 %, `descriptor::staged_record` 1 %, `global_table_bound_gfx` 0,7 %). La capa no es el cuello: acortar `draw::State::bind`/`table_lists` o partir el cerrojo del montón alimentado daría poco.
- **Otros procesos**: ningún otro usa la GPU. SignalRGB gasta ~37 % de un núcleo (CPU sobrada, efecto pequeño). Revisión de mineros (xmrig, configuraciones, inicio, tareas, puertos): nada.

Conclusión: sin bajar calidad, lo que queda de fps está en el trabajo de la tarjeta y en cómo el título reparte su grabación; las palancas de la capa probadas no mueven la media.
