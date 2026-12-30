# Master Rack: cómo funciona (notas de diseño)

Resumen de la versión 2 del Master Rack de OpenRB-F38: DSP nuevo, ventana nueva, archivos
`.rbr` y exportación. Complementa a `docs/master_rack_dsp.md` (la especificación original). **Si
los dos difieren, manda este documento.**

## 1. Regla de oro

El motor original de ReBirth es la prioridad y no se toca. El rack es un proceso *posterior*:

- **Bypass** (el estado por defecto de toda canción): la salida es la del motor original, bit
  a bit, sin latencia. Vale para el sonido en vivo y para la exportación.
- **Activo**: el audio ya renderizado por el motor pasa por el rack ("sonido moderno"). Nunca se
  procesan los canales ni los efectos internos del motor. Lo único que el rack le pide al motor
  es dar aparte una máquina que tiene un cable en su salida (task-275, `docs/modular_rack.md` 13).

## 2. Qué se guarda y dónde

| Archivo | Contenido | Cuándo |
|---|---|---|
| `NOMBRE.rbs` | La canción, en el formato original de ReBirth. **Nunca cambia.** | Siempre que se guarda |
| `NOMBRE.rbr` | El preset del rack ("ReBirth Rack"), texto TOML | Siempre que se guarda, **activo o en bypass** (task-220), salvo una canción que nunca usó el rack |

Reglas:

- Al **guardar** una canción (Guardar o Guardar como) se escribe `NOMBRE.rbr` en la misma
  carpeta y con el mismo nombre (`Path::with_extension("rbr")`, igual en Windows y Linux) con el
  rack como está, **activo o en bypass** (decisión task-219, el usuario, 2026-12-17; task-220): el
  archivo lleva `active = true` o `active = false`.
- **Solo no se escribe nada** cuando el rack está en bypass, es igual al rack por defecto
  (`rack_file::default_rack`, con los trims por defecto) y no existe ya un `NOMBRE.rbr`: una
  canción que nunca usó el rack no recibe archivo. Si el `NOMBRE.rbr` existe, **siempre se
  reescribe**, así nunca guarda un estado más viejo que la canción (`App::save_rack_beside`).
- **Un `.rbr` que no se pudo leer se guarda como copia antes de escribir encima** (task-284;
  `orb-ui/src/rbr_keep.rs`): una versión más nueva, un error de edición, demasiado grande, no
  UTF-8 o un error de E/S. Vale para Guardar, Guardar como (también sobre el nombre de otra
  canción) y `Save .rbr…`; la app nunca borra un `.rbr`. Al guardar se mira **el archivo que
  está**: se lee y, si no se puede (o si esta sesión no lo pudo leer, aunque ahora sí: un error
  pasajero o un arreglo a mano que la app no cargó), primero se copia byte por byte a
  `NOMBRE.rbr.bak`, o `.bak2` … `.bak99` si ya hay uno (nunca se sobrescribe; una copia idéntica
  se reutiliza). Si la copia no se puede hacer, el `.rbr` no se toca: la canción se guarda y el
  mensaje dice que el rack no (la canción queda modificada). Todo `.rbr`, con copia o sin ella,
  se escribe como la canción (`session::write_file`: un archivo temporal que se renombra
  encima), así que un disco lleno no deja medio rack; como en la canción, un enlace simbólico
  queda reemplazado por un archivo. El mensaje al abrir avisa de la copia y el de guardar la
  nombra.
- Un `.rbr` leído **con avisos** (claves o valores ignorados, cables o módulos descartados,
  valores recortados) se reescribe sin copia y **lo ignorado se pierde**; solo se conservan los
  módulos de terceros que faltan y sus controles desconocidos.
- **Toda edición del rack marca la canción como modificada** (decisión task-272, task-274), y
  cerrar la app, File > New, abrir otra canción o importar una de AI Song preguntan antes. Cuenta
  todo lo que el `.rbr` guardaría: perillas, interruptores, POWER, presets del rack y de un
  módulo, Load `.rbr`, módulos agregados, movidos o quitados, cables de audio y CV, trims y
  colores. No cuenta lo que es solo vista o ajuste de la ventana (textura, zoom, FLIP RACK,
  CABLES ANIM, la columna de módulos, la vista y el modo de los medidores, la banda de EQ
  elegida, "Keep in list"), ni un control movido por un LFO (su ajuste no cambia). No se marca
  control por control: se compara el texto `.rbr` del rack con el del último cargado o guardado
  (`RackMark`, `masterrack/mark.rs`), así un control nuevo que se guarde queda cubierto; el
  texto solo se arma cuando el rack cambió y la canción aún no está modificada. Abrir una
  canción (con cualquier versión de `.rbr`), File > New y Guardar la dejan sin modificar. Una
  vez marcada, volver una perilla a su valor no quita la marca.
- **El botón Save de la ventana del rack escribe un archivo de preset; no guarda el rack de la
  canción.** El rack de la canción solo se guarda al guardar la canción (`NOMBRE.rbr`), así que
  después de ese Save la app sigue preguntando.
- Si el `NOMBRE.rbr` no se puede escribir, la canción (ya guardada) queda modificada. Si se
  había elegido Save en la pregunta, la acción pendiente (abrir, New, la demo, importar o
  cerrar) **no se hace**, y un mensaje de error nombra el archivo y lo dice. Don't Save la hace
  sin guardar el rack.
- Al **abrir** una canción con un `NOMBRE.rbr` válido se carga el rack entero y su estado: activo
  o en bypass, como se guardó (en bypass, con sus módulos, cables, trims y ajustes; la barra de
  estado dice "in bypass"). Sin `NOMBRE.rbr` el rack es el de por defecto (bypass). Un `.rbr`
  roto no impide abrir la canción: suena en bypass y la barra de estado explica el motivo.
- Un `.rbr` sin la clave `active` (versiones 1 y 2, o una versión 3 escrita antes de task-220) se
  carga **activo**, como antes.
- **Cuando cambia la canción y no hay rack guardado para ella** (File > New, abrir una canción
  sin `NOMBRE.rbr`, o con uno roto) el rack vuelve a su **estado por defecto** (task-215, el
  usuario, 2026-12-15), no conserva el de la canción anterior, sin preguntar aunque tuviera
  cambios sin guardar. El estado por defecto es uno solo (`rack_file::default_rack`,
  `App::reset_rack` en menu.rs, el mismo del arranque de la app) y vale para **todo el rack
  modular**: bypass, el *patch* por defecto sin copias, sin cables de CV, todos los controles de
  los cuatro bancos en su valor por defecto y los trims de todas las instancias en 50 % (el
  estado de una instalación nueva). **Los dos LFO de ORB-LFO2000 están encendidos** (task-266,
  como en los presets de fábrica y en uno recién añadido): sin cables de CV no mueven nada y el
  audio es el mismo bit a bit. Un `.rbr` que los diga apagados, o sin tabla `lfo`, carga con
  ellos apagados. Lo que estuviera en la mano (un módulo arrastrado, la punta de un cable) se
  suelta. Se conservan las preferencias de ventana (textura, zoom, animación de cables), los
  presets de la sesión ("Keep in list") y si la columna de módulos se ve. Después se manda al
  reproductor.
- **El `.rbr` guarda el rack entero** (task-207, versión 3): el *patch* (módulos en orden,
  copias, cables de audio), los ajustes de cada copia (`RackSettings::banks`), los cables de CV
  entre instancias y los trims de todas las instancias (`rack_file::read_rack` /
  `write_rack`). Lo usan las cuatro rutas: el `NOMBRE.rbr` al abrir la canción, el que se
  escribe al guardarla con el rack encendido, `Load .rbr…` y `Save .rbr…`. Las entradas malas o
  descartadas se siguen contando y la barra de estado lo dice (`CableReport`).
- Un error al escribir el `.rbr` no impide guardar la canción (solo se avisa en la barra de
  estado).
- Los mismos archivos sirven de **presets manuales**: en la ventana del rack, `Load .rbr…` y
  `Save .rbr…` abren el navegador de archivos (modos `OpenRack` y `SaveRack`). `Save` guarda el
  estado (`active`). Cargar un `.rbr` enciende el rack, como los presets, salvo que el archivo
  diga `active = false`: entonces carga en bypass y la barra de estado lo dice. Los presets de
  fábrica y los de la lista ("Keep in list", solo durante la sesión) conviven con esto.

### Formato `.rbr`

TOML con `format = "OpenRB-F38 Master Rack"` y `version = 1` (la versión 2 va abajo), una tabla por etapa
(`sub_clean`, `eq` con `eq.bands`, `stereo`, `vinyl`, `bitcrush`, `saturation`, `compressor`,
`limiter`; `vinyl.cartridge` es `moving_magnet`, `moving_coil`, `ceramic` o `shellac`,
`bitcrush.mode` es `bitcrush`, `high_crush` o `sine_crush`, y un preset sin la tabla `vinyl`,
`bitcrush`, `rotary` o `classcomp` deja esa unidad apagada; `rotary.fast` es la palanca
SLOW/FAST, `rotary.auto_s` el AUTO en segundos (0 apagado), `classcomp.ratio = 100` es ∞:1 y
`classcomp.key` es `mix`, `tr808` o `tr909`; `classcomp.key_in = true`, que se escribe solo si es
así, pone el selector en IN y deja en `key` la posición a la que vuelve, task-283). `active` no
se guarda en las versiones 1 y 2: un preset cargado está encendido (la versión 3 sí lo guarda,
task-220). El lector parte de los valores por defecto (una clave que falta los conserva), limita
cada número al rango de su control (un archivo editado a mano no puede sacar el rack de rango) e
ignora los `NaN`. Una versión mayor que la que conoce la app se rechaza con un mensaje. Código:
`crates/orb-cli/src/rack_file.rs` (con tests; desde task-252 en la biblioteca de orb-cli, que
`orb render` usará; `orb-ui` la reexporta en `rack_file.rs`).

**Lo que no se lee tal cual se cuenta (task-221)** en `rack_file::CableReport` y la barra de
estado lo dice una vez por carga, entre paréntesis tras `Master Rack preset loaded`. Lo que se
lee no cambia. Además de los módulos, cables y trims descartados o limitados (abajo):

- `N value(s) clamped`: un número de un control fuera de rango (también el TRIM de MASTER IN por
  encima de +3 dB de un archivo de antes de task-265, y un `compressor.release_ms` por debajo de
  −1 o entre 0 y 10; de −1 a 0 es el release automático y no cuenta).
- `N invalid value(s) ignored`: un valor de tipo equivocado, un número que no es finito, una
  banda de EQ pasada la sexta o un **nombre de color desconocido** (se lee como automático, pero
  se cuenta: al volver a guardar se pierde). El color se cuenta solo en un cable enchufado, una
  vez por cable: un cable descartado ya cuenta como descartado. En las tablas `[[audio]]` de un
  archivo sin `rack`, que no se leen, no se cuenta nada (aunque un color válido ahí se sigue
  aplicando al cable de fábrica con los mismos extremos, como antes).
- `N unknown key(s) ignored`: una clave o tabla que la app no conoce (`eq#5`, `eq#1`, un error
  de escritura), incluida la tabla de una copia en un archivo sin `rack`. Con `rack`, la tabla
  de un módulo que no está en él sigue contando como módulo descartado.

Las claves que la app conoce nunca cuentan como desconocidas, aunque la versión del archivo no
las lea (`active`, `lfo`, `[[cv]]` en las versiones viejas, `[[audio]]` sin `rack`). Los archivos
escritos por versiones anteriores y los presets de fábrica cargan sin contar nada
(`rack_file/check/fixtures`, escritos por los escritores de e15db0c, 5d980eb, b1170b3, b1cb187 y
513b67a). Código: `rack_file/check.rs`.

### Formato `.rbr`, versión 2 (ORB-LFO2000 y cables CV, task-197)

La versión 2 (la actual es la 3, abajo) añade la tabla `lfo` y el arreglo de tablas `[[cv]]`.

```toml
format = "OpenRB-F38 Master Rack"
version = 2
# ...las tablas de la versión 1...

[lfo]
cross = 0.0              # LFO2 -> LFO1 RATE, -1 a 1
[lfo.lfo1]               # y [lfo.lfo2]
on = true
rate_hz = 1.0            # 0,01 a 30
sync = false
division = 13            # índice de SYNC_DIVISIONS, 0 a 23 (13 = 1/4)
waveform = "sine"        # sine, triangle, saw_up, saw_down, square, random_step, random_smooth
level = 1.0              # 0 a 1
phase_deg = 0.0          # 0 a 360
shuffle = 0.0            # 0 a 0,75
lag = 0.0                # 0 a 1

[[cv]]                   # un cable por tabla, en el orden de las salidas
from = "lfo1.out1"       # la salida
to = "eq.band3.freq"     # la clave del registro de parámetros (3b)
trim = 0.5               # -1 a 1

[cv_trim]                # opcional (task-196): las perillas de trim de las entradas
"eq.band3.freq" = 0.25   # que no están en 50 %, por clave del registro
"vinyl.wow" = -0.5
```

- **Claves de las 17 salidas** (`CvOutput::key`, estables): `lfo1.out1` a `lfo1.out4` y
  `lfo1.inv1` a `lfo1.inv4` (normales e invertidas del LFO 1), `lfo2.out1`..`lfo2.out4` y
  `lfo2.inv1`..`lfo2.inv4` (LFO 2), y `sum` (LFO 1 + LFO 2). `to` es la clave de un control del
  registro (`ParamId::key`, sección 3b); `active` y `cables` no son destinos.
- **Versión 1**: un archivo sin la tabla `lfo` ni cables carga con **los dos LFO apagados** (`on
  = false`) y sin cables, así que suena igual que antes. Un archivo de versión 2 sin tabla `lfo`
  también los deja apagados (como cualquier unidad sin su tabla); con la tabla, una clave que
  falta conserva el valor por defecto (`on = true`). Un orb anterior (que lee hasta la versión 2)
  rechaza un archivo de versión 3 con el error `the preset is version 3; this app reads up to
  2`; la versión actual lee hasta la 3 y rechaza una mayor o menor que 1.
- **Cables que no se pueden enchufar** se descartan al leer: una clave `from` o `to` desconocida,
  un `trim` que no es un número, una salida o un control que ya tiene cable (vale el primero del
  archivo). Un `trim` fuera de −1..1 se limita y el cable se queda. Un `trim` que falta vale
  0,5 (`CV_DEFAULT_TRIM`). La barra de estado dice cuántos: `Master Rack preset loaded: RUTA (2
  CV cables dropped, 1 trim clamped)` (`rack_file::CableReport`, `read_report`). Un `waveform`
  desconocido rechaza el archivo, como un cartucho o un modo desconocidos.
- **Trims de las entradas** (`cv_trim`, task-196; la decisión task-191: el trim es la perilla
  de la entrada, 50 % por defecto). La tabla opcional guarda, por clave del registro, el trim
  de cada entrada que no está en 50 %, tenga cable o no (`rack_file::CvTrims`,
  `cv_trims_to_value` / `cv_trims_from_value`). Sin la tabla todas las entradas quedan en 50 %.
  Al leer se aplican las mismas reglas: un valor fuera de −1..1 se limita (cuenta en
  `clamped`), una clave que no es un control (o `active`) o un valor que no es un número se
  descarta y se cuenta (`CableReport::trims_dropped`: `3 CV trims dropped` en la barra de
  estado). El trim de un cable es el de su entrada: al escribir, el de cada cable va también a
  `cv_trim`, y al leer, si el cable y la tabla difieren, gana el del cable.
- **Los ajustes de la app** (`ui.toml`, `settings.rs`) **no guardan nada del rack** salvo sus
  preferencias de ventana (`rack_texture`, `rack_zoom`, `rack_cable_anim`). Desde task-215
  (decisión del usuario) el rack arranca como el *patch* por defecto, sin cables de CV, con
  los trims en 50 % y los dos LFO encendidos (task-266); el cableado solo se conserva en el
  `.rbr` de una canción guardada con el rack activo o en uno guardado a mano. Un `ui.toml` de antes con
  `rack_lfo`, `rack_cv` o `rack_cv_trim` se lee sin error, esas claves se ignoran y
  desaparecen en la siguiente escritura.

### Formato `.rbr`, versión 4 (SUB CLEAN dentro de ORB-EQ1, task-235)

El escritor escribe `version = 4` (decisión task-234, 2026-12-18) para un rack sin módulos de
terceros; con ellos escribe la 5 (abajo). Es la versión 3 de abajo sin el módulo `sub_clean`: SUB CLEAN es la etapa de
entrada de cada ORB-EQ1, una tabla `sub_clean` (`enabled`, `cutoff_hz`) dentro de la del EQ
(`[eq.sub_clean]`, `["eq#2".sub_clean]`), y sus entradas CV son `eq.sub_clean.enabled` y
`eq.sub_clean.cutoff_hz` (`eq#2.sub_clean.cutoff_hz`). Un lector de la versión 3 la rechaza
(perdería los SUB CLEAN). Las versiones 1 a 3 se leen con el mismo sonido, convertidas antes
(`rack_file/migrate.rs`, `docs/modular_rack.md` 8.1): sin `rack`, la tabla `sub_clean` es la
del EQ #1; con `rack`, un SUB CLEAN que entra directo a un EQ se funde en él, y cualquier otro
pasa a ser, en su lugar, una copia de ORB-EQ1 con el EQ apagado (exactamente transparente) y
ese SUB CLEAN; los demás EQ quedan con SUB CLEAN apagado; los cables y trims CV lo siguen. Si
las cuatro copias del EQ están ocupadas, ese SUB CLEAN se descarta y se cuenta (decisión del
usuario, task-236, 2026-12-19). SUB CLEAN viene encendido a 25 Hz en el EQ del rack por
defecto y en cada copia nueva del EQ (task-236).

### Formato `.rbr`, versión 5 (módulos de terceros, task-252)

Un rack con algún módulo de terceros se escribe como `version = 5`; sin ninguno, como la 4, byte
por byte igual que antes. Todo lo de la 4 sigue, y además (`docs/third_party_modules.md` 5,
con un ejemplo):

- en `rack`, claves de instancia `proveedor.nombre` y `proveedor.nombre#2`;
- una tabla por instancia: `name`, `module_version`, `inputs`, `outputs`, `active` y
  `[...controls]` (un valor por control, en su unidad; un paso por nombre);
- `[[audio]]` hacia sus puertos (`<instancia>.<puerto>`), y `[[cv]]` y `[cv_trim]` hacia sus
  controles (`<instancia>.<control>`, o `.active`).

**Módulo que falta** (no instalado, con errores, de otra versión mayor, sin un puerto cableado o
con una latencia que ya no cabe): deja pasar el audio sin latencia, y su tabla, claves
desconocidas incluidas, sus cables y sus trims se guardan tal como se leyeron. La barra de estado
dice `1 module not installed: acme.tapedelay 1.2.0`. **Misma versión mayor** (en 0.x, el mismo
0.x): funciona; un control que la versión instalada no tiene se conserva y se cuenta
(`N unknown control(s) kept`), y un valor fuera de rango o un paso desconocido se conserva
mientras no se mueva el control. La app todavía no busca módulos instalados (task-253): para ella
todos faltan, y en el rack se ven como una placa con su nombre y `NOT INSTALLED`.

Un módulo que falta tiene como máximo 4 entradas, 2 salidas y 64 controles; si nada nombra una
salida, tiene `out`. Un cable CV guardado aparte (control sin jack) se escribe al final de `cv`; si
su salida de LFO recibe otro cable, el archivo se guarda sin él y la barra de estado lo dice.

Una app anterior **rechaza** el archivo (`the preset is version 5; this app reads up to 4`) y la
canción suena con el rack en bypass; si esa app guarda la canción, sobrescribe el `NOMBRE.rbr`
que no pudo leer y se pierden los módulos (desde task-284 guarda antes una copia `.bak`,
sección 2). El lector acepta como máximo 4 MiB.

### Formato `.rbr`, versión 3 (el *patch* modular, task-206)

La versión 3 añadía el *patch* (`docs/modular_rack.md` 3 y 8):

```toml
format = "OpenRB-F38 Master Rack"
version = 3
active = true                      # false: el rack se guardó en bypass (task-220)
input_trim_db = 0.0                # MASTER IN
input_pad = false                  # MASTER IN: PAD (task-268); sin la clave, apagado
rack = ["lfo", "sub_clean", "eq", "splitter", "vinyl", "eq#2", "mixer", "limiter"]

[eq]                               # instancia #1: la tabla de la versión 2
enabled = true
["eq#2"]                           # instancia #2: las mismas claves
output_db = -2.0
[mixer]                            # ch1..ch4 con level_db (-60 a 6) y pan (-1 a 1)
ch1 = { level_db = 0.0, pan = 0.0 }
# ...una tabla por instancia de `rack` (el Splitter no tiene), [lfo], ["lfo#2"]...

[[audio]]                          # un cable por tabla: <instancia>.<puerto>
from = "master_in.mix"
to = "sub_clean.in"
# puertos: master_in.mix|key808|key909, master_out.in, <m>.in, <m>.out,
#          splitter.out_a|out_b, mixer.in1..in4,
#          machine_303a.out, machine_303b.out, machine_808.out, machine_909.out (task-275),
#          classcomp.key_in (task-283; una app anterior descarta ese cable con su aviso)

[[cv]]                             # claves con instancia en from y to
from = "lfo#2.lfo1.out1"
to = "eq#2.band3.freq"
trim = 0.5
[cv_trim]
"eq#2.band3.freq" = 0.5
```

- **`rack`** lista los módulos movibles de arriba abajo por clave de instancia (`eq`, `eq#2`,
  `splitter`, `mixer#3`; `eq#1` se lee como `eq`, se escribe `eq`). Una entrada desconocida,
  repetida, de un módulo fijo, con instancia mayor que 4 o pasada la 24 se descarta y se
  cuenta (`modules_dropped`); una tabla de una instancia que no está en `rack` se ignora y se
  cuenta igual.
- **`audio` ausente**: cadena en serie en el orden de `rack` de `master_in.mix` a
  `master_out.in`, saltando ORB-LFO2000. **Presente** (aunque vacío): exactamente esos cables;
  uno con puerto desconocido, módulo que no está, puerto ya ocupado o que cierra un ciclo se
  descarta y se cuenta (`audio_dropped`; vale el primero del archivo).
- **Versión 1 o 2 o sin `rack`**: el *patch* por defecto con las tablas como los ajustes de la
  instancia #1: suena igual que antes de m-9 (test
  `older_files_and_the_factory_presets_load_as_the_default_patch`, que incluye los presets de
  fábrica: son el *patch* por defecto con los ajustes del banco 1, y se guardan con el
  escritor de la versión 3).
- Los números se limitan a su rango, un `NaN` se ignora, una versión mayor que 5 se rechaza;
  los cables de CV cuyo ORB-LFO2000 o cuyo destino no está en el *patch* se descartan. Los
  cables de CV entre instancias van en la memoria de 68 huecos de `RackSettings::cv`
  (docs/modular_rack.md 7.3). La UI lee y escribe el rack entero con `read_rack` /
  `write_rack` (task-207).
- Código: `orb-cli/src/rack_file.rs` (`to_text_rack`, `from_text_rack`, `read_rack`,
  `write_rack`, `RackCvTrims`; con módulos de terceros `from_text_with`, `to_text_with`,
  `RackModules`), tests en el mismo archivo y en `rack_file/ext/tests.rs`.

## 3. Cadena de señal (`crates/orb-engine/src/master_rack.rs`)

1. **Trim de entrada** −24 a +3 dB, 0 por defecto (task-265; antes ±12 dB; un `.rbr` con más de +3
   se carga como +3, los demás valores igual).
2. **Sub Clean**: pasa-altos de 24 dB/oct a 20–40 Hz.
3. **ORB-EQ1, EQ paramétrico de 6 bandas**: pasa-altos y pasa-bajos opcionales (12 o 24 dB/oct) → banda 1
   shelf grave, bandas 2–5 campanas, banda 6 shelf agudo → ganancia de salida del EQ. Cada banda
   tiene frecuencia (20 Hz–20 kHz), ganancia (±12 dB), Q (0,3–10; en los shelves es el Q del
   shelf), activa/inactiva y **a qué señal actúa: Estéreo, Mid o Side**. Las bandas estéreo se
   aplican primero (izquierda/derecha); luego las Mid/Side en el dominio M/S. Un filtro RBJ por
   banda; la curva de la ventana usa exactamente los mismos filtros que el audio.
4. **Estéreo**: ancho 0–200 % y *bass mono* (24 dB/oct sobre la señal Side, así que lo que hay
   debajo del cruce es mono de verdad y una señal mono pasa intacta).
5. **ORB-Vinyl, simulador de vinilo** (apagado por defecto, también con el rack encendido; task-189):
   - *Wow y flutter*: una línea de retardo de 192 muestras leída con interpolación Hermite de 4
     puntos. El wow va a la velocidad de giro del disco (33⅓ rpm: 0,556 Hz; 45 rpm: 0,75 Hz),
     hasta ±1,2 % de afinación (unos 20 cents), con una deriva lenta de 0,13 Hz que lo hace
     irregular; el flutter mezcla 6,2 Hz (70 %) y 10,7 Hz (30 %), hasta 0,6 %, y el desgaste le
     suma un cuarto de ese rango. Las perillas siguen una curva de potencia 1,5: ajuste fino abajo,
     disco mareado arriba. (La primera versión llegaba solo a 0,3 % y 0,1 %, y casi no se oía.) La señal seca se lee del mismo retardo, así que
     la mezcla no hace filtro peine.
   - *Ruido del disco*, de un generador xorshift64* con **semilla fija** (dos renders iguales dan
     las mismas muestras; `reset` vuelve a la semilla): crackle (clics con decaimiento de
     0,35–0,85 ms, nivel al cubo para que haya pocos grandes, 2 a 120 por segundo según DENSITY,
     repartidos entre los dos canales), hiss (blanco con pasa-altos a 2 kHz, independiente por
     canal) y rumble (blanco con pasa-bajos de 24 dB/oct a 40 Hz, mono: es el motor).
   - *Cápsula*: el ruido se suma a la señal antes de la cápsula, que colorea las dos cosas:
     pasa-altos, campana de resonancia, pasa-bajos (12 dB/oct) y saturación `tanh(g x)/g`.
     MM 25 Hz–15 kHz, +1,5 dB a 2,5 kHz; MC 20 Hz–19 kHz, +2 dB a 9 kHz; cerámica 120 Hz–7 kHz,
     +5 dB a 1,5 kHz y más grano; shellac 78 300 Hz–5 kHz, +3 dB a 1,8 kHz y el doble de ruido.
   - *WEAR*: más ruido y clics más largos, el pasa-bajos baja hasta un 55 %, más flutter y
     saturación.
   - *Transporte*: el disco gira y suena solo mientras la canción toca
     (`MasterRack::transport_playing`, que el reproductor pone en cada llamada; un render
     offline lo deja en `true`). Al parar, el ruido y la modulación se apagan en unos 150 ms.
   - *MIX* seco/húmedo suavizado. `meters.vinyl_turn` dice en qué punto de la vuelta está el
     disco, para el disco que gira en la ventana.
6. **F38-BCSH, bitcrusher** (apagado por defecto, también con el rack encendido): retención de
   muestra (*sample and hold*) a la frecuencia de RATE (44,1 kHz a 1 kHz, curva exponencial;
   un acumulador de fase, así que admite frecuencias que no dividen 44,1 kHz) y cuantización a
   2^BITS escalones (1 a 16 bits, continuo). Tres modos: *Bitcrush* (escalera dura sobre toda la
   señal), *High Crush* (solo lo que queda por encima de un cruce de un polo a 250 Hz: graves
   limpios; las dos bandas suman exactamente la entrada) y *Sine Crush* (escalera redondeada
   `x - sin(2πx/paso)·paso/2π`, continua, con menos armónicos ásperos). MIX seco/húmedo y LEVEL
   (−24 a +6 dB) suavizados. `meters.crush_peak` alimenta el display de LEDs de la ventana.
6b. **ORB-Rotary, altavoz rotativo** (apagado por defecto; `master_rack/rotary.rs`): la suma
   mono pasa por un previo de válvula (DRIVE 0–100 %, hasta +30 dB en SMOOTH con `tanh`, +40 dB
   en CRUNCH con `tanh` sesgado y bloqueo de DC; nivel normalizado a −10 dBFS) y un cruce
   Linkwitz-Riley de 24 dB/oct (X-OVER 200–2000 Hz) entre el tambor (graves) y la bocina
   (agudos). Cada rotor gira con inercia propia hacia su velocidad (bocina 0,8 / 6,8 vueltas/s,
   τ 0,7 s; tambor 0,7 / 5,9 vueltas/s, τ 3,5 s, en sentido contrario); ACCEL TRIM escala las
   τ ×2 a ×0,5, SLOW TRIM y FAST TRIM multiplican cada velocidad por `trim_factor`: de ×0,1
   (−90 %) a ×1 en décadas por debajo del centro (lo fino queda en lo lento) y de ×1 a ×√2
   (+41 %) por encima (la primera versión llegaba solo a −29 %). AUTO (`auto_s`: 0 apagado, o
   5–30 s) cambia solo entre SLOW y FAST: cada vez espera su tiempo ± hasta 1 s al azar
   (`AUTO_JITTER_S`, xorshift con semilla fija, así un render sale igual siempre), parte de la
   posición de la palanca y, mientras corre, la palanca de la UI lo sigue y no se puede pulsar
   (`meters.rotary_fast`); al apagarlo la palanca queda donde la dejó. STOP los deja frenar hasta
   parar. Dos micrófonos virtuales (L/R, separados 180° de cerca y 90° de lejos con MIC
   DISTANCE) toman cada rotor con Doppler (línea de retardo Hermite, ±20 muestras la bocina y ±6
   el tambor por DOPPLER) y modulación de amplitud (más profunda de cerca). BLEND tambor ↔
   bocina, DRY/WET y VOLUME (−24 a +12 dB) suavizados. El retardo medio es `ROTARY_DELAY` (40
   muestras) y la señal seca se retrasa lo mismo, así que la mezcla no hace peine.
   `meters.rotary_horn` / `rotary_drum` dan el giro para la ventana.
7. **Saturación** cinta/transformador: tanh con antiderivada (ADAA, sin aliasing), asimetría
   para armónicos pares ("warmth"), compensación de nivel (subir el drive agrega armónicos pero
   no volumen), bloqueo de DC, mezcla seco/húmedo.
   - *Suavizado de DRIVE y WARMTH* (task-269, `Saturator`): las dos perillas se deslizan con un
     polo de 10 ms, como las ganancias del rack, pero a un paso cada 32 muestras
     (`CURVE_BLOCK`), porque calcular una curva cuesta 64 `tanh`; dentro del paso la salida
     cruza en línea recta de la curva en uso a la siguiente. Cada curva lleva **su propia
     historia ADAA**: la antiderivada de la muestra anterior se recalcula con la curva nueva.
     Antes se restaban antiderivadas de dos curvas distintas, `(F2(x) − F1(x1)) / (x − x1)`,
     y como `x − x1` es chico salía un pico de una muestra en cada movimiento (los
     "chasquiditos"). Al llegar al valor de la perilla (a menos de 0,0001) queda una sola curva
     ya calculada, y la salida es bit a bit la de siempre. La rejilla de 32 muestras es del
     módulo: con cables el resultado no depende del tamaño de las llamadas.
   - *Encendido*: ACTIVE, y DRIVE al pasar por 0 (hasta 0,01 el efecto está apagado), hacen un
     fundido de 10 ms (`OnFade`, 441 muestras, curva `t²(3 − 2t)`) entre seco y húmedo; al
     encender desde apagado del todo la historia y el bloqueo de DC arrancan limpios. El ACTIVE
     de ORB-VCA200 y el de ORB-ClassComp usan el mismo fundido.
   - *Costo* por bloque de 32 muestras, medido (`master_rack/moving.rs`): quieto 1,6 µs (antes
     2,4), moviéndose 3,9 µs (antes 2,5; 0,5 % del tiempo real), apagado 0,2 µs (antes 1,0).
8. **ORB-VCA200, compresor de bus tipo VCA** (`ORB-VCA200  (VCA BUS COMPRESSOR)` en la placa,
   task-271; las claves siguen siendo `compressor.*`; la perilla de la frecuencia del sidechain
   es `SC FREQ`; a su derecha, la fila de LEDs GAIN REDUCTION, 1 dB por segmento hasta 15 dB,
   encendida de derecha a izquierda, `masterrack/gr_meter.rs`): detector en dB, rodilla blanda
   (0–12 dB), release automático dependiente del programa (valor negativo = auto), sidechain
   pasa-altos con frecuencia ajustable (20–300 Hz), make-up y mezcla paralela.
8b. **ORB-ClassComp, compresor estéreo con sidechain** (apagado por defecto;
   `master_rack/classcomp.rs`): INPUT GAIN ±12 dB, THRESHOLD −36–0 dB, SOFT KNEE (rodilla de
   12 dB o dura), RATIO 1:1 a ∞:1 (la perilla marca 1:1, 2:1, 4:1, 16:1 e ∞:1, logarítmica entre
   marcas; 100 se lee ∞:1, pendiente 1), ATTACK 0,1–100 ms, RELEASE 10–1000 ms con ADAPT RELEASE
   (de la mitad a tres veces el release según la compresión sostenida), OUTPUT GAIN −12 a
   +24 dB. Detector de pico estéreo enlazado en dB, sin latencia. **Sidechain**: la llave
   (`classcomp.key`) es la mezcla misma (MIX) o el canal entero del **TR-808** o del **TR-909**
   (todos sus instrumentos, después de sus inserts y antes del fader, el paneo y el envío; así
   un canal bajado a cero sigue mandando). El motor copia ese bus en cada bloque
   (`Frame::key`, canales 2 y 3) y `Engine::render_keyed` lo escribe cuadro a cuadro con la
   salida, por el mismo bloque sobrante, en buffers de quien llama: el reproductor tiene los
   suyos de 1024 cuadros (8 KB) y la exportación los del tamaño de su trozo; el motor solo guarda
   el bloque sobrante de la llave (512 B), no dos buffers de 16384 cuadros (131 KB por motor).
   Copiarlo no cambia ninguna cuenta de la mezcla
   (el golden test sigue byte a byte). El reproductor lo pasa al rack
   (`process_stereo_keyed`) y la exportación también (`export_keyed`, `render_keyed`,
   `process_interleaved_*_keyed`). En el rack la llave se retrasa lo mismo que el audio antes del
   compresor (vinilo y ORB-Rotary), así queda en tiempo. La luz ACTIVE se enciende con 808 o 909;
   HPF pasa la llave por un pasa-altos de 12 dB/oct a 120 Hz (`CLASSCOMP_KEY_HZ`) y SOLO saca la
   llave para escucharla. `meters.classcomp_gr_db` alimenta el medidor GAIN. Costo: dos búferes
   de 16384 floats más por `Engine` (131 KB).
   **KEY IN** (task-283, `docs/modular_rack.md` 15): segunda entrada estéreo, atrás, para la llave.
   Toma el cable de cualquier salida y alimenta solo al detector: no se oye, salvo con SOLO. El
   selector tiene una cuarta posición, **IN** (`key_in`): enchufar un cable la elige, sacarlo
   vuelve a la de antes (`key`) y se puede girar a mano mientras tanto. En IN sin cable el
   compresor no oye nada y no comprime, y la placa dice NO CABLE donde está la luz ACTIVE. HPF y
   SOLO valen igual, en estéreo. Una máquina que solo llega a un KEY IN sigue en la mezcla de
   ReBirth (luz MASTER). El CV de KEY recorre MIX, 808 y 909, y en IN no hace nada.
   *Ejemplo*: `AUDIO OUT` de 303 A a KEY IN, ACTIVE, RATIO 4:1 y THRESHOLD hacia abajo hasta que
   el medidor GAIN siga las notas: la mezcla, con la 303 adentro, baja con cada nota. Desde
   `AUDIO OUT` de la 808 la llave es la 808 limpia, con su nivel y su mute; con KEY en 808, el
   canal con sus insertos y sin su fader.
9. **ORB-LIMAX, limitador "lookahead" / maximizer**: 64 muestras de anticipación, ganancia suavizada (sin
   escalones), estimación de *true peak* con interpolación 4x (techo en dBTP; opcional) y techo
   de salida entre –3 y –0,1 dB.
10. **Medidores**: pico de entrada y salida, reducción de ganancia del compresor y del limitador,
   sonoridad momentánea y de corto plazo (LUFS, K-weighting BS.1770, 100 ms/3 s) y correlación
   de fase.

**Módulos (task-203, `master_rack/modules.rs`).** Cada unidad es un módulo
(`docs/modular_rack.md` sección 1) que guarda su estado, sus suavizadores, su cebado y los
parámetros con que calculó sus filtros: los fijos `MasterInModule` (el trim y el pico IN, punto
1) y `MetersModule` (punto 10), y los movibles `LfoModule`, `EqModule` (con SUB CLEAN en su
entrada desde task-235; `SubCleanModule` ya no existe),
`StereoModule`, `VinylModule`, `BitcrushModule`, `RotaryModule`, `SaturationModule`,
`CompressorModule`, `ClassCompModule` (con la línea de la llave) y `LimiterModule`, con el
*trait* `RackModule`. `MasterRack::run` corre el *patch* por defecto (`DEFAULT_PATCH`, el orden
de esta lista) en trozos de hasta `SLICE` = 32 muestras: MASTER IN, los diez módulos de audio
despachados con un `match` sobre `ModuleKind` (dos búferes f64 que se alternan), METERS y
MASTER OUT, que guarda los `f32`. Da las mismas muestras y medidores, bit a bit, que la cadena
fija de main `e4fcb4f`: lo prueba `master_rack/equivalence.rs` contra la copia congelada
`master_rack/legacy/` (200 escenarios de 3 s y 40 exportaciones). Desde task-269 y task-270 los
controles que en la copia congelada chasquean y en el rack ya no (`HELD` y las bandas de
ORB-EQ1: los de la tabla de «Controles sin clics») toman una posición al azar por escenario y se
quedan quietos; los demás se siguen moviendo.

El PAD de MASTER IN (task-268) resta 10 dB al destino del suavizado del TRIM (una sola
ganancia, antes del medidor IN y sin tocar las salidas KEY): conmutarlo suena como un salto del
TRIM de 10 dB, sin clic, y apagado no cambia ningún bit.

**Controles sin clics (task-269 y task-270).** Mover un control mientras suena no chasquea, y con
los controles quietos cada muestra es la de siempre. Los niveles y mezclas (TRIM, MIX, MAKE-UP y
similares, BLEND y MIC DISTANCE) se suavizan por muestra con un polo; en un salto grande de una
ganancia ese polo deja una esquina leve (la mayor, el OUTPUT de ORB-EQ1: 0,0046 en el tono y
0,010 en la mezcla, contra 0,2 a 4 de los clics que había). Los demás:

| Unidad | Controles | Cómo |
|---|---|---|
| ORB-EQ1 | FREQ, GAIN y Q de las bandas; FREQ de los cortes; CUTOFF de SUB CLEAN | el filtro se desliza (`Filter`) |
| ORB-EQ1 | ACTIVE; SUB CLEAN; cortes y su pendiente (la segunda sección); banda encendida, su GAIN al pasar por 0 dB (a menos de 0,01 dB está fuera) y su Estéreo-Mid-Side (sale de una señal y entra en la otra) | fundido de 10 ms (`OnFade`, `Section`) |
| STEREO | ACTIVE, BASS MONO; su frecuencia | fundido; el filtro se desliza |
| ORB-Vinyl | cartucho, WEAR | sus tres filtros y su ganancia se deslizan |
| ORB-Vinyl | WOW, FLUTTER, 45 RPM | la profundidad del retardo se desliza en unos 0,1 s: se oye la aguja acomodarse, no un salto |
| F38-BCSH | ACTIVE, MODE | fundido; al cambiar de modo corren los dos 10 ms |
| ORB-Rotary | DRIVE, CRUNCH; X-OVER | la ganancia se desliza y CRUNCH se funde; el filtro se desliza |
| ORB-ClassComp | SOLO; con SOLO puesto, KEY y HPF | fundido entre la mezcla y la llave, y entre la llave vieja y la nueva (solo en lo que se oye: el detector cambia en el acto) |
| ORB-LIMAX | CEILING, la cantidad de SOFT CLIP; SOFT CLIP | se deslizan (el recorte de seguridad usa el techo de cuando la muestra entró); fundido |
| ORB-Vinyl, ORB-Rotary, ORB-LIMAX | ACTIVE a mano | cruce de 10 ms entre las dos latencias, sin hueco (`Crossing`, abajo en Latencia) |

- *Deslizar* (`master_rack/glide.rs`) son dos polos de 5 ms seguidos: uno solo deja una esquina
  al empezar que se mide. `Filter`, quieto, es el bicuadrático de siempre bit a bit; mientras se
  mueve corre en forma directa 1, cuyo estado son las últimas entradas y salidas y vale para
  cualquier coeficiente. La frecuencia y Q van en logaritmo y la ganancia en dB, a un paso cada
  32 muestras de una rejilla propia, con los coeficientes en línea recta dentro del paso.
- *Fundir*: un filtro o una unidad que está fuera no gasta nada, y al volver arranca desde la
  señal del momento. Un interruptor dado vuelta en medio de su fundido espera el final (dar la
  vuelta ahí sería una esquina): a lo sumo 10 ms.
- ORB-LIMAX entra en dos partes (primero la etapa que limita, después BOOST y SOFT CLIP) y sale
  al revés, para que BOOST nunca suene sin limitar: tarda 20 ms.
- ORB-VCA200 y ORB-ClassComp vuelven a encenderse **sin la reducción de ganancia** que tenían al
  apagarse (task-270). Con 8:1 a −24 dB, apagado en una parte fuerte y vuelto a encender en una
  suave, la vieja dejaba el sonido 13 a 14 dB abajo y seguía a más de 1 dB medio segundo
  después; ahora coincide desde el principio. El precio: encendido en una parte fuerte, entra
  5 dB alto y tarda 30 ms (su ataque) en llegar a menos de 1 dB.
- **Lo que sigue saltando, porque es su sonido**: RATE y BITS de F38-BCSH (escalones de una
  retención y de una grilla).

Se mide con `cargo test --release -p orb-engine --lib -- --ignored --nocapture survey`, que mueve
cada control a mano, de un salto y con un cable, e imprime la mayor segunda diferencia de la salida
contra la del control quieto. `... rack_cost` mide el costo. `process_stereo` no reserva
memoria (todo son arreglos de tamaño fijo): el test `no_alloc` del reproductor lo comprueba con
el rack activo desde task-203 (cada unidad encendida, cables de CV, ajustes nuevos mientras
toca).

**Latencia:** con el limitador activo el rack retrasa la salida 64 muestras (≈1,45 ms a
44,1 kHz), con el simulador de vinilo encendido 192 más (`VINYL_DELAY`, ≈4,35 ms) y con
ORB-Rotary encendido 40 más (`ROTARY_DELAY`). Con el rack en bypass
es cero. `process_interleaved_i16` compensa la suma (`latency_samples`). Al encender o apagar a
mano una de esas unidades mientras suena, el rack cruza en 10 ms de la latencia vieja a la nueva
(`Crossing`, `docs/modular_rack.md` 5.3): se oye un peine muy corto y ningún hueco.

### Los medidores master de ReBirth (task-211)

Los LED master L/R del panel principal de ReBirth (`Snapshot::master_meters`, que la UI pasa a
0..=10 LED con `meter_state` en `orb-ui/src/link.rs`) muestran lo que se oye:

- **Rack en bypass:** son los del motor, byte a byte (`MixerState::master_meter`), como antes.
- **Rack activo:** miden la salida del rack con la regla y el ritmo del original, en
  `orb_engine::frame::MasterMeters` (el reproductor la lleva en `Audio::master_meters`):
  - *la regla*, compartida con el motor (`update_master_meters`, `take_master_peak` en
    `frame/mod.rs`): en cada bloque de 64 muestras el pico toma `|x|` (el bit de signo borrado)
    de **una** muestra, la del índice de medidor del bloque (`(i + 23) & 63`, 0x10013960); cada
    16 bloques, al empezar el bloque con `counter & 15 == 0` (la actualización del mezclador,
    0x10013189..0x100131FD), un pico por encima de 1,0 (comparación entera de los bits) queda
    en 1,0 y da `0x7F`, otro da `trunc(pico * 127)`, y luego el pico decae ×0,92;
  - *el ritmo*: `Engine::meter_clock()` antes y después de cada llamada (contador de bloques,
    índice de medidor, posición del bloque sobrante) dice qué bloques corrió el motor, dónde
    empieza cada uno en la salida de la llamada y cuándo actualizó; `MasterMeters::follow`
    repite esos pasos sobre la salida del rack, muestra por muestra en el mismo sitio (la de un
    bloque parcial que cae en la llamada siguiente se toma al empezar esa llamada; un bloque que
    termina en `Fault` no toma muestra). Con las llamadas de 1024 muestras del reproductor
    (16 bloques enteros) no hay bloque sobrante, y la repetición sobre la misma señal da los
    bytes del motor exactos.
  - *el límite*: si tras un bloque parcial cuya muestra cae fuera de su llamada viene una
    llamada de 0 muestras o una más corta que lo que queda del bloque sobrante, el motor tira
    el resto de ese bloque (`leftover_pos` pasa a `rem <= 0`): esa muestra no sale nunca y no
    hay nada que medir, pero el pico del motor ya la tomó del bus. `follow` lo avisa
    (devuelve `true`) y desde ahí los medidores pueden quedar por debajo de los del motor; la
    exactitud vale sólo sin ese caso. El reproductor no llega nunca a él (siempre llamadas de
    1024 muestras).
- **Escala.** El pico master del motor está en la escala del bus master en coma flotante, donde
  1,0 es el fondo de escala int16: la salida es `trunc(clamp(x * 32768))` (`to_i16`,
  0x10013C4E). El rack recibe `i16 / 32768` y su salida vuelve a int16 con
  `round(clamp(y * 32768))`, así que su f32 está en la misma escala. Se mide la salida f32 del
  rack **antes** de redondearla a int16, como el motor mide el bus antes de convertirlo: un
  exceso por encima del fondo de escala da `0x7F` igual que en el original.
- **Conmutar.** En bypass el estado se copia del motor después de cada llamada (y al cambiar
  de canción), así que al encender el rack los medidores siguen desde los picos del motor y al
  apagarlo vuelven a los del motor: no hay salto más allá del cambio de nivel que haga el rack.
- **El sonido de previsualización** (el de arranque del mod, mensaje 58) se mezcla **después**
  del rack y de sus medidores master (task-214, decidido el 2026-12-14), como el original lo
  mezcla después de la canción (`SafeSoundCallback` paso 4, docs/export_state.md 8): las
  unidades del rack no lo procesan y los medidores master no lo muestran nunca, con el rack
  activo o en bypass (en bypass nada cambia).
- Los medidores de canal del mezclador y los de los dispositivos siguen siendo los del motor.
- Pruebas: `frame::tests::master_meters_follow_the_engines_timing` (la repetición sobre la propia
  salida f32 del motor da sus bytes exactos en cada llamada, con llamadas de 1024, con tamaños
  impares con bloque sobrante y con un `Fault`; y en el caso del límite, tras una llamada de 0
  o de 7 muestras, `follow` avisa y queda en o por debajo del motor) y
  `crates/orb-player/tests/master_meters.rs` (bypass = motor exacto; +6 dB de trim ≈ el doble
  del motor y = la salida oída ±1; encender y apagar sin salto; con el rack activo el sonido de
  previsualización no mueve los medidores y se oye tal cual sobre la salida del rack).

## 3b. Registro de parámetros y regla de CV (`master_rack/params.rs`, task-193)

Cada perilla y cada interruptor de cada unidad tiene una entrada en una tabla estática
(`orb_engine::master_rack::params`, `params()`), base de los cables de CV de m-8:

- **Clave estable** `<unidad>.<control>`: `input.trim_db`, `eq.band3.freq` (bandas 1 a 6),
  `eq.low_cut.steep`, `limiter.ceiling_db`, `rotary.fast`, `classcomp.key`... Es lo que guardan
  los archivos y los cables: **una clave no cambia ni desaparece nunca** (el test
  `keys_never_change` tiene la lista congelada; un control nuevo agrega su clave al final).
  `ParamId` es solo un índice de esta compilación (`ParamId::from_key`), no se guarda.
- Por entrada: la **unidad** (`Unit`, con el nombre de su placa), la **etiqueta corta del jack**
  (hasta 10 caracteres, única en su unidad), el **tipo** (`Continuous`, `Switch`,
  `Stepped { steps }`), el **rango** en sus unidades y la **curva** (`Linear`, `Log`, o
  `ClassCompRatio`: la de la perilla RATIO, logarítmica entre las marcas 1, 2, 4, 16 e ∞:1, con
  ∞:1 desde 0,999). Los rangos y curvas son los de las perillas de la ventana, no los límites
  más anchos del lector `.rbr`.
- `get`/`set` en sus unidades (f64; un `set` es una sola escritura f32, limitada al rango; un
  interruptor se enciende desde 0,5, un selector toma el paso más cercano; NaN no escribe) y
  `get_norm`/`set_norm` por la posición 0..1 en su curva (los extremos dan `min` y `max`
  exactos).
- Casos especiales: el RELEASE del compresor son dos entradas, `compressor.release_ms` (lee
  200 ms con AUTO, y bloqueado: un `set` no escribe) y `compressor.release_auto` (el
  `release_ms` negativo); `rotary.auto_s` es la perilla AUTO entera, 4,6–30 s, con OFF
  (`auto_s = 0`) por debajo de 4,8 s; `rotary.fast` es la palanca (`RotorSpeed`); los enums
  (destino M/S de cada banda, cápsula, modo del bitcrusher, llave de ORB-ClassComp) son
  selectores.
- **Excluido** (`NOT_CV_TARGETS`): solo `active`, el POWER del rack: el bypass es el sonido del
  original bit a bit y un cable no saca ni mete el rack en la señal. Los ON de cada unidad sí
  son destinos.

**Regla de CV** (`apply_cv(settings, id, cv, trim, &mut CvHold) -> valor`, la decisión
task-191): `cv` y `trim` van de −1 a 1 (el trim, −100 a +100 %), `u = cv · trim`, y `settings`
es la posición del panel.

- Continuo: posición = posición de la perilla + `u` (el rango entero en su curva), limitada a
  0..1, y de vuelta a su valor.
- Interruptor: invertido respecto del panel mientras `u` pasa de `CV_SWITCH_ON` (0,25), hasta
  que baja de `CV_SWITCH_OFF` (0,15). Con el trim por defecto (50 %) un LFO conmuta por encima
  de cv 0,5; con trim negativo conmuta en la mitad negativa.
- Selector: la regla continua en pasos, y el paso se mantiene hasta que la posición pasa
  `CV_STEP_HYSTERESIS` (0,1 paso) más allá del punto medio hacia el siguiente.
- El estado (interruptor invertido, paso retenido) es un `CvHold` que guarda quien llama, uno
  por cable (task-194 lo corre cada 32 muestras); se reinicia al enchufar o al empezar a
  renderizar.

El registro lo usan los cables de ORB-LFO2000 (sección 3c).

**Claves por instancia** (task-205, `docs/modular_rack.md` 7). En el rack modular cada tipo
de módulo puede tener hasta 4 copias (`MAX_COPIES`), y cada control de cada copia tiene su
clave. La tabla no cambia (una fila por control, `ParamId`); un control de una copia es un
`ParamRef` (la fila y la instancia, 0 a 3 para #1 a #4), que lee y escribe el banco de su
instancia (`RackSettings::banks[inst]`, un `MasterRackSettings`; `ParamRef::get`/`set` sobre
los cuatro bancos, `apply_cv` y `Param` sobre un banco, sin cambios).

- **Instancia #1**: la clave de siempre (`eq.band3.freq`), la de `FROZEN_KEYS`, sin cambios:
  los `.rbr` v1/v2 y los cables guardados siguen valiendo.
- **Instancia n = 2 a 4**: `<unidad>#n.<control>`: `eq#2.band3.freq`, `eq#3.sub_clean.cutoff_hz`,
  `lfo#2.lfo1.rate_hz`, `mixer#2.ch1.pan`, `limiter#4.ceiling_db`. `ParamRef::key` (y
  `Display`) la escribe; `ParamRef::from_key` la lee.
- Al leer, `eq#1.band3.freq` es `eq.band3.freq`; al escribir siempre sale `eq.band3.freq`.
- El número es **un dígito**, de 1 a 4: `eq#0.x`, `eq#5.x`, `eq#02.x`, una unidad que no es la
  del control (`vinyl#2.band3.freq`) o un control que no existe se rechazan (`None`).
- `input.trim_db` e `input.pad` (task-268) son de MASTER IN (task-212, opción A) y tienen **una
  sola instancia** (`Unit::copies` = 1): `input#2.trim_db` no existe, y los campos
  `input_trim_db` e `input_pad` de los bancos 2 a 4 no los usa nadie. Todas las demás unidades
  tienen 4 (`Unit::copies` = `MAX_COPIES`).
- `params::refs()` da cada control de cada instancia (#1 primero, en el orden de la tabla:
  4 × 139 − 6 = 550 claves) y `params::refs_of(unidad, inst)` los de una instancia.
- Los tests (`master_rack/params/tests.rs`): `instance_keys_print_and_parse` (imprimir, leer,
  `#1`, los rechazos) y `every_control_of_every_instance_has_a_key_and_reaches_its_bank`, el
  test de cobertura extendido: cada clave de cada instancia es única y se lee de vuelta, las de
  #1 son las congeladas, y los controles de la instancia `n` escriben solo el banco `n` y
  alcanzan cada campo de ese banco salvo las exclusiones (y `input_trim_db` e `input_pad` fuera
  del banco 1).

Las salidas de CV también llevan instancia (`CvSource`, 3c y `docs/modular_rack.md` 7.3):
`lfo1.out1` para ORB-LFO2000 #1, `lfo#2.lfo1.out1`, `lfo#2.sum` para la #2.

## 3c. ORB-LFO2000 y la modulación por CV (`master_rack/lfo.rs`, task-194)

La unidad de la decisión task-191: arriba del rack, debajo de los medidores. **No procesa
audio**: solo da CV a los controles del registro (3b). Sus ajustes son
`MasterRackSettings::lfo` (`LfoUnitSettings`) y los cables `MasterRackSettings::cables`
(`CvPatch`).

**Controles** (por LFO, `lfo.lfo[0]` y `lfo.lfo[1]`; claves `lfo.lfo1.*`, `lfo.lfo2.*` en el
registro, unidad `Unit::Lfo`):

- ON/OFF (`on`): apagado da 0.
- RATE libre 0,01–30 Hz, logarítmico (`rate_hz`), o con SYNC (`sync`) una división de tempo
  (`division`, índice de `SYNC_DIVISIONS`): 4 compases, 2, 1, 1/2, 1/4, 1/8, 1/16 y 1/32, cada
  una también con puntillo (×1,5, `.`) y tresillo (×2/3, `T`); 24 posiciones ordenadas de la más
  larga (4 compases con puntillo, 6 compases) a la más corta (1/32 tresillo). Por defecto 1/4.
- WAVEFORM (`waveform`): seno, triángulo, sierra subiendo, sierra bajando, cuadrada, aleatorio
  escalonado y aleatorio suave. Todas bipolares (−1 a 1); fase 0 a 1 por ciclo; el seno y el
  triángulo empiezan en 0 subiendo, la sierra subiendo en −1, la cuadrada en +1 la primera
  mitad. El escalonado sortea un valor al empezar cada ciclo y lo mantiene; el suave va del
  valor anterior al nuevo durante el ciclo en curva coseno.
- LEVEL 0–100 % (`level`), PHASE 0–360° (`phase_deg`, se suma a la posición en ciclos),
  SHUFFLE 0–75 % (`shuffle`: de cada par de ciclos el primero dura `1 + shuffle` y el segundo
  `1 - shuffle`), LAG 0–100 % (`lag`: un suavizado de un polo de constante `1 s · lag²`,
  `LFO_LAG_MAX_S`).
- La perilla cruzada **LFO2 → LFO1 RATE** (`lfo.cross`, −100 a +100 %): un cable interno de la
  salida del LFO 2 al RATE del LFO 1 con ese trim, con la regla de CV: el RATE libre se mueve
  `cross · lfo2` de su rango logarítmico, y con SYNC la división se mueve en pasos con la
  histéresis de los selectores. El LFO 2 se calcula primero en cada bloque.

**Salidas** (`CvOutput`, 17 jacks, clave estable para los archivos): por LFO cuatro normales
(`lfo1.out1`..`out4`) y cuatro invertidas (`lfo1.inv1`..`inv4`), y la suma `sum` = LFO 1 + LFO 2
limitada a −1..1. Un cable por jack de salida y uno por entrada: `CvPatch::plug` rechaza un
cable a una salida o a una entrada ocupada y un trim que no sea un número de −1 a 1. Los
cables son un arreglo fijo de 17 (uno por salida), no un `Vec`: los ajustes siguen siendo
`Copy` y el hilo de audio no reserva memoria. `active` y `cables` están en `NOT_CV_TARGETS`.

**Tasa de control.** El rack corre la modulación por bloques de 32 muestras (`LFO_BLOCK`, unos
0,73 ms) en una grilla que empieza al empezar el render, no en cada llamada: un render cortado en
llamadas de otro tamaño da las mismas muestras (test). En cada bloque: (1) los dos LFO dan su
valor; (2) se arma una **copia efectiva** de los ajustes, y para cada cable
`apply_cv(ajustes del usuario, control, salida, trim, &mut CvHold)` escribe el valor del control
en la copia (un `CvHold` por jack de salida, que dura entre bloques y llamadas y vuelve a cero al
cambiar el cable, al desenchufar todos, con `reset` y al tocar desde el principio); (3) se recalculan **solo los
filtros cuyos parámetros cambiaron** (sub clean, cada corte, cada banda, el bass mono, el
sidechain del compresor) y (4) el audio del bloque corre con esa copia, con los suavizadores de
siempre. Los ajustes del usuario nunca se escriben (así `compressor.release_auto` apagado por
un cable no pierde el RELEASE del panel). Un cable a un control del propio LFO actúa desde el
bloque siguiente.

**Sin cables**, o con el rack en bypass, el audio es el de antes de la unidad muestra por
muestra: sin cables la llamada corre en una sola pasada con los ajustes del panel, como antes, y
los LFO solo avanzan (para los LED). El test `the_rack_without_cables_sounds_as_before_cv`
compara con hashes medidos antes de task-194.

**Tempo y posición.** El rack tiene `song_tempo` (BPM × 1000) y `song_ticks` (la posición del
secuenciador antes de la llamada, 768 ticks por compás), que el reproductor pone en cada
llamada como `transport_playing` (`seq.pos` y el tempo antes de `render_keyed`); dentro de la
llamada la posición avanza al tempo (`tempo · TEMPO_STEP / 64` por muestra) mientras el
transporte toca. Un LFO sincronizado tiene fase `posición / (compases · 768) + PHASE`: sigue el
tempo y la posición (al localizar, al hacer loop) y queda quieto con el transporte parado. La
exportación pasa `SongTransport::export(globals)` (tempo de la canción, desde el inicio del
loop) a `process_interleaved_*_keyed`, que pone la posición de cada trozo de 4096 cuadros.

**Determinismo.** El escalonado y el suave sortean de un xorshift64* por LFO con semilla fija
(`LFO_SEED`); el LFO libre cuenta sus ciclos desde el reinicio. Todo vuelve al principio al
empezar un render (rack nuevo), con `reset()` y al tocar desde el principio (el transporte
empieza a tocar con `song_ticks` 0): dos renders iguales dan las mismas muestras.

**Medidores.** `meters.lfo` (cada LFO, tras LEVEL y LAG) y `meters.lfo_sum` para los LED;
`meters.cv[jack]` = el control de ese cable y su valor efectivo normalizado (0..1 en su curva)
para los anillos de las perillas.

**Latencia constante con cables** (`MasterRackSettings::delay_paths`, revisión 1 de
task-194). ORB-Vinyl, ORB-Rotary y el limitador retrasan el audio (192, 40 y 64 muestras). Si
un cable va al ON de una de esas unidades, la unidad cuenta como encendida para la latencia
todo el tiempo: `latency_samples`, el retardo de la llave del sidechain y el relleno de la
exportación la incluyen, y cuando el cable la apaga su camino sigue retrasando lo mismo con la
señal seca (vinilo con MIX llevado a 0; ORB-Rotary con DRY/WET a 0 y VOLUME a 0 dB, los dos
suavizados, sin clic; el limitador sin ganancia, solo su retardo). Así conmutar nunca corre la
línea de tiempo ni corta el final de una exportación (test
`a_cable_switching_a_delaying_unit_keeps_the_timeline`). Sin un cable así no cambia nada.

Los cables son un arreglo fijo de 17 (uno por jack de salida; `plug` impone uno por entrada y
uno por salida), y un cable a un control del propio LFO actúa un bloque después: dos
desviaciones aceptadas en la revisión.

**La placa en la ventana** (`crates/orb-ui/src/masterrack/lfo.rs`, `live.rs`, task-195). La
unidad va debajo de las cuatro máquinas y tiene un aspecto propio, de sintetizador modular
analógico (task-278, `lfo_skin.rs`): aluminio cepillado, perillas negras estriadas con marca
blanca, líneas impresas finas y lámparas rojas redondas. No sigue a SKIN ni a la piel del
panel, y todas las copias son iguales; el título lleva el número de la copia. El aluminio y la
perilla son partes propias (`orb-ui-art`, `parts/lfo.rs`: `rack_face_lfo`, `rack_knob_lfo_*`),
rasterizadas una vez por tamaño; lo demás lo pinta la interfaz en los lugares de siempre.
Atrás la placa es la común, con una marca de aluminio y rojo junto al nombre. Dos secciones, LFO 1 y LFO 2, con la perilla cruzada `2>1 RATE` entre ellas;
cada sección: ON, SYNC, un LED de tasa que sigue la salida del LFO (`meters.modules.lfo`, la de
su copia), el selector
de forma de onda (flechas arriba y abajo o la rueda sobre la pantalla) con su pantalla (dos
ciclos de la onda escalados por LEVEL y movidos por PHASE, y un punto con la salida de ahora),
y RATE, LEVEL, PHASE, SHUFFLE y LAG. RATE muestra Hz (logarítmico) o, con SYNC, la división
(la perilla da pasos). Cada perilla tiene un tooltip con su valor (`LFO2 to LFO1 Rate: 0%`).
Los presets de fábrica y el rack del arranque tienen los dos LFO encendidos y sin cables
(task-266).

**Anillos vivos.** Una perilla de cualquier unidad cuyo control lleva un cable muestra su valor
efectivo (`meters.modules.lfo[n].cv`, normalizado en la curva del control): un arco fino turquesa
(oscuro sobre el aluminio de ORB-LFO2000) desde la posición de la perilla hasta el valor efectivo, con un punto, y su tooltip dice qué
salida la maneja (`Driven by LFO 1 OUT 2: now ...`, o `ORB-LFO2000 #2 LFO 1 OUT 2` la de una
copia). Vale para cualquier copia de un módulo, cada una con su banco (task-207). La perilla se reconoce por la dirección del valor que
edita (`Param::field_addr`, nunca se desreferencia) o, la RATE con SYNC (el índice de la
división), por su clave. En bypass no se muestra nada (los medidores guardan el último bloque).
La perilla RATE del LFO 1 no muestra el efecto del cable interno de `2>1 RATE` (no hay medidor
de él). La parte de atrás tiene la placa de la unidad con la misma altura que la del frente,
sin jacks de audio y con sus 17 salidas de CV (sección 3d).

## 3d. Patching: los jacks de CV y los cables en la parte de atrás (task-196)

Los cables de CV se conectan a mano en la parte de atrás del rack (Tab o FLIP RACK). Código:
`crates/orb-ui/src/masterrack/patch.rs` (lógica, dibujo e interacción) y `masterrack/back.rs`
(las placas y los cables).

- **Las placas** son las del *patch* (`plate::plates`, sección 5), las mismas del frente y en
  el mismo orden (task-207): cada copia de un módulo tiene su placa, con su número (`ORB-EQ1
  #2`), los jacks de CV de su instancia y, si es un ORB-LFO2000, sus 17 salidas. Los jacks de
  audio son los puertos de cada módulo (MASTER IN: `MIX OUT`, `808 KEY OUT`, `909 KEY OUT`;
  las cuatro máquinas `AUDIO OUT`; MASTER OUT `AUDIO IN`; cada módulo `AUDIO IN` y `AUDIO OUT`;
  ORB-ClassComp además `KEY IN`; el Splitter `OUT A` y `OUT B`; el Mixer `IN 1` a `IN 4`), un
  par L/R por puerto, y los cables de audio, los de `RackPatch::cables` más los
  fijos (la cabecera a MASTER IN; MASTER OUT a la cabecera y a los medidores). Los cables de
  audio del *patch* se conectan a mano (task-208, abajo); los fijos no.
- **Lados de los jacks** (task-267). En todas las placas las entradas de audio están a la
  izquierda y las salidas a la derecha, en dos columnas comunes (al 30 % y al 68 % del ancho de
  la placa; `back::IN_X` y `OUT_X`). Las placas con varias salidas (Splitter, MASTER IN, MASTER
  OUT) las terminan en la columna de salida; las cuatro entradas del Mixer empiezan en la de
  entrada; `METER INPUT` está en la de entrada. Las salidas de CV de ORB-LFO2000 van hacia la
  derecha, hasta antes de la etiqueta de serie. La placa de arriba no sigue la regla: es el
  extremo del rack (lo que entra desde ReBirth a la izquierda, lo que sale a la salida de audio a
  la derecha).
- **Cables de audio a mano (task-208).** Con la misma mano que los de CV (`patch::Jack::AudioOut`
  y `AudioIn`, un `PortRef` del *patch*): apretar un jack libre y arrastrar saca un cable
  estéreo (dos puntas, una de cada jack del par, que siguen al puntero); soltarlo sobre
  cualquiera de los dos jacks de un puerto libre del otro tipo lo conecta (`RackPatch::connect`);
  apretar un jack con cable levanta esa punta (mover, soltar sobre nada para desenchufar, o
  volver si el jack no la acepta) y el clic derecho da `Disconnect`. **Una entrada toma un
  cable y una salida da uno** (`InputTaken`, `OutputTaken`): un puerto ocupado no se ilumina.
  Un cable de CV no va a un jack de audio ni al revés. Los puertos de los cables fijos (la
  cabecera, los medidores, la entrada de MASTER IN desde ReBirth y las salidas de MASTER OUT) no
  se conectan.
- **Un ciclo se rechaza a la vista.** Mientras el cable está en la mano, un puerto libre donde
  cerraría un ciclo (`PatchError::Cycle`, el mismo DFS del motor, probado con el cable en la
  mano ya sacado) no se ilumina en verde: lleva un **anillo rojo** (`patch::LOOP_RED`). Soltado
  ahí, el cable no se pone y la barra de estado dice `Not patched: MIXER AUDIO OUT to SPLITTER
  AUDIO IN would close a loop` (`MasterRack::notice`). Las entradas libres del propio módulo
  también son un ciclo.
- **Colores y grosor del audio.** Los cables de audio, los auto-ruteados y los hechos a mano por
  igual, toman el color de la placa de la que salen (`back::audio_color`, la paleta de nueve
  `WIRE_COLORS`, la punta R un poco más oscura) y tienen el grosor entero; los de CV, su paleta
  de ocho y 0,4 del grosor (abajo). Un cable que se sostiene desde una entrada libre se
  dibuja ya con el color de la salida que tiene debajo del puntero (el que tendrá al soltarlo).
  Tooltip de un jack de audio: `MIXER IN 2: audio from SPLITTER OUT B`, o que no tiene cable.
- **Al reproductor y a disco.** Un cambio de cable de audio es un cambio de
  `RackSettings::patch`: `back_ui` lo devuelve, `send_rack` lo manda al reproductor
  (`RackUpdate::new` compila el plan) y la canción lo guarda en `NOMBRE.rbr` (`[[audio]]`,
  sección 2; test `a_splitter_feeds_two_modules_into_the_mixer_by_dragging`, que lo hace con el
  puntero y comprueba el plan, el sonido y el `.rbr`).
- **CV INPUT.** Cada placa trasera con controles (MASTER IN y los módulos; la cabecera, los
  medidores, MASTER OUT y el Splitter no tienen) tiene sus entradas; en los módulos, abajo, una
  franja `CV INPUT` con un jack chico por cada control del registro (3b) de su unidad e
  instancia, en el orden de `params::refs_of` (STEREO 4, el Mixer 8, LEVEL y PAN de cada
  canal, task-208; ORB-EQ1 tiene 40, los dos de SUB CLEAN primero, `SUB ON` y `SUB CUTOFF`,
  task-235: cuatro filas a 1x, la última con OUTPUT; ORB-LFO2000 sus 19 controles), con la
  etiqueta corta del registro debajo y al lado una **perilla de trim** chica (−100 a +100 %).
  Las celdas (64 × 32 puntos) van en filas que se cortan según el ancho de la placa (13 por fila
  a 1x en la ventana normal). Lo de antes (rejillas, ventanas, nombre, luz BYPASS, etiqueta y
  jacks de audio) queda en la parte de arriba, de al menos 100 puntos (78 en las placas chicas:
  MASTER IN, STEREO, Splitter y MASTER OUT; el Mixer, con sus ocho controles, tiene 150,
  `plate.rs`). **MASTER IN** (task-265) no tiene franja: sus jacks (TRIM y PAD, task-268), cada
  uno con su perilla de trim, van en la fila de los jacks de audio, a la izquierda de `AUDIO IN`,
  en un hueco común bajo `CV INPUT` (`patch::row_input_pos`), y la placa mide 78 puntos.
- **Ventiladores** (task-262). ORB-EQ1 y ORB-Vinyl tienen un ventilador cada uno a la
  izquierda (ORB-Vinyl lo tiene en lugar de las rejillas), del tamaño que da la altura de la
  placa (80 a 170 puntos, así que el de ORB-Vinyl sale más chico que el del EQ). Gira mientras
  la unidad está encendida (ORB-EQ1: su ACTIVE y el POWER del rack, aunque SUB CLEAN siga
  filtrando, task-266) y sus tornillos se giran con el mouse, cada uno por separado.
- **Alturas.** Una placa crece donde su franja lo pide: `patch::needed_height(placa, ancho)` =
  el mínimo de arriba + la franja. `rack_ui` se lo pasa a cada placa del frente (dato temporal
  de egui) y `unit_with` le pone esa altura mínima, así **el frente y la parte de atrás tienen
  siempre las mismas alturas** (`back::plate_height`), para cualquier *patch*. En la ventana
  normal (1x, 880 puntos de placa), con el hueco de 6 debajo: STEREO 136,
  MASTER IN y MASTER OUT 84, la saturación 158 y ORB-LFO2000 190; el resto es más
  alto que su franja (el compresor 162 desde task-266, por el hueco sobre sus interruptores).
- **Salidas de ORB-LFO2000.** Su placa no tiene jacks de audio: en su lugar, `CV OUTPUT` con
  cinco grupos rotulados, `LFO 1 OUT` 1–4, `LFO 1 INV` 1–4, `LFO 2 OUT`, `LFO 2 INV` y `SUM`
  (1+2), las 17 salidas de 3c. Los jacks de salida tienen la tuerca color crema; los de entrada,
  de acero.
- **Conectar.** Apretar sobre un jack libre y arrastrar: un cable suelto sigue al puntero con
  la misma caída que los cables de audio, y se iluminan (verde) los jacks donde puede ir: los
  libres del otro tipo. Soltarlo sobre uno lo conecta; soltarlo en otro lado no hace nada. Vale
  de una salida a una entrada o al revés.
- **Mover y quitar.** Apretar sobre un jack que tiene cable levanta esa punta (la otra queda
  enchufada): soltada sobre otro jack libre del mismo tipo se mueve ahí; soltada **en un lugar
  vacío del rack** se desenchufa; soltada sobre un jack que no la acepta (ocupado o del otro
  tipo) o fuera de la vista del rack (la barra de arriba, la columna de módulos, fuera de la
  ventana) vuelve a donde estaba. Clic derecho sobre un jack: `Disconnect`. Dar vuelta el rack con un cable en la mano
  lo suelta donde estaba.
- **Un cable por jack**: un jack ocupado no se ilumina ni acepta otro (`RackCvPatch::plug`).
- **El trim es de la entrada** (decisión task-191; revisión 1 de task-196). Cada entrada
  tiene su trim, por instancia (`rack_file::RackCvTrims`, 50 % por defecto,
  `CV_DEFAULT_TRIM`), y el motor lo lleva en el cable (`CvCable::trim`): un cable nuevo toma el trim de la perilla de su
  entrada; girar la perilla con un cable cambia los dos; sin cable la perilla guarda su valor.
  Mover la punta de salida conserva el trim, mover la punta de entrada toma el de la nueva
  entrada, y al desenchufar la perilla se queda con el trim del cable. Los trims se guardan:
  en el `.rbr` (tabla `cv_trim`), solo los que no están en 50 % (sección 2; `ui.toml` no
  guarda nada del rack desde task-215); `MasterRack::rack_trims` / `set_rack_trims` los dan y
  los ponen (al poner,
  gana el trim de cada cable enchufado). Arrastrar arriba/abajo (Shift fino), rueda, doble
  clic = +50 %. Trim negativo invierte la modulación (3b).
- **Colores.** Los cables de CV tienen su propia paleta de ocho colores (rosa, cian, lima,
  violeta, damasco, celeste, amarillo pálido, menta), distinta de la de audio: cada cable nuevo
  toma el siguiente, y el color se queda con el cable (también al mover su salida). Los cables
  que llegan de un `.rbr` o de los ajustes toman colores al dibujarse. Son más finos que los de
  audio (la línea 0,4 del grosor, task-239; las puntas 0,6 para entrar en los jacks chicos) y se dibujan encima de ellos, con la misma caída y el mismo vaivén
  (`cable_swing`, CABLES ANIM), cada uno un poco desfasado.
- **Tooltips.** Sobre una entrada: `CV into EQ band 3 freq, trim +50%` y de dónde viene el
  cable (`Cable from LFO 1 OUT 2`) o que no tiene; sobre una salida: `LFO 1 OUT 2: CV into EQ
  band 3 freq, trim -25%`; sobre la perilla, su trim. El nombre del control sale de su clave
  (`patch::control_name`: `eq.band3.freq` → `EQ band 3 freq`, `lfo.lfo1.rate_hz` → `LFO 1
  rate`).
- **Al reproductor y a disco.** Cada cambio (conectar, mover, quitar, girar un trim con cable)
  cambia `RackSettings::cv`: `back_ui` lo devuelve como cualquier perilla, `show` →
  `send_rack` lo manda al reproductor en ese mismo cuadro; los cables y los trims de todas
  las instancias se guardan solo en el `.rbr` (sección 2, task-197; no en `ui.toml`,
  task-215). Girar el trim de
  una entrada sin cable no cambia el sonido, pero se guarda igual.
- **TEXTURE y zoom.** Las placas traseras siguen TEXTURE: OFF lisa (`BACK_PLATE`), 1 la veta
  del panel y 2 la textura del escritorio, las dos oscurecidas (la parte de atrás es más oscura
  que el frente); las perillas de trim usan el mismo arte que las del frente (808 roja, 909,
  303). El zoom es la transformación de capa de siempre (gráficos y puntero).
- **Color de un cable (task-260).** El clic derecho sobre **cualquier cable** (de audio, de CV o
  de los tres fijos) abre un menú en el puntero: los ocho colores con su nombre y su muestra
  (Yellow, Orange, Green, Cyan, Blue, Purple, Pink, White; `rack_file::CableColor`, los mismos
  para audio y CV, ninguno rojo, para no confundirse con `LOOP_RED`), `Automatic` (el color de
  siempre) y `Disconnect` (apagado en los fijos). El presente va marcado. El clic derecho sobre
  un jack con cable ofrece los mismos colores junto a `Disconnect`. Las dos puntas de un cable
  estéreo cambian juntas, la R un poco más oscura (`back::lead_shade`).
  - **Qué cable toma el clic.** La distancia a la curva que se dibuja, con su vaivén
    (`back::cable_under`): la línea que está bajo el puntero, o la que quede a 4 puntos de
    pantalla de su borde; donde se cruzan gana la dibujada encima. Jacks, perillas de trim,
    flechas y botones ganan sobre un cable (el cable tiene su widget debajo de todos,
    `back::cables_id`). El cable bajo el puntero, o el del menú abierto, se aclara un poco. El
    clic izquierdo y el arrastre sobre un cable no hacen nada.
  - **De quién es el color.** Del cable (`rack_file::Cable`: sus dos extremos). Se conserva al
    mover a mano una de sus puntas y en todo cambio que deje el cable como está (las flechas, mover
    otro módulo). Se pierde al desenchufarlo y cuando el auto-ruteo pone otro en su lugar (al
    insertar, quitar o arrastrar un módulo se rehacen sus cables de audio); un cable nuevo entre los
    mismos puertos sale automático. Los de CV no cambian al mover módulos.
  - **Sin sonido.** El color es de la ventana (`PatchUi::chosen`), no de `RackSettings`: no se
    manda nada al reproductor; marca la canción como modificada, como toda edición del rack (§2).
    STORE lo guarda con el rack; un preset de fábrica y File > New no traen colores.
  - **En el `.rbr`:** `color = "blue"` opcional en la tabla `[[audio]]` o `[[cv]]` del cable, y
    la tabla `[fixed_cable_colors]` (`rebirth`, `audio_out`, `meter_out`) para los fijos. La
    versión sigue siendo 4: el lector solo toma las claves que conoce. Un nombre desconocido es
    automático. Un rack por defecto con algún color se escribe junto a la canción.
- **Sin deshacer.** El rack no tiene deshacer (no hay undo en `orb-ui`), así que un cambio de
  cable no es un paso de deshacer.

## 4. Exportación (WAV, FLAC, OGG)

`File > Export` renderiza la canción con el motor original (lo mismo que `orb render`) y:

- con el rack **en bypass**, escribe exactamente ese render (código sin cambios);
- con el rack **activo**, pasa el render por `process_interleaved_i16` (mismo DSP que el sonido
  en vivo) antes de codificar. La latencia del limitador se compensa: se descartan las primeras
  64 muestras (256 con el vinilo encendido) y la cola se vacía con silencio, así que el archivo dura lo mismo, queda en
  tiempo y no se corta el final. Los tres formatos salen igual procesados. Las máquinas con cable
  (task-275) salen de la mezcla y entran por su cable, como en vivo (`export_song_routed`); el
  archivo sigue siendo uno solo, la salida del rack.

## 5. La ventana (`crates/orb-ui/src/masterrack.rs`)

Consola de mastering de 19" en tema oscuro: placas con tornillos y, a los costados, **los mismos
SVG de madera del panel principal, en la madera que el usuario eligió en sus ajustes**
(`art::wood_part_names()`: original, roble, nogal, cerezo o ébano). Los controles son las
perillas redondas del panel, según `SKIN`: con SKIN 1 la **roja del TR-808** (`knob_808_red`), con
2 la del **TR-909** (`knob_909`) y con 3 la del **TB-303** (`knob_303`), cada una con su puntero
girado: arrastrar arriba/abajo, `Shift` para ajuste fino, rueda del ratón, doble clic para el
valor por defecto.

**El rack es modular** (task-207, `docs/modular_rack.md`): `MasterRack::settings` es el
`RackSettings` del motor (cuatro bancos, el *patch* y los cables de CV) y la ventana dibuja las
placas que dice el *patch* (`masterrack/plate.rs`, `plates`), delante y detrás:

1. cabecera, medidores y MASTER IN (el deslizante TRIM), fijas, en ese orden (decisión task-216),
   y debajo, también fijas, las cuatro máquinas: 303 A, 303 B, 808 y 909 (task-275, más abajo);
2. los módulos, en el orden del *patch*; por defecto ORB-LFO2000, ORB-EQ1 (con SUB CLEAN),
   STEREO, ORB-Vinyl, F38-BCSH, ORB-Rotary, saturación, compresor, ORB-ClassComp y ORB-LIMAX;
3. MASTER OUT, fija: lo que se oye y se exporta.

La placa de entrada de antes (entrada / sub clean / estéreo) se partió en tres (task-212), y
SUB CLEAN pasó después a la placa de ORB-EQ1 (task-235, decisión task-234 del 2026-12-18:
el LED SUB CLEAN y la perilla CUTOFF al principio de la fila de abajo del EQ; la columna de
módulos ya no lo lista; la luz BYPASS y el ventilador de atrás siguen solo a ACTIVE y POWER,
aunque SUB CLEAN siga filtrando con el EQ apagado, task-266). Cada
copia de un módulo tiene su placa, sus ajustes (su banco), sus medidores y su número en el título
(`ORB-EQ1 #2`; la primera no lleva número). Lo que es de la salida del rack sigue siendo de la
salida: COMP y LIMIT de los medidores muestran la copia de número más bajo, y el medidor de salida
de ORB-LIMAX es el de la salida del rack en todas sus copias. Los frentes del Splitter y del
Mixer (task-208, `plate.rs`) están en la skin y la textura del rack, sin interruptor ACTIVE
(siempre están en el camino): el Splitter no tiene controles, solo su flujo impreso (`IN` que
se abre en `OUT A` y `OUT B`, los nombres de sus jacks de atrás); el Mixer tiene por canal, bajo
`IN 1` a `IN 4`, las perillas LEVEL (−60 a +6 dB, −60 se lee `OFF`: ganancia cero exacta) y
PAN (balance, se lee `C`, `L 30`, `R 40`), separadas por una línea fina.

**Las placas de las máquinas** (task-275; `masterrack/machine.rs`; el diseño, en
`docs/modular_rack.md` 13). Una fila cada una: el nombre, la luz MASTER / DIRECT, LEVEL
(deslizante horizontal, 0 a 127), PAN (perilla, `L 64` a `C` a `R 63`) y el medidor. LEVEL y PAN son
los del mixer del panel, no del rack: mover uno mueve el otro, la automatización de la canción
los mueve y un movimiento se graba igual. Con *Show Automated Controls* encendido, LEVEL y PAN
llevan el marco verde de los controles automatizados cuando lo lleva el control del panel
(task-279). El clic derecho abre el editor de automatización de ese parámetro de ReBirth, delante del
rack; `Ctrl` + clic derecho, toda la automatización, y el botón del medio la borra en el compás
(con `Ctrl`, en toda la canción), en modo canción y como en el panel. Actúan también con POWER en
bypass y no se guardan en el `.rbr`. Cada placa tiene el aspecto de la sección de su máquina en
el panel por defecto y no cambia con SKIN. Atrás tienen `AUDIO OUT`, que viene sin cable:
conectarla saca esa máquina de la mezcla (`MIX OUT`) y la da limpia, sin sus efectos. Por
ejemplo, las cuatro a `IN 1`..`IN 4` de un MIXER. Con un cable que solo lleva al `KEY IN` de un
ORB-ClassComp la máquina sigue en la mezcla (task-283).

**La columna de módulos (`MODULES`, barra superior; `masterrack/column.rs`):** se muestra u oculta
a la **izquierda** del rack. Mientras se ve, la ventana es `COLUMN_W` (224 puntos) más ancha,
hacia la izquierda: el rack no cambia de tamaño ni de lugar en la pantalla (si la pantalla no
alcanza, egui la mantiene dentro y el rack se desplaza). Al abrir el programa está oculta y no se
guarda. No sigue el ZOOM. Tiene una celda por tipo de módulo movible (12): el nombre, cuántas
copias hay (`1 / 4`) y una **imagen chica de su frente**, que es el frente mismo dibujado
deshabilitado con los ajustes por defecto, en una subcapa a escala (unas 0,23 veces), así que
sigue la skin y la textura del rack; es nítida por el mismo camino del zoom (`zoom::sharp_text`,
`layer_pixels_per_point`). Las formas de cada imagen se guardan y se vuelven a pintar; el frente
se dibuja de nuevo solo si cambia la skin, la densidad o el atlas de letras, o cada 30 a 42
cuadros (`Drawn`, `PICTURE_FRAMES`): dibujar los 12 en cada cuadro duplicaba el tiempo de dibujo de
la ventana, unos 0,8 ms más; así son 0,3 (`column_cost`, en `column/tests.rs`). Arriba dice cuántos módulos hay de 24. Un tipo con sus 4 copias, o
todos con el rack lleno, se ve oscurecido y no se puede arrastrar; el tooltip dice por qué.

**Editar el rack arrastrando:**
- **Insertar**: arrastrar una celda de la columna al rack. Una línea ámbar con borde oscuro y
  una marca en cada punta señala entre qué dos placas va (el lugar es la cantidad de módulos
  cuyo centro queda arriba del puntero; siempre entre MASTER IN y MASTER OUT). Entra con los
  ajustes por defecto de su tipo, el número de copia libre más bajo y cableado por el
  auto-ruteo (`docs/modular_rack.md` 4): siempre dentro de la cadena en ese lugar, en el cable
  que sale del módulo de arriba o, si está libre, en el que entra al de abajo.
- **Lo que dice la mano** (task-259): debajo del nombre, la tarjeta pone quién queda antes y
  quién después según los cables que tendrá (`ORB-EQ1 > new > STEREO`, `here` al mover,
  `(no cable)` en una punta libre, `no audio cable` para un ORB-LFO2000), que no siempre son los
  vecinos en pantalla. De atrás, el cable que se va a abrir queda resaltado. Las tres cosas salen
  de la misma operación que hace soltarlo (`column.rs`, `preview`).
- **Mover**: arrastrar un módulo por su título (la fila del nombre, hasta sus interruptores).
  Conserva sus ajustes y sus cables de CV; los de audio se rehacen. Soltado donde estaba no
  cambia nada, ni siquiera un cable puesto a mano.
- **Quitar**: arrastrarlo a la columna, o clic derecho en el título y `Remove`. Salen también sus
  cables de CV, y los trims de sus entradas vuelven a 50 %.
- **Cambiar todo el rack** (abrir una canción o un `.rbr`, elegir un preset): suelta el módulo o el
  cable que haya en la mano, y los trims de todas las copias vuelven a 50 %, salvo los de los
  cables que trae y los que trae el archivo (`apply_rack`, `set_rack_trims`). STORE guarda en la
  lista, para la sesión, el rack entero: copias, ajustes, cables y trims.
- Escape (con la ventana del rack arriba de las otras), o soltar fuera del rack y de la columna,
  lo deja como estaba. Escape suelta igual un cable que se sostiene (de audio o CV).
- **El rack se desplaza solo** (task-282) mientras se sostiene un módulo o una punta de cable
  (audio o CV) cerca del borde de arriba o de abajo de la vista, con la misma regla para los
  dos (`masterrack/edge_scroll.rs`): en una franja de 64 puntos junto a cada borde (como mucho
  un cuarto de la altura de la vista, así en una vista chica las dos franjas no se juntan) la
  velocidad crece desde cero en el borde interior de la franja, con el cuadrado de lo que se
  entró en ella, hasta 420 puntos de pantalla por segundo en el borde de la vista; más allá del
  borde se mantiene esa. Es por segundo (el paso de tiempo del cuadro), igual con cualquier ZOOM
  y cuadros por segundo. El puntero tiene que estar entre los lados de la vista (sobre la
  columna de módulos no desplaza); para en los extremos del rack, al salir de la franja, al
  soltar y con Escape, y mientras la ventana del programa no tiene el foco. Un cable soltado
  fuera de la vista no cambia nada: la punta levantada vuelve a su jack y un cable nuevo se
  descarta, de audio y CV por igual, aunque debajo haya un jack que lo aceptaría.
- La cabecera, los medidores, MASTER IN, las cuatro máquinas y MASTER OUT no se mueven ni se quitan.
- Con el rack dado vuelta también se inserta desde la columna; quitar se hace por el título, en
  el frente, y mover por el título o por las flechas de atrás (abajo).
- Si el auto-ruteo salta un cable porque cerraría un ciclo, o una operación no se puede hacer, lo
  dice la barra de estado de la app.

**DOCUMENTATION** (task-263): atrás, en la placa fija MASTERING RACK y al lado de FLIP TO
FRONT, un botón abre en el navegador la documentación del rack (`docs/rack/README.md` en
GitHub, `about::RACK_DOCS_URL`); solo al hacer clic.

**Mover con las flechas de atrás** (task-258, `masterrack/arrows.rs`): con el rack dado vuelta,
cada módulo movible tiene dos flechas pequeñas, arriba y abajo, centradas en la franja del borde
superior de su placa (la única libre de jacks, rótulos, trims y placas de serie en todos los
tipos; se dibujan sobre los cables). Un clic mueve el módulo un lugar.
- **No toca ningún cable** (pedido del usuario, 2026-12-22: los cables siguen siempre en su
  módulo salvo que el usuario los cambie). Quedan iguales los de audio (automáticos o puestos a
  mano), los de CV, los trims y los ajustes: solo cambia el orden en el rack
  (`RackSettings::reorder`). Arrastrar por el título, en cambio, rehace los de audio.
- **El sonido es el mismo**, muestra por muestra, y no hay corte: el plan compilado no depende
  del lugar de los módulos (entre los que están listos corre primero el de menor nodo, tipo y
  copia; `docs/modular_rack.md` 3.4), también con caminos en paralelo (splitter, mixer). El
  reproductor recibe el mismo plan y no hace ningún fundido (test
  `a_reorder_leaves_the_audio_as_it_was`).
- El `.rbr` guarda el orden en `rack` y los cables en `[[audio]]`, que se escribe siempre: un
  rack cuyos cables no siguen su orden se carga igual.
- La flecha de arriba del primer módulo y la de abajo del último están apagadas; la cabecera,
  los medidores, MASTER IN y MASTER OUT no tienen. Con un cable o un módulo en la mano no se
  encienden ni hacen nada.
- **La vista sigue al módulo**: el rack se desplaza lo que mide la placa que pasó, así la misma
  flecha queda bajo el puntero. Si el desplazamiento no alcanza (arriba o abajo de todo) y bajo
  el puntero queda la flecha de otro módulo, no hace nada hasta que el puntero se mueva (o gire
  la rueda).
- El preset pasa a Custom y el cambio va al reproductor como los demás.

Cada cambio va al reproductor como cualquier perilla (`show` → `send_rack` → `Player::set_rack`,
que compila el plan en el hilo de la UI) y la exportación usa el mismo `RackSettings`. Un preset
de fábrica o un `.rbr` de versión 1 o 2 pone el *patch* por defecto con sus ajustes en el banco 1.
El `.rbr` que escriben la canción y `Save .rbr…` es la versión 3 con el rack entero (sección 2;
la exportación también suena con las copias: test
`menu::rack_tests::the_whole_rack_is_saved_with_the_song_and_exported`). Los presets de STORE
(solo en la sesión) guardan el rack entero y sus trims (`MasterRack::store`).

**Tamaño y posición:** el ancho es fijo (`WINDOW_W`, 960 puntos) y solo se puede cambiar la
altura (mínimo 420, al abrir 1116, los 780 de antes y las cuatro máquinas,
o menos si la pantalla es baja). La primera vez que se abre en la
sesión queda centrada sobre el panel principal pero 38 puntos a la izquierda
(`window_start_center`), para que no quede tan centrada; después se queda donde el usuario la
deje.

**Zoom (`ZOOM`, barra superior; ajuste `rack_zoom`, 0.75x a 1.5x en pasos de 0.25):** a 1x el
rack se dibuja en su lugar. Con otro zoom (`zoomed_rack_ui`) se arma a su tamaño de 1x en una
subcapa que egui escala por el zoom (`set_transform_layer`, con el origen redondeado a un píxel
físico): gráficos y puntero pasan por la misma transformación, así que las perillas, los
tornillos, los puntos del gráfico del EQ y los cables de atrás (`patch.rs`,
`layer_transform_from_global`) siguen bajo el puntero. Lo que se rasteriza se rasteriza al tamaño
de pantalla, no al de 1x estirado (task-209):
- Las piezas SVG (perillas y punteros, maderas, la veta de las placas delante y detrás) piden su
  textura en píxeles físicos con el zoom incluido (`app::layer_pixels_per_point`: la densidad de
  la ventana por la escala de la capa), y se pintan en su rectángulo redondeado a esos mismos
  píxeles (`egui::paint_texture_at`): `Image::paint_at` de egui lo redondearía a los píxeles de
  la ventana, que en la capa con zoom no son los de la pantalla, y estiraría la textura hasta un
  píxel. Así cada pieza queda exactamente a un texel por píxel físico. El mosaico del escritorio (SKIN 3,
  `backdrop::tile_shape`) es de un texel por punto a cualquier densidad, como en el panel
  principal, por el zoom (`app::layer_scale`): sigue midiendo 256 puntos en pantalla y a cada
  zoom tiene la nitidez de 1x. La caché de texturas es la de siempre (por URI y tamaño): al
  cambiar el zoom se rasterizan los tamaños nuevos una vez (con vista previa si son muchos, como
  al redimensionar) y los del zoom anterior se descartan tras `PART_TEXTURE_FRAMES` cuadros sin
  usarse.
- El texto: al terminar el rack, cada texto de la capa se vuelve a componer con todos sus tamaños
  por el zoom (los glifos se rasterizan al tamaño de pantalla) y se escala por 1/zoom dentro de
  la capa; la capa lo vuelve a escalar, y cada glifo queda a un texel del atlas por píxel físico,
  como a 1x (`masterrack/zoom.rs`). Si al componerlo más grande se partiera en otras líneas,
  queda el de 1x.
  Solo se rehace el texto de la capa del zoom misma: un texto en una subcapa suya no se
  volvería a componer (hoy no hay ninguna; los tooltips y menús emergentes son capas propias sin
  zoom, y las imágenes de la columna de módulos son otra capa a escala que pasa por lo mismo).
- Las formas vectoriales (círculos, líneas, rectángulos) ya se teselaban después de la
  transformación, a tamaño de pantalla.

Las placas por dentro: cabecera (POWER, presets, `Load/Save .rbr`), medidores, MASTER IN (una
fila: título, TRIM, un deslizante horizontal como el LEVEL de F38-BCSH, del 30 % del ancho de la
placa, con la marca de 0 dB, y el valor a su lado; con un cable de CV, una marca turquesa bajo la
ranura; task-265; en la punta derecha el interruptor PAD -10 dB, como los ACTIVE, task-268),
STEREO (WIDTH, BASS MONO y su FREQ), ORB-EQ1 (SUB CLEAN con su LED y CUTOFF; gráfico de respuesta con un punto arrastrable por banda: horizontal =
frecuencia, vertical = ganancia, doble clic = ganancia 0; panel de la banda elegida con GAIN /
FREQ / Q (doble clic en FREQ o Q: el valor por defecto de esa banda, task-266) y
Estéreo-Mid-Side; cortes y salida), ORB-Vinyl (un disco que gira mientras
la canción toca, con la etiqueta del color de la cápsula; selector de cápsula MM / MC / CERAMIC /
SHELLAC 78, RPM 33/45 y las perillas CRACKLE, DENSITY, HISS, RUMBLE, WOW, FLUTTER, WEAR y MIX),
F38-BCSH (display de LEDs rojos y amarillos que se encienden desde el centro con el nivel de la
señal triturada, perillas RATE y BITS, selector deslizante Bitcrush / High Crush / Sine Crush,
perilla MIX y fader LEVEL),
ORB-Rotary (en la placa y la textura del resto del rack, en dos filas: arriba una ventana
apaisada con la bocina a la izquierda y el tambor a la derecha girando vistos desde arriba y los
dos micrófonos entre ellos, luego SLOW TRIM, la palanca SLOW/FAST, FAST TRIM, STOP rojo y la
perilla AUTO (OFF o 5000–30000 ms de a 10 ms, ± 1000 ms); abajo
un panel negro con DRIVE, CRUNCH/SMOOTH, X-OVER FREQ y ACCEL TRIM y otro con DOPPLER, BLEND,
MIC DIST, DRY/WET y VOLUME; `masterrack/rotary.rs`; detrás, dos válvulas del previo que brillan
en naranja con un leve parpadeo mientras la unidad está encendida, vistas a través de una
rejilla perforada que cubre toda la ventana),
saturación, compresor, ORB-ClassComp (tira para rotular, INPUT GAIN, THRESHOLD con SOFT KNEE,
RATIO con su escala impresa, medidor GAIN de 0 a −20 dB, SIDECHAIN con MIX / 808 / 909 / IN, la luz
ACTIVE (NO CABLE en IN sin cable), HPF y SOLO, ATTACK, RELEASE
con ADAPT, OUTPUT GAIN; `masterrack/classcomp.rs`) y ORB-LIMAX (limitador).

Si una perilla no está en el arte de la skin se usa la del 303, y si tampoco, `knob_22`.

**Rueda del ratón:** con el puntero sobre una perilla la rueda es de la perilla y la barra de
desplazamiento vertical de la ventana no se mueve (la entrada de scroll se consume en la perilla,
también si está bloqueada). Fuera de las perillas la rueda desplaza la ventana como siempre.

**Textura (`SKIN`, en la barra superior):** en SKIN 3 el fondo del rack usa la misma textura de
escritorio del panel principal, con el patrón y el tono que el usuario eligió en sus ajustes
(`backdrop::paint_surface`), y las placas son algo translúcidas; SKIN 2 es la veta del panel y en
SKIN 1 fondo y placas son lisos. Se guarda en los ajustes (`rack_texture`).

**Tornillos:** cada placa tiene cuatro. Los de METERS, ORB-EQ1, ORB-Vinyl y el compresor son
Phillips (cruz) y el resto de ranura plana (`screw_head`). Se giran con el ratón: clic y arrastrar
arriba (horario) o abajo (antihorario); al soltarlo mientras gira sigue girando y frena solo
(`ScrewTurn`, fricción exponencial). Cada tornillo empieza apretado, en un ángulo distinto
(derivado de su id). Hacia la izquierda (antihorario) se afloja sin límite; hacia la derecha
(horario) solo vuelve hasta la posición apretada y ahí para: un arrastre más allá cede como
mucho `SCREW_GIVE` (0,1 rad, unos 6 grados) y vuelve en un instante al soltar (`SCREW_SPRING`), y un
giro libre que llega a la posición apretada se detiene en seco, sin rebote. Es un detalle
escondido: el cursor no cambia sobre ellos y no se guarda nada en el `.rbr` ni en los ajustes.

**Presets del EQ (`EQ PRESET`, arriba del gráfico):** una lista de fábrica solo para el EQ
(`eq_presets()`): Flat, Smile (Loudness), Warm Low End, Air & Sparkle, Acid Bite (303), 808 Sub
Boom, 909 Punch, Mud Cleanup, Wide Top (Mid/Side), Dark Tape, Lo-Fi Radio y Telephone. Elegir uno
cambia solo los ajustes del EQ (bandas, cortes, salida); el resto del rack y el ACTIVE del EQ
quedan como estaban, y el preset del rack pasa a "(custom)". La lista muestra el preset que el EQ
tiene ahora, o "(custom)" si se tocó una perilla. No hay presets de EQ del usuario: lo que se
guarda (STORE, `.rbr`) es el rack entero.

**Presets de ORB-Vinyl (`VINYL PRESET`, arriba del disco):** igual que los del EQ, una lista de
fábrica solo para la unidad (`vinyl_presets()`): Default, Clean Pressing, Dusty Crate, Lo-Fi Beats,
Warped Record, Portable Player (cerámica, 45 rpm), Shellac 78 (shellac, 45 rpm: no hay 78), Worn
Out y Crackle Only. Cambia solo los ajustes de la unidad (cápsula, perillas, RPM, MIX); su ACTIVE
y el resto del rack quedan como estaban, y el preset del rack pasa a "(custom)". Sin presets del
usuario.

Presets de fábrica del rack: Default (bypass), Console Glue (estilo TG), Acid Club Punch, 90s Warehouse
Rave, Wide & Loud (Club, con EQ Mid/Side), Clean & Transparent Master, Warm Analog Tape.

## 6. Sobre el parecido con TG Mastering de Waves

El objetivo es el *carácter* de una consola de mastering tipo EMI TG: shelves anchos y suaves,
saturación cálida con nivel compensado, compresión de bus lenta con auto-release, limitador
transparente. No se ha podido comparar contra el plugin de Waves (no hay forma de medirlo desde
aquí), así que el parecido es de diseño, no medido. Para acercarlo habría que A/B con audio real
y ajustar: curvas de los shelves (Q), la curva de la saturación y los tiempos del compresor.

## 7. Compatibilidad Windows / Linux

Sin rutas con separadores fijos: las rutas son `Path`/`PathBuf` y el `.rbr` se deriva con
`with_extension`. Los archivos son UTF-8 y los finales de línea no importan para el lector TOML.
El DSP es Rust puro y determinista (sin dependencias de plataforma).

## 8. Pruebas

- Motor: 43 tests (`master_rack/tests.rs`): bypass exacto, rack neutro transparente, EQ (bandas,
  shelves, cortes 12/24 dB, Mid/Side, ganancia de salida), saturación (nivel, DC, armónicos),
  compresor (GR, rodilla, auto release), limitador (techo, true peak, retardo puro, rampas), LUFS
  contra la referencia EBU (–23 LUFS), correlación, sin clics al mover un control, cadena extrema
  finita y bajo el techo, procesado offline (duración, tiempo, cola). Vinilo: apagado por
  defecto, dos renders idénticos bit a bit (y tras `reset`), unidad apagada o rack en bypass sin
  efecto, retardo exacto de `VINYL_DELAY`, ruido solo con el transporte en marcha, cada cápsula
  con su respuesta (más de 1 dB de diferencia en alguna banda), el wow mueve la afinación, y la
  desafinación medida en los cruces por cero de un tono de 1 kHz es de ≈1,2 % con WOW al máximo,
  ≈0,6 % con FLUTTER al máximo y nula con las dos a cero.
- Registro (`master_rack/params/tests.rs`): tabla bien formada, claves congeladas, ida y
  vuelta de cada control por su valor normalizado, límites de rango, casos especiales, la regla
  de CV en cv −1/0/+1 y trim −100/0/+100 % para continuos, interruptores y selectores (con la
  histéresis), y un test que recorre los campos de `MasterRackSettings` (su forma `Debug`) y
  falla si uno no tiene entrada ni está en `NOT_CV_TARGETS`.
- ORB-LFO2000 y CV (`master_rack/lfo/tests.rs` y la sección del final de
  `master_rack/tests.rs`): divisiones ordenadas, formas de onda, LEVEL/OFF/PHASE/LAG/SHUFFLE,
  la perilla cruzada, los jacks y sus claves, un cable por jack; sin cables el rack da los
  hashes medidos antes de task-194 (también con el LFO cambiado), en bypass con cables nada
  cambia, dos renders modulados iguales (con las formas aleatorias), la misma salida con
  llamadas de 1024 o de 333 cuadros, el período sincronizado a 120 y 90 BPM y la fase al
  principio, tocar desde el principio reinicia los LFO, un cable mueve la ganancia de una banda
  dentro del trim (medido sobre un seno), un cable conmuta un interruptor en el umbral, y los
  medidores.
- UI: `rack_file` (ida y vuelta, rangos, errores, ruta hermana, archivo real) y `masterrack`
  (presets en rango y exportables a `.rbr`, presets del EQ en rango, con nombre único, que
  cambian la respuesta y se reconocen aunque el EQ esté apagado, mapeo de perillas y del
  gráfico).
- Patching (`masterrack/patch.rs` y `masterrack.rs`, task-196): cada control con un solo
  jack, nombres de los controles y tooltips, cables hechos en los dos sentidos, un cable por
  jack, mover cada punta, quitar soltando sobre nada y con Disconnect, filas de la franja; en
  egui sin ventana: arrastres reales del puntero a 1x, 1,5x y 0,75x (conectar, al revés, jack
  ocupado rechazado, mover entrada y salida, quitar) y cada cambio devuelto para el
  reproductor; con un cable en la mano se iluminan todas las entradas libres y no la ocupada;
  la perilla de trim girada con el puntero y el motor moviendo el control con el
  trim (+25 % y −25 % dan el mismo rango invertido, 12,5 % la mitad, 0 nada); el trim de
  una entrada sin cable sobrevive a guardar y restaurar y lo toma el próximo cable; la tabla
  `cv_trim` del `.rbr` va y vuelve (con entradas malas
  descartadas o limitadas y el cable ganando a la tabla); las alturas del frente y
  de atrás iguales y suficientes, y un jack por control más las 17 salidas, en TEXTURE OFF, 1 y
  2 a 0,75x, 1x y 1,5x.
- La columna y la edición (`masterrack/column/tests.rs`, task-207): la ventana entera en egui sin
  pantalla, con el puntero: MODULES la ensancha en `COLUMN_W` y deja cada placa en su lugar; cada
  tipo con su nombre y su frente en la skin; un tipo con 4 copias, o el rack lleno, no se arrastra;
  insertar entre dos módulos, mover, quitar por la columna y con Remove, a 0,75x, 1x, 1,25x y
  1,5x; todos los tipos; las placas fijas no se toman; Escape y soltar donde estaba no cambian
  nada; el desplazamiento en los bordes; el frente y la parte de atrás alineados para el *patch*
  por defecto, uno con copias, Splitter y Mixer, y uno vacío. También: una copia nueva empieza con
  ajustes, cables y trims por defecto; un rack nuevo suelta lo que hay en la mano; una perilla de
  ORB-EQ1 #2 es solo la suya; STORE guarda las copias; los anillos de ORB-LFO2000 #2 salen en la
  placa de cada instancia. En `plate.rs` y `back.rs`: las
  placas y los cables siguen al *patch*.
- El rack por las rutas de la app (`menu.rs`, `rack_tests`, task-207 y task-215): un rack con
  ORB-EQ1 #2 y ORB-LFO2000 #2, un cable de CV del LFO #2 al EQ #2, Splitter, Mixer, ORB-Vinyl
  movido arriba y trims en la instancia #2 se guarda con la canción (`save_to`) y vuelve igual
  al reabrirla; lo mismo con `Save .rbr…` y `Load .rbr…`; File > New, una canción sin `.rbr`,
  una con un `.rbr` roto y una sin `.rbr` después de la del rack dan el rack por defecto (con lo
  que estaba en la mano suelto y la columna como estaba); un `.rbr` de versión 2 carga el
  *patch* por defecto; y la exportación FLAC y WAV de 24 bits es igual byte a byte al render del
  motor por el mismo `RackSettings` (`process_interleaved_*_keyed`), distinto del de las
  primeras instancias solas.

## 9. Notas de integración

- `Command` del reproductor creció (el rack lleva más parámetros): se añadió
  `#![allow(clippy::result_large_err)]` en `orb-player` con su explicación.
- Cambios en archivos existentes: `app.rs` (`paint_part_rotated` pasa a `pub(crate)`, la petición
  del rack al navegador), `menu.rs` (.rbr al guardar/abrir, exportación, modos del navegador),
  `browser.rs` (modos `OpenRack`/`SaveRack`), `lib.rs` (`pub mod rack_file`),
  `orb-player/src/lib.rs` (el `allow`).

## 10. Preguntas abiertas

- (Resuelta, task-219 y task-220) Guardar en bypass una canción con `.rbr` reescribe el `.rbr`
  con `active = false`: la canción reabre en bypass con su rack.
- Los presets "Keep in list" se pierden al cerrar la app; se puede guardar un `.rbr` o añadir una
  carpeta de presets de usuario.
