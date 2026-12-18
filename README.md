# Kawarimi Cam

Aplicación de efectos de cámara creada con [Rune](https://github.com/anomalyco/rune), el framework
nativo de interfaz en Rust de los creadores de OpenCode.

La versión 0.1 incluye **dos efectos: el Jutsu de Sustitución (変わり身の術)** y el **Jutsu de
Clones de Sombra (影分身の術)**.

> Forma un sello con una sola mano visible —dedos índice y medio extendidos y juntos, anular y
> meñique flexionados— y mantenlo unos 0.35 s (si hay dos manos en cuadro, solo cuenta el sello
> de clones). Tras una nube de humo, un destello y una onda expansiva, desapareces: un tronco de
> madera (o el objeto de sustitución elegido) ocupa tu lugar y la cámara solo muestra la
> habitación detrás de ti.
>
> Cruza los dedos índice y medio de ambas manos formando una cruz (+) y mantenlos unos 0.4 s:
> copias tuyas aparecen entre humo hasta llenar la pantalla y todo estalla en una nube.

Todo se ejecuta en el dispositivo: la captura de cámara, los puntos de referencia de manos de
MediaPipe, el recorte de personas con MODNet, el reconocedor de sellos, la placa de fondo y el
compositor están hechos en Rust nativo + ONNX Runtime. Sin nube, sin navegador, sin Electron.

![Escena Kawarimi](screenshots/kawarimi.png)

## Ejecución

```bash
cd kawarimi-cam
cargo run -p kawarimi-cam             # live webcam (first camera, 640x480 @ 30 fps)
cargo run -p kawarimi-cam -- --demo   # animated demo feed, no webcam needed
```

En esta máquina Rune ya está compilado en `~/pc-agent/desktop/target`, así que la forma más rápida
de compilar es `./scripts/run.sh` (reutiliza ese directorio de destino cuando existe). Una primera
compilación independiente desde `crates.io` más el checkout local de Rune tarda unos minutos.

La aplicación enlaza con el checkout local de Rune en `~/pc-agent/rune-upstream` (dependencia por
ruta) y con sus forks incluidos en el repositorio (`../../pc-agent/rune-upstream/vendor/*` en el
`Cargo.toml` del espacio de trabajo). Para fijar la versión upstream, reemplaza esas rutas por
`rune = { git = "https://github.com/anomalyco/rune", rev = "<dev rev>" }` y copia la tabla
`[patch.crates-io]` de esa revisión.

### Teclas

| Tecla | Acción |
| --- | --- |
| `Space` | Activar el efecto de sustitución ahora |
| `C` | Invocar clones de sombra ahora |
| `R` | Recapturar la placa de fondo (cuenta atrás de 3 s: sal del encuadre) |
| `H` | Mostrar u ocultar la superposición del esqueleto de la mano |
| `M` | Activar o desactivar el espejo de la cámara |
| `,` | Abrir o cerrar el menú de ajustes |
| `Esc` | Abrir o cerrar el menú de ajustes |

La barra lateral ofrece los mismos controles y además un selector de sensibilidad del sello
(Fácil / Normal / Estricta). El botón Ajustes abre un menú de preferencias (con desplazamiento si el
contenido no cabe en la ventana) para el objeto de sustitución (Tronco / Barril / Caja / Roca /
Muñeco de entrenamiento / Imagen personalizada), el idioma de la interfaz (Español / English), el
espejo, el esqueleto de la mano, la sensibilidad del sello y la cámara virtual para reuniones; los
cambios se guardan automáticamente en `$XDG_CONFIG_HOME/kawarimi-cam/settings.json` (o
`~/.config/kawarimi-cam/settings.json`).

La sexta opción, **Imagen personalizada**, permite elegir una imagen PNG o JPG desde el menú de
ajustes con el selector nativo del sistema. La imagen se ajusta a un lienzo de 384×384 conservando
su proporción y se usa como objeto de sustitución; su ruta absoluta se guarda en `settings.json`
bajo la clave `"custom_image"` (junto con `"substitution_kind": "custom"`). La vista previa de la
tarjeta y el botón «Quitar imagen» se actualizan al instante; si el archivo falta o no es una
imagen válida se muestra el error en el menú y el efecto recurre al tronco como respaldo.

## Cámara virtual para reuniones

Kawarimi Cam puede exponer el video procesado como una cámara web virtual para Zoom, Google Meet,
Discord u otras aplicaciones de videollamada. Lo que ven los participantes remotos es el mismo feed
que se muestra en el escenario (con el efecto de sustitución o de clones cuando se activa con los
gestos de siempre); los efectos se disparan con las poses como de costumbre.

- **Orientación**: los participantes remotos reciben la imagen sin espejar. La vista previa local
  conserva el espejo de selfie si la opción «Espejar cámara» está activada.
- **Esqueleto de la mano**: si «Esqueleto de la mano» está activado, la superposición también se
  transmite. Desactívalo en Ajustes → Cámara y gesto si no quieres que aparezca en la reunión.
- **Requisitos**: `ffmpeg` instalado y disponible en `PATH`, y el módulo de kernel
  `v4l2loopback`. La aplicación debe permanecer abierta mientras dura la llamada; la ventana se
  puede minimizar.

### Activación

1. Abre **Ajustes → Cámara virtual** y activa el interruptor «Cámara virtual para reuniones». La
   preferencia se guarda en `settings.json` bajo la clave `"virtual_camera": true|false` (falso
   por defecto; los archivos antiguos sin la clave siguen siendo válidos).
2. La primera vez, carga el módulo `v4l2loopback` (ver abajo).
3. En Zoom, Meet o Discord elige **«Kawarimi Cam»** como cámara.

El estado se muestra en vivo en Ajustes y, cuando la transmisión está activa, aparece una insignia
verde «CÁMARA VIRTUAL» en la barra superior del escenario.

### Carga única de `v4l2loopback`

En la sección Cámara virtual, cuando no se encuentra el dispositivo, aparece el botón **«Cargar
módulo v4l2loopback»**: ejecuta `pkexec` para pedir tu contraseña mediante el agente de polkit y
carga el módulo con los parámetros correctos. También se puede hacer manualmente en una terminal:

```bash
sudo modprobe v4l2loopback video_nr=10 card_label="Kawarimi Cam" exclusive_caps=1
```

Para que el dispositivo siga existiendo después de reiniciar, crea el archivo
`/etc/modprobe.d/kawarimi-vcam.conf` con esta línea:

```
options v4l2loopback video_nr=10 card_label="Kawarimi Cam" exclusive_caps=1
```

La aplicación busca automáticamente el dispositivo de salida por su nombre de tarjeta
(`Kawarimi Cam`). Para forzar una ruta concreta (por ejemplo, durante pruebas) se puede definir
`KAWARIMI_VCAM_DEVICE=/dev/video10`.

### Diagnóstico

- **«No se encontró el dispositivo v4l2loopback»** (`no_device`): el módulo aún no está cargado o
  el dispositivo no existe. Usa el botón de carga o el comando manual; si el módulo ya estaba
  cargado con otros parámetros, descárgalo antes (`sudo modprobe -r v4l2loopback`) o elige otro
  `video_nr`.
- **«Error de la cámara virtual»**: `ffmpeg` falló al abrir, escribir o cerrar el dispositivo. El
  detalle (por ejemplo, `failed to spawn ffmpeg`, `ffmpeg exited (…status…)` o `ffmpeg write
  failed`) se muestra en el menú. Causas típicas: `ffmpeg` no instalado, dispositivo ocupado por
  otro proceso, permisos insuficientes sobre `/dev/videoN` (pertenencia al grupo `video`) o formato
  no admitido por el dispositivo. La aplicación reintenta automáticamente cada segundo mientras la
  opción esté activada; al desactivarla se detiene `ffmpeg`.
- Si una aplicación de reunión no ve la cámara recién creada, reiníciala para que vuelva a
  enumerar los dispositivos.

## Cómo funciona el efecto

1. **Puntos de referencia de manos** — `models/palm_detection_full_Nx3x192x192.onnx` detecta las
   palmas (decodificación SSD + NMS ponderado de MediaPipe) y
   `models/hand_landmark_full_Nx3x224x224.onnx` estima 21 puntos clave por mano. El port en Rust
   coincide 1:1 con el flujo de referencia en Python (mismos puntajes en las fotos de prueba de
   MediaPipe).
2. **Reconocedor de sellos** (`crates/kawarimi-core/src/gesture.rs`) — por cada mano evalúa:
   índice y medio extendidos, anular y meñique flexionados y los dos dedos extendidos *juntos*
   (brechas pequeñas entre puntas/DIP y dirección paralela). Un pestillo controla cuánto tiempo se
   mantiene el sello, se dispara una vez a los 0.35 s y solo se rearma cuando la mano se suelta.
   Una señal de victoria con los dedos separados o una mano abierta puntúan cerca de 0. El
   reconocedor de clones (`CloneSealTracker`) detecta además el sello de dos manos cruzadas en
   forma de +: exige ambas manos con índice y medio extendidos y sus paquetes de dedos cruzados,
   con un pestillo propio de 0.4 s. El sello de una sola mano solo se evalúa cuando hay
   exactamente una mano visible; con cero, dos o más manos en el encuadre el rastreador de
   sustitución decae con una entrada vacía y la superposición del esqueleto no se ilumina como si
   estuviera sellando, de modo que cada mitad de la cruz no dispara una sustitución.
3. **Placa de fondo** (`background.rs`) — el efecto necesita la habitación sin ti. El modelo fija
   automáticamente un fotograma de escena vacía y, si la aplicación se inicia con tu figura ya en
   el encuadre, lanza una vez la cuenta atrás de 3 s de `Recapturar fondo`: sal del encuadre y el
   primer fotograma vacío se fija como placa limpia. Hasta entonces recopila píxeles de fondo
   fuera de tu silueta. Si nunca se vio un píxel limpio (la cuenta atrás termina contigo todavía
   en el encuadre), la zona faltante se reconstruye con un relleno multiescala push-pull mezclado
   con una superficie de pared suave y robusta anclada a los colores reales del borde (corrección
   de Poisson) más grano de sensor emparejado: sin manchas oscuras de silueta ni franjas
   direccionales.
4. **Máscara de persona** (`models/modnet.onnx`, `matte.rs`) — el recorte de retrato con MODNet se
   ejecuta en su propio hilo con política de última llegada (`MatteService`) a 384 px de lado corto
   (~8 Hz), de modo que el compositor a 30 fps nunca espera por la máscara. La máscara se limpia de
   motas aisladas, se cierran los huecos y se expande unos píxeles con un borde suave difuminado
   (`Mask::cover_matte`) para que el cabello y los hombros desaparezcan sin artefactos.
5. **Compositor Kawarimi** (`effect.rs`, `sprites.rs`) — mientras el efecto está activo (2.45 s),
   la persona se reemplaza por la placa de fondo, el objeto de sustitución con sombreado cel de
   estilo anime (contorno de tinta, bandas planas de luz y sombra, anillos de crecimiento, emblema
   de hoja tallado, hojas brillantes) aparece con un rebote elástico y nubes de humo con
   sombreado cel, rayos de impacto, hojas, destellos, anillos de onda expansiva, un destello blanco
   y una breve sacudida de cámara refuerzan la sustitución. Al final, el objeto desaparece en una
   segunda nube de humo y la persona vuelve a aparecer con un fundido. Los cinco objetos
   integrados (Tronco, Barril, Caja, Roca, Muñeco de entrenamiento) se dibujan al inicio a partir
   de formas de distancia con signo; la Imagen personalizada se carga con `image` y se ajusta al
   mismo lienzo 384×384 (`crates/kawarimi-app/src/custom_image.rs`).
6. **Efecto de clones de sombra** (`clones.rs`) — el sello de dos manos dispara una línea de
   tiempo de 3.6 s: recortes de la persona aparecen uno tras otro en una grilla de 3×3 con
   pequeños estallidos de humo cel hasta llenar la pantalla, y luego todo estalla en una nube
   gigante que revela de nuevo la cámara en vivo. El botón «Invocar clones de sombra» y la tecla
   `C` permiten probar el efecto al instante.
7. **Interfaz de Rune** (`crates/kawarimi-app/src/ui.rs`) — `NativeSurface` muestra los
   fotogramas BGRA compuestos que empuja el hilo de trabajo; la barra lateral muestra los dos
   efectos (sustitución y clones), la placa de fondo limpia (miniatura + cobertura) y los
   controles.

## Escenas sin interfaz (herramientas de Rune)

Las compilaciones de depuración incluyen la CLI sin interfaz de Rune:

```bash
cargo run -p kawarimi-cam -- --list-scenes
# live, seal, kawarimi, setup, clones

cargo run -p kawarimi-cam -- --scene seal --snap /tmp/seal.png --scale 2
cargo run -p kawarimi-cam -- --scene kawarimi --snap /tmp/kawarimi.png --scale 2
cargo run -p kawarimi-cam -- --scene clones --snap /tmp/clones.png --scale 2
```

| Escena | Qué muestra |
| --- | --- |
| `live` | mano abierta, esqueleto cian, placa limpia fijada, efecto listo |
| `seal` | sello de dos dedos juntos, esqueleto ámbar, anillo y medidor al 68% de mantenimiento |
| `kawarimi` | efecto en t = 0.58 s: persona reemplazada por la habitación, objeto cel + nubes de humo + hojas |
| `setup` | superposición de cuenta atrás de recaptura ("sal del encuadre") antes de fijar una placa |
| `clones` | efecto de clones en t = 2.3 s: pantalla llena de copias entre humo, banner KAGE BUNSHIN! |

Los fotogramas provienen de una escena de demostración procedural determinista
(`crates/kawarimi-core/src/demo.rs`) compuesta con el puntuador de gestos y el compositor reales.

## Herramientas de línea de comandos

```bash
# Hand landmarks + seal features on photos (JSON per image)
cargo run -p kawarimi-cam -- --analyze fixtures/victory.jpg fixtures/woman_hands.jpg

# Full matting + effect on a still image (prints matte/bbox/anchor summary, writes PNG)
cargo run -p kawarimi-cam -- --probe-image fixtures/woman_hands.jpg --out /tmp/probe.png --t 0.58

# UI-less real camera run: full pipeline for 6 s, auto-triggers at 2.6 s, saves stills + stats
cargo run -p kawarimi-cam -- --capture /tmp/kawarimi-capture --seconds 6
```

`--capture` es la forma más rápida de comprobar el flujo real de la cámara web sin pantalla:
imprime estadísticas cada 600 ms (fps, manos, puntuación del sello, tiempo del efecto, estado de la
placa, cobertura de la máscara, tiempos de inferencia) y escribe `01_live.png`, `02_flash.png`,
`03_kawarimi.png`, `04_hold.png`, `05_fade.png` y `06_after.png` además de una línea con el
resumen JSON.

Ajuste de parámetros (variable de entorno): `KAWARIMI_SEG_SIDE` (lado corto de MODNet,
predeterminado 384). En la máquina de desarrollo el flujo con hilos funciona a unos 30-35 fps
estables (manos ~7-12 ms por fotograma en el bucle principal; MODNet ~110-130 ms por pasada en su
propio hilo, ~8 máscaras nuevas por segundo).

## Pruebas

```bash
cargo test -p kawarimi-core        # unit + real-model integration tests (~1 s, no Rune build)
cargo check -p kawarimi-cam        # compile the Rune app (reuses the shared target via scripts/run.sh)
```

Cobertura:

- `gesture`: manos sintéticas con sello, victoria, mano abierta y señalado; invariancia a
  relación de aspecto y escala, mantener → disparo único, tolerancia a parpadeos breves y rearme
  al soltar.
- `background`: autofijado en fotogramas vacíos, escenas con personas nunca se fijan, placa
  parcial al expirar la cuenta atrás, reutilización del historial entre fotogramas, degradado y
  grano reconstruidos, placa fijada congelada.
- `frame`: `cover_matte` elimina motas aisladas, cierra huecos y expande la silueta.
- `effect`: línea de tiempo (cobertura / alfa del tronco / escala), colocación del tronco anclada
  a la máscara, el compositor elimina a la persona y revela la placa, restaura el fotograma en
  vivo después, alternativa solo de tronco sin placa, decaimiento del destello y la sacudida.
- `sprites`: comprobación del sprite procedural del tronco con sombreado cel (cuerpo cálido
  opaco, contorno de tinta oscuro, banda de brillo, esquinas transparentes, cara de corte clara).
- `demo`: la mano de sello de la demo puntúa como sello, la mano abierta no, cordura del
  fotograma de habitación y la máscara.
- `tests/models.rs`: inferencia ONNX real sobre las fotos de prueba de MediaPipe (1/1/1/2 manos,
  señal de victoria rechazada frente a sello de demo aceptado, cobertura y determinismo de la
  máscara MODNet).
- Salida de `--analyze` sobre `fixtures/victory.jpg` (puntuación de sello 0.00),
  `fixtures/woman_hands.jpg` (2 manos, ambas 0.00) y el sello sintético (1.00).

## Estructura del proyecto

```
kawarimi-cam/
├── Cargo.toml                     workspace (core + app) + Rune vendor patches
├── models/                        embedded ONNX weights + licenses
├── fixtures/                      MediaPipe test photos for tests / --analyze
├── screenshots/                   rendered headless scenes
├── scripts/                       run.sh / snap.sh helpers
└── crates/
    ├── kawarimi-core/             no UI dependencies (fast to test)
    │   ├── src/frame.rs           RGB frames, soft mattes, bbox, blur, resize
    │   ├── src/draw.rs            premultiplied Canvas + SDF primitives, noise
    │   ├── src/hand.rs            landmarks, connections
    │   ├── src/models.rs          ORT hand pipeline (palm + landmark) & MODNet
    │   ├── src/matte.rs           latest-wins MODNet matte thread
    │   ├── src/gesture.rs         two-finger seal + two-hand clone seal trackers
    │   ├── src/background.rs      clean plate capture + push-pull/surface inpainting
    │   ├── src/effect.rs          substitution timeline, compositor, overlays
    │   ├── src/clones.rs          shadow-clones timeline (3×3 copies + smoke burst)
    │   ├── src/sprites.rs         procedural substitution sprites + custom image fitting
    │   ├── src/camera.rs          nokhwa webcam feed
    │   ├── src/demo.rs            procedural room + ninja + demo hand
    │   ├── src/demo_runtime.rs    animated --demo feed
    │   ├── src/engine.rs          per-frame pipeline (hands → matte → seal → effect)
    │   ├── src/vcam.rs            virtual camera service (ffmpeg → v4l2loopback)
    │   └── examples/              hand_probe, cam_probe, scene_probe, dump_sprites
    └── kawarimi-app/              Rune desktop app
        ├── src/main.rs            CLI, app wiring, --analyze, --probe-image
        ├── src/state.rs           UI state, HUD snapshot, lock-free controls
        ├── src/custom_image.rs    PNG/JPG upload loader → fitted 384×384 sprite
        ├── src/settings.rs        persisted preferences (JSON, incl. custom_image, virtual_camera)
        ├── src/i18n.rs            Spanish / English UI strings
        ├── src/scenes.rs          headless scene frames + HUD
        ├── src/worker.rs          camera/demo worker → NativeSurface + HUD
        └── src/ui.rs              Rune view (stage, HUD, sidebar)
```

## Notas y limitaciones

- La placa limpia es tan buena como el fotograma capturado: si estás en el encuadre cuando expira
  la cuenta atrás, la parte faltante se rellena con desenfoque en lugar de reconstruirse con
  limpieza.
- Los puntos de referencia de manos necesitan una mano razonablemente iluminada y sin oclusiones;
  el control de sensibilidad intercambia falsos positivos por estrictez.
- La versión 0.1 incluye deliberadamente un solo efecto (sustitución). El flujo está dividido en
  los módulos `gesture` → `effect` para poder añadir más sellos o efectos sin tocar la cámara ni
  la infraestructura de la interfaz.
- La compilación para Linux necesita `libxkbcommon0` y `libwayland-client0` en tiempo de ejecución
  (requisito de Rune).
- Consulta [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) para las licencias de modelos, fotos
  de prueba y bibliotecas.
