# Master Rack modular: diseño (m-9)

Diseño del Master Rack modular de m-9 (task-202), antes de escribir código. Parte del rack fijo
que describe `docs/master_rack.md` (secciones 1 a 3d) y de las decisiones del usuario del
2026-12-12 (task-201). Las tareas task-203 a task-208 lo implementan; cada una actualiza este
documento cuando cambia algo de lo que aquí se fija.

**Marcas.** Cada punto lleva una:

- **[U]**: decisión del usuario (task-201, 2026-12-12). No se cambia sin otra decisión suya.
- **[D]**: decisión de diseño de este documento (task-202). Se puede revisar en las tareas que
  lo implementan, con nota en la tarea y en este documento.
- **[?]**: pendiente de una tarea `Decide:` del usuario. Hoy no queda ninguna: la única
  (task-212, la placa de entrada) la decidió el usuario el 2026-12-12 (1.2).

**Restricciones que vienen de antes y siguen** [U]:

- El rack conserva su tamaño y su aspecto de hoy (task-201 punto 5): la columna de módulos se
  agrega a la izquierda (2.1). La única excepción aprobada por el usuario es la placa de
  entrada, que se parte en dos (task-212, 1.2).
- El rack es un proceso posterior: en bypass la salida es la del motor original bit a bit, sin
  latencia (`docs/master_rack.md` sección 1), y `corpus_golden` sigue pasando.
- El *patch* por defecto da las mismas muestras que el rack fijo de hoy con los mismos ajustes
  (sección 9).
- El hilo de audio no reserva memoria (test `no_alloc` de orb-player) y los renders son
  deterministas.

Nombres de código que existen hoy (main `e4fcb4f`): `crates/orb-engine/src/master_rack.rs`
(`MasterRack`, `MasterRack::run`, `MasterRack::process_stereo_keyed`,
`MasterRack::control_block`, `MasterRack::set_filters`, `MasterRack::latency_samples`,
`MasterRackSettings::delay_paths`, `DelayPaths`, `KEY_LINE`, `Acc`, `finish_meters`,
`process_interleaved_f32_keyed`), `master_rack/params.rs` (`Unit`, `Param`, `ParamId`,
`apply_cv`, `CvHold`, `NOT_CV_TARGETS`), `master_rack/lfo.rs` (`CvOutput`, `CvCable`,
`CvPatch`, `LFO_BLOCK`), `master_rack/rotary.rs`, `master_rack/classcomp.rs`;
`crates/orb-player/src/lib.rs` (`Command::MasterRack`, `Garbage::MasterRack`, `Audio::call`,
`Audio::apply`, `Player::set_master_rack`); `crates/orb-ui/src/menu.rs` (`send_rack`),
`masterrack.rs`, `masterrack/back.rs` (`UNITS`, `DEFAULT_HEIGHTS`, `NAMES`, `CABLES`),
`masterrack/patch.rs` (`LFO_PLATE`), `rack_file.rs` (`VERSION = 3` desde task-206).
`settings.rs` ya no guarda nada del rack salvo sus preferencias de ventana (task-215).

## 1. El modelo de módulo

### 1.1 Los tipos de módulo

Un **módulo** es una placa del rack con su estado de DSP, sus puertos de audio, sus entradas y
salidas de CV y su latencia. Un **tipo** (`ModuleKind`, un `enum`) es la clase; una **instancia**
es una copia (1 a 4).

Fijos [U] (uno de cada, no se mueven, no se copian, no se quitan):

| Tipo | Puertos de audio | Hoy |
|---|---|---|
| `Header` | ninguno | la cabecera (POWER, presets, `Load/Save .rbr`) |
| `Meters` | ninguno (lee MASTER IN y MASTER OUT, 2.2) | los medidores |
| `MasterIn` | salidas `mix`, `key808`, `key909` | nuevo (task-201) |
| `MasterOut` | entrada `in` | nuevo (task-201) |
| `Machine` (cuatro instancias: 303 A, 303 B, 808, 909) | salida `out` | nuevo (task-275, sección 13) |

Movibles [U] (hasta 4 copias de cada uno y 24 en total):

| Tipo | Unidades del registro (`Unit`) | Audio | Latencia | Estado de hoy en `MasterRack` |
|---|---|---|---|---|
| `Lfo` | `Lfo` | ninguno; 17 salidas de CV | 0 | `lfo`, `lfo_settings`, `cv_hold`, `cv_cables` |
| `Eq` (con SUB CLEAN en su entrada, task-235) | `Eq` | `in` → `out` | 0 | `sub_clean_l`, `sub_clean_r`, `eq_low_cut`, `eq_high_cut`, `eq_bands`, `sm_eq_out` |
| `Stereo` [U, task-212] | `Stereo` | `in` → `out` | 0 | `side_hp`, `sm_width` |
| `Vinyl` | `Vinyl` | `in` → `out` | `VINYL_DELAY` (192) | `vinyl`, `vinyl_was_on` |
| `Bitcrush` | `Bitcrush` | `in` → `out` | 0 | `crush_hold`, `crush_phase`, `crush_low`, `sm_crush_mix`, `sm_crush_level` |
| `Rotary` | `Rotary` | `in` → `out` | `ROTARY_DELAY` (40) | `rotary`, `rotary_was_on` |
| `Saturation` | `Saturation` | `in` → `out` | 0 | `sat_l`, `sat_r`, `dc_l`, `dc_r`, `sm_sat_mix` |
| `Compressor` | `Compressor` | `in` → `out` | 0 | `comp_sidechain_l/r`, `comp_gr`, `comp_slow`, `sm_comp_makeup`, `sm_comp_mix` |
| `ClassComp` | `ClassComp` | `in`, `key_in` (15) → `out` (+ llave interna, 2.3) | 0 | `classcomp`, `sm_cc_in`, `sm_cc_out`, `key_line`, `key_pos` |
| `Limiter` | `Limiter` | `in` → `out` | `LOOKAHEAD_SAMPLES` (64) | `limiter_*`, `isp`, `sm_boost` |
| `Splitter` | ninguna (sin controles) | `in` → `out_a`, `out_b` | 0 | nuevo |
| `Mixer` | `Mixer` (nueva) | `in1`..`in4` → `out` | 0 | nuevo |

Lo que queda en el rack y no es de ningún módulo: `settings`, `meters`, `transport_playing`,
`song_tempo`, `song_ticks`, la grilla de control (`ctl_left`), la copia efectiva (`eff`,
`eff_valid`) y `was_playing`. `primed` y `filters_for` pasan a cada módulo (1.4). El estado de
los medidores globales (`k_shelf_*`, `k_high_*`, `lufs_*`, `correlation`) es del módulo fijo
`Meters`, y `sm_trim` de `MasterIn` [D].

### 1.2 La placa de entrada (task-212) [U]

Hoy la placa "INPUT / SUB CLEAN / STEREO" (`back.rs` `NAMES[3]`) junta tres unidades que en
la cadena **no son vecinas**: `MasterRack::run` hace trim, Sub Clean, **ORB-EQ1** y después
STEREO. Un módulo es un bloque de la cadena con una entrada y una salida, así que esa placa no
puede ser un solo módulo sin mover el EQ, y poner STEREO antes del EQ cambia las muestras (dos
procesos lineales conmutan en la teoría, no en coma flotante).

**Decisión del usuario (task-212, 2026-12-12): opción A.** La placa se parte: el INPUT TRIM
pasa al módulo fijo MASTER IN (el nivel de entrada del rack; el medidor IN queda después del
trim, igual que hoy) y SUB CLEAN y STEREO son dos módulos chicos con placa propia, movibles y
copiables como los demás. El *patch* por defecto suena igual muestra a muestra. El usuario
aceptó que el rack por defecto muestre dos placas más angostas donde había una: es la **única
excepción aprobada** a "el rack conserva su tamaño y su aspecto" (task-201 punto 5), solo para
esta placa.

Descartadas: B, una placa doble con dos secciones (A → EQ → B), único módulo con dos señales;
y C, trim, Sub Clean y STEREO seguidos con el EQ debajo, que deja de ser igual muestra a
muestra.

**Revertido para SUB CLEAN (decisión del usuario, task-234, 2026-12-18; lo aplica task-235)**
[U]. SUB CLEAN deja de ser un módulo: es la etapa de entrada de ORB-EQ1, en la placa del EQ
(LED SUB CLEAN y perilla CUTOFF al principio de la fila de abajo; atrás, sus dos jacks CV
`SUB ON` y `SUB CUTOFF` al principio de la tira del EQ). Cada copia del EQ tiene la suya (los
ajustes son el `sub_clean` del banco de la instancia). SUB CLEAN tiene su propio interruptor y
funciona con el EQ apagado; el EQ está en el camino si está encendido o si su SUB CLEAN lo está
(`EqModule::in_path`). `EqModule::process` corre por muestra el código del módulo de antes sin
cambios (las dos secciones en cascada por canal, en f64) y después los cortes, las bandas y la
ganancia: el *patch* por defecto, donde SUB CLEAN estaba justo antes del EQ, suena igual bit a
bit (`equivalence.rs`). Las claves pasan a `eq.sub_clean.enabled` y `eq.sub_clean.cutoff_hz`
(`eq#2.sub_clean.cutoff_hz`), en el mismo lugar de la tabla; el `.rbr` pasa a la versión 4
(8.1). STEREO sigue siendo un módulo propio. Quedan 12 tipos movibles y el *patch* por defecto
tiene 10 módulos.

Valores por defecto (decisión del usuario, task-236, 2026-12-19) [U]: SUB CLEAN queda encendido
a 25 Hz en todas partes, en el EQ del rack por defecto y en cada copia nueva del EQ que se
agrega (`SubCleanSettings::default`): una copia nueva del EQ corta debajo de 25 Hz aunque su EQ
esté apagado, lo que el usuario aceptó.

### 1.3 Interfaz: un *trait* estático y despacho por `enum` [D]

```rust
pub const MAX_COPIES: usize = 4;     // por tipo (task-201)
pub const MAX_MODULES: usize = 24;   // movibles, en total (task-201)
pub const SLICE: usize = LFO_BLOCK;  // 32: el trozo máximo que procesa un módulo

/// Audio entre módulos: estéreo en f64, como `l` y `r` dentro de `MasterRack::run` hoy.
pub type StereoBuf = [[f64; SLICE]; 2];

/// Lo que es igual para todos los módulos en un trozo.
pub struct SliceCtx {
    pub n: usize,                 // muestras del trozo, 1..=SLICE
    pub transport_playing: bool,
    pub smooth_k: f64,            // 1 - exp(-1 / (SMOOTH_SECONDS * SAMPLE_RATE))
}

pub trait RackModule: Default {
    /// Puertos de audio (1 y 1 casi siempre; Splitter 1 y 2; Mixer 4 y 1; Lfo 0 y 0).
    const INPUTS: usize;
    const OUTPUTS: usize;
    /// Si el módulo está en el camino de la señal (1.5, la regla de `delay_paths`):
    /// encendido, o con un cable de CV en su ON.
    fn in_path(bank: &MasterRackSettings, on_cabled: bool) -> bool;
    /// Su retardo en muestras cuando está en el camino (0 casi siempre).
    const LATENCY: usize;
    /// Vuelve al estado de un módulo recién puesto (el `Default`).
    fn reset(&mut self) { *self = Self::default(); }
    /// Procesa `ctx.n` muestras: `ins[i]` es la entrada `i` ya alineada (5) o silencio,
    /// `outs[j]` la salida `j`. `bank` son los ajustes de su instancia (7.1), los del panel o
    /// los efectivos del bloque de control. Suma a sus medidores en `acc`.
    fn process(
        &mut self,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        acc: &mut ModuleAcc,
    );
}
```

El estado vive en **un arreglo fijo por tipo** dentro del rack, `eq: [EqModule; MAX_COPIES]`,
`vinyl: [VinylModule; MAX_COPIES]`, etc., reservado entero al crear el rack. El plan (6) dice
qué `(tipo, instancia)` corre en cada paso, y el rack despacha con un `match` sobre
`ModuleKind` que llama al método del arreglo de ese tipo. Por qué:

- **Sin `dyn`** (los tipos del programa; desde task-250 hay además 24 huecos para módulos de
  terceros, que sí son `Box<dyn ExtModule>`, hechos fuera del hilo de audio: sección 14 y
  `docs/third_party_modules.md` 2.1). Un `Box<dyn RackModule>` por módulo reserva memoria al
  insertar; un arreglo de objetos `dyn` preasignados necesita igual un tipo concreto por hueco.
  El `match` sobre 13 tipos por trozo de 32 muestras cuesta lo mismo que una llamada indirecta y deja al compilador
  ver el bucle por muestra de cada módulo (como hoy, todo en línea).
- **Sin un `enum` de estados.** Un `enum ModuleState { Vinyl(Vinyl), .. }` en 24 huecos haría
  cada hueco tan grande como el mayor (`Vinyl`, unos 9 KiB: 8 KiB de sus dos búferes de
  512 f64, 2 × 512 × 8 B, y el resto de sus 12 filtros, fases y suavizadores) y
  mover un módulo movería su estado. Con arreglos por tipo el estado no se mueve nunca: un
  módulo es siempre el hueco `(tipo, instancia)`, y por eso sobrevive a cualquier cambio de
  *patch* (6.4).
- **Toda la memoria por adelantado** [U]: 4 huecos de cada tipo, aunque solo 24 se usen a la
  vez. El total (6.5) es menos de 1 MB.

Los 13 tipos movibles cuentan SUB CLEAN y STEREO como dos tipos (task-212, opción A, [U]; desde
task-235 SUB CLEAN es parte de ORB-EQ1 y son 12, 1.2):
todos son módulos de una entrada y una salida salvo Splitter, Mixer y `Lfo`, sin casos
aparte. El *trait* existe para que los 13 tipos tengan la misma forma y para los tests genéricos
(reset, determinismo, sin reserva); el rack no lo usa como objeto.

**Implementado en task-203** (`crates/orb-engine/src/master_rack/modules.rs`), con estas
precisiones sobre lo de arriba:

- Por ahora el rack tiene **un** módulo de cada tipo (campos `sub_clean`, `eq`, ...), no los
  arreglos por tipo; los arreglos, el plan, Splitter y Mixer llegan con task-204. `ModuleKind`
  tiene los 11 tipos movibles de hoy y `DEFAULT_PATCH` es su orden (2.1).
- `SliceCtx` lleva además `paths` (`DelayPaths` del banco: si vinilo, rotativo y limitador
  están en el camino), `key` (los buses `key808`/`key909` de MASTER IN del trozo, canal 0 y 1)
  y `key_delay` (cuánto espera la llave del ClassComp: hoy vinilo + rotativo según `paths`;
  con el grafo lo dará 5.2).
- `ModuleAcc` es `{ max: f32 }`: la GR máxima (compresor, ClassComp, limitador) o el pico del
  bitcrusher. MASTER IN y METERS no implementan el *trait* (entrada `f32` y sin puertos) y
  acumulan en sus propios campos (`input_peak`, `OutAcc`).
- `reset()` **conserva los coeficientes** de los filtros (como `MasterRack::reset` de
  siempre): solo vuelve el estado al de un módulo nuevo; el `Default` del *trait* sirve a los
  módulos sin filtros. Un módulo que entra en task-204 necesita además `set_filters(banco,
  true)`.
- El *trait* tiene `set_filters(bank, force)` (no-op por defecto): cada módulo con filtros
  guarda solo los parámetros de los suyos (`filters_for`: el corte del Sub Clean, el
  `MasterEqSettings`, el cruce del STEREO, la frecuencia del sidechain del compresor).
- **Medidores por módulo: todavía no.** `MasterRackMeters::modules` (1.5) no existe aún:
  con un módulo de cada tipo, el rack publica los campos de hoy (`compressor_gr_db`,
  `limiter_gr_db`, `crush_peak`, `classcomp_gr_db`, `vinyl_turn`, `rotary_*`, `lfo`,
  `lfo_sum`, `cv`) desde los `ModuleAcc` de esos módulos. El arreglo por tipo e instancia llega
  con los arreglos de instancias en task-204 (el supervisor le agrega ese criterio de
  aceptación; su texto está en las notas de task-203) y la UI lo lee por instancia en task-207.
- Una llamada vacía (0 cuadros) corre igual un trozo de 0 muestras: cada módulo se ceba y hace
  su preparación del trozo, como la cadena fija lo hacía antes de su bucle.
- `LfoModule` implementa el *trait* con 0 puertos y `process` vacío: sus LFO avanzan por
  bloque de control en `MasterRack::control_block`.
- La copia congelada de la sección 9 está en `master_rack/legacy/` (`mod.rs` y sus cuatro
  submódulos, copiados de `e4fcb4f` sin sus tests) y el test en `master_rack/equivalence.rs`.

### 1.4 Reglas para que el corte en módulos no cambie ninguna muestra [D]

`MasterRack::run` hace hoy una sola pasada por muestra por todas las unidades. Pasar a "cada
módulo procesa un trozo y pasa al siguiente" da las mismas muestras si se cumplen estas reglas
(task-203 las implementa y el test de la sección 9 las prueba):

1. **Cada unidad solo depende de su estado y de su entrada.** Hoy es así salvo la llave del
   sidechain (que pasa a ser una entrada del ClassComp, 2.3) y los medidores (punto 6).
2. **Los suavizadores avanzan en cada muestra aunque la unidad esté apagada.** Hoy
   `sm_trim`, `sm_width`, `sm_sat_mix`, `sm_comp_makeup`, `sm_comp_mix`, `sm_boost`,
   `sm_eq_out`, `sm_crush_mix`, `sm_crush_level`, `sm_cc_in` y `sm_cc_out` dan un paso por
   muestra pase lo que pase; cada módulo hace lo mismo con los suyos.
3. **El cebado (`primed`) es por módulo**, en su primer trozo, con los objetivos de ese trozo.
   Hoy es uno solo para todo el rack, en la primera llamada; en el *patch* por defecto todos los
   módulos corren desde la primera llamada, así que es lo mismo.
4. **El limitador alimenta su línea de retardo siempre**, también apagado y fuera del camino
   (hoy: "the delay line is fed even while the limiter is off"); solo la salida toma la muestra
   retrasada cuando está en el camino.
5. **La preparación por trozo es idempotente** con los mismos ajustes: `Vinyl::set_cartridge`,
   `Rotary::prepare`, el `sat_*.primed = false` con la saturación apagada, el reinicio del
   vinilo y del rotativo al encenderse (`vinyl_was_on`, `rotary_was_on`). Hoy sin cables `run`
   corre una vez por llamada y con cables una vez por bloque de 32; con módulos corre por trozo
   de hasta `SLICE`. Un módulo cuya preparación no sea idempotente guarda la copia de los
   ajustes con que se preparó y no la repite.
6. **Medidores.** Los máximos (`max_comp_gr`, `crush_pk`, ...) no dependen del orden. Las
   sumas (`sum_ll`, `sum_rr`, `sum_lr`, la sonoridad) se hacen muestra a muestra en `Meters`
   sobre la entrada de MASTER OUT, en el mismo orden de hoy. El pico IN se mide en MASTER IN
   después del trim, como hoy.
7. **Los filtros por módulo.** `set_filters` se reparte: cada módulo recalcula sus
   coeficientes cuando cambian sus parámetros (su propio `filters_for`), conservando el estado,
   igual que hoy. `recalculate_filters` (al llegar ajustes nuevos) los recalcula todos.
8. **Las dos ramas de `process_stereo_keyed` quedan como están**: sin cables de CV una pasada
   con los ajustes del panel; con cables, bloques de control de `LFO_BLOCK` en la grilla que
   empieza en el render, y la grilla reinicia cuando se enchufa el primer cable (`eff_valid`).
   Solo cambia lo que hoy hace `run`.
9. **El audio entre módulos es f64** (puertos `StereoBuf`): hoy `l` y `r` no se redondean a
   f32 hasta la salida (`*l_sample = l as f32`). Guardar f32 entre módulos redondearía.

### 1.5 Puertos, CV, latencia, reset y medidores de cada módulo [D]

- **Puertos de audio.** Todos estéreo. Una entrada sin cable es silencio. Las salidas de llave
  de MASTER IN (`key808`, `key909`) llevan el bus mono en los dos canales.
- **Splitter.** Una entrada, dos salidas iguales (`out_a`, `out_b`, copias exactas), sin
  controles ni latencia. Es la única forma de mandar una señal a dos sitios (3.3).
- **Mixer de 4 canales.** Cuatro entradas estéreo, una salida. Por canal: LEVEL (−60 a +6 dB,
  −60 es apagado, por defecto 0 dB) y PAN como balance (−1 a 1; `gl = min(1, 1 − p)`,
  `gr = min(1, 1 + p)`; en el centro los dos valen 1). Sin nivel general (lo da el módulo
  siguiente). Las ganancias se suavizan por muestra (`SMOOTH_SECONDS`), como las demás. La
  salida es `in1·g1 + in2·g2 + in3·g3 + in4·g4` en f64, en ese orden; con todo en 0 dB y al
  centro es la suma exacta (`10f64.powf(0.0)` es exactamente 1,0 y el balance al centro 1,0).
  **−60 dB es ganancia cero exacta**: con `level_db <= −60` el objetivo de la ganancia es
  `0.0`, no `10^(−3)`, y el suavizador llega a 0 (su paso `cur + k·(0 − cur)` decae; al
  llegar por debajo de `1e-30` se pone en 0,0 exacto), así que un canal apagado suma `±0` y no
  cambia ningún bit de los demás. Registro (unidad nueva `Unit::Mixer`, claves agregadas **al
  final** de la lista congelada): `mixer.ch1.level_db`, `mixer.ch1.pan`, ... `mixer.ch4.pan`.
  Ajustes: `MixerSettings` en el banco (7.1).
- **Entradas de CV.** Las de hoy: un jack por control del registro de las unidades del módulo
  (`params::ids_of`), con su trim. **Salidas de CV:** solo `Lfo` (las 17 de `CvOutput`).
- **Latencia.** Vinyl 192, Rotary 40, Limiter 64 cuando están en el camino (`in_path`, 5.3);
  todos los demás 0. La latencia del rack sale del grafo (5).
- **Reset.** `reset()` deja el estado de un módulo recién creado (hoy `MasterRack::reset`
  campo por campo; con módulos, el `Default` de cada uno). `MasterRack::reset` resetea todos los
  huecos y los medidores.
- **Medidores.** Cada módulo suma a su `ModuleAcc` en la llamada y al final se publican en
  `MasterRackMeters::modules` (un arreglo fijo por tipo e instancia: GR del compresor, del
  ClassComp y del limitador, el pico del bitcrusher, el giro del vinilo y del rotativo, las
  salidas de cada LFO y su `cv`). Los campos de hoy (`compressor_gr_db`, `limiter_gr_db`,
  `crush_peak`, `classcomp_gr_db`, `vinyl_turn`, `rotary_*`, `lfo`, `lfo_sum`, `cv`) se siguen
  llenando con la **instancia de número más bajo presente** hasta que la UI lea por instancia
  (task-207). La placa METERS muestra COMP y LIMIT de esa misma instancia.

## 2. Los módulos fijos

### 2.1 Orden de la ventana

De arriba abajo: **cabecera, METERS, MASTER IN**, desde task-275 las cuatro placas de las
máquinas (sección 13), los módulos movibles, **MASTER OUT**. Qué
es fijo es [U] (task-201 punto 3: la cabecera, MASTER IN arriba, los medidores, MASTER OUT
abajo). El orden es [U], **decisión task-216**: METERS queda debajo de la cabecera, donde
estaba, y MASTER IN es la primera placa de la señal, justo debajo (el texto de task-201 los
nombraba al revés). Los movibles del
*patch* por defecto, en el orden de hoy: ORB-LFO2000, ORB-EQ1 (con SUB CLEAN en su entrada
desde task-235), STEREO, ORB-Vinyl, F38-BCSH, ORB-Rotary, SATURATION, ORB-VCA200,
ORB-ClassComp, ORB-LIMAX (10 de 24; eran 11 con SUB CLEAN como módulo).

**La columna de módulos** [U, task-201 punto 5; la implementa task-207]. A la **izquierda**
del rack, una columna lista los tipos de módulo movibles con su nombre y una imagen chica de
su frente (en la skin y la textura del rack). Se muestra u oculta con un control; mientras se
ve, la ventana se ensancha en el ancho de la columna y el rack conserva su tamaño y aspecto.
Arrastrar un tipo de la columna al rack lo **inserta** entre los dos módulos donde se suelta
(auto-ruteado, 4); arrastrar un módulo dentro del rack lo **mueve** (también auto-ruteado);
las **flechas** de la parte de atrás (task-258) lo mueven un lugar **sin tocar ningún cable**;
arrastrarlo de vuelta a la columna, o la acción Remove, lo **quita**. Los fijos no se mueven ni
se quitan. La columna muestra el límite de copias (4 por tipo, 24 en total, 3.2): un tipo en su
límite, o el rack lleno, no se puede arrastrar.

**Implementado (task-207)**: `crates/orb-ui/src/masterrack/plate.rs` (la lista de placas de un
*patch*, delante y detrás) y `masterrack/column.rs` (la columna y los arrastres); cómo se usa está
en `docs/master_rack.md` sección 5. Lo que este documento no fijaba: la columna mide 224 puntos,
no sigue el ZOOM y está oculta al abrir el programa; un módulo se toma por la fila de su título y
Remove está en su clic derecho; un módulo insertado entra con los ajustes por defecto de su tipo
(también si su banco tenía otros); soltar un módulo donde estaba no rehace sus cables.

**Implementado (task-208)**: los cables de audio se conectan, mueven y quitan a mano en la parte
de atrás con la misma interacción que los de CV (un cable por puerto en las dos puntas; un cable
que cerraría un ciclo se rechaza con un anillo rojo en el jack y la razón en la barra de
estado), y el Splitter y el Mixer tienen sus frentes (el Mixer con LEVEL y PAN por canal y sus 8
jacks de CV). Cómo se usa: `docs/master_rack.md` secciones 3d y 5.

### 2.2 MASTER IN, METERS y MASTER OUT

- **MASTER IN** [U]: lo que sale de ReBirth. Salidas: `mix` (la mezcla por el INPUT TRIM, que
  está aquí por la decisión task-212, 1.2), `key808` y `key909` (los buses de los canales
  del TR-808 y del TR-909 que hoy llegan a `process_stereo_keyed` como `key`, sin trim). Su trim es
  `input.trim_db` del banco 1. El PAD (task-268, `input.pad`, apagado por defecto) resta otros
  10 dB a `mix`, no a `key808` ni `key909`.
- **METERS** [U fijo; D qué mide]: IN = la salida `mix` de MASTER IN (después del trim, como
  hoy `input_peak_*`); OUT, RMS, LUFS y correlación = la entrada de MASTER OUT (como hoy después
  del limitador). Sin puertos de audio.
- **MASTER OUT** [U]: una entrada estéreo `in`; es lo que se oye y se exporta. Sin cable, el
  rack da silencio [D] (con el rack encendido; en bypass manda la regla de oro). La latencia del
  rack es la de su entrada (5).
- **ORB-LFO2000** [U] es movible y copiable, solo con salidas de CV. Su posición no cambia el
  sonido.

### 2.3 La llave del sidechain [D]

Hoy ORB-ClassComp elige la llave con KEY (MIX, 808, 909) y el rack la retrasa lo mismo que el
audio antes del compresor (`key_line`, `key_delay` = vinilo + rotativo). En el rack modular:

- KEY sigue igual. Con 808 o 909 la llave viene **siempre de MASTER IN por dentro**, sin cable,
  a **cada** instancia de ORB-ClassComp, retrasada lo que hace falta para quedar en tiempo con
  la entrada de audio de esa instancia (5.2). Con MIX es su propia entrada, sin retardo.
- Las salidas `key808` y `key909` de MASTER IN son además salidas de audio comunes: un cable
  puede llevarlas a un módulo o al mixer (procesar la batería en paralelo, por ejemplo). Eso
  no cambia la llave interna.
- Desde task-283, ORB-ClassComp tiene además un jack KEY IN: la llave desde cualquier punto del
  *patch* (sección 15).

## 3. El modelo del *patch*

### 3.1 Estructuras [D]

Los huecos y los tipos ya no son solo los fijos de abajo: task-250 agrega a `RackPatch` y a
`RackSettings` los de los módulos de terceros (sección 14).

```rust
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ModuleRef { pub kind: ModuleKind, pub inst: u8 }   // inst 0..=3 es #1..#4

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PortRef { pub module: ModuleRef, pub port: u8 }    // puerto de entrada o de salida

/// El patch: fijo, `Copy`, sin `Vec` (viaja al hilo de audio, 6).
#[derive(Clone, Copy, PartialEq)]
pub struct RackPatch {
    /// Los módulos movibles de arriba abajo (`len` usados).
    order: [ModuleRef; MAX_MODULES],
    len: u8,
    /// Los cables de audio, uno por puerto de entrada: el hueco de una entrada (tabla fija
    /// `input_slot(kind, inst, port)`) guarda la salida que la alimenta. 11 tipos de una
    /// entrada × 4 + Mixer 4 × 4 + MASTER OUT = 61 huecos.
    audio: [Option<PortRef>; INPUT_SLOTS],
}

/// Todo lo que el panel y los archivos dan al rack.
#[derive(Clone, Copy, PartialEq)]
pub struct RackSettings {
    pub active: bool,                               // POWER (sale de MasterRackSettings)
    pub banks: [MasterRackSettings; MAX_COPIES],    // ajustes por instancia (7.1)
    pub patch: RackPatch,
    pub cv: CvPatch,                                // cables de CV por instancia (7.3)
}
```

`MasterRackSettings` queda como **un banco**: los ajustes de una instancia de cada unidad.
`active` y `cables` salen de él hacia `RackSettings` (task-204); `NOT_CV_TARGETS` queda vacío
y el test que recorre los campos sigue valiendo. Hasta task-204, task-203 trabaja con el
`MasterRackSettings` de hoy como banco 1.

### 3.2 Límites [U] y errores [D]

- Hasta 4 instancias por tipo movible y 24 movibles en total; los fijos no cuentan. Una
  instancia nueva toma el número libre más bajo y lo conserva toda su vida (al quitar #1, #2
  sigue siendo #2: sus claves y sus cables no cambian).
- Errores (`PatchError`, ampliado): `KindFull` (ya hay 4), `RackFull` (ya hay 24), `Fixed`
  (mover o quitar un fijo), `InputTaken`, `OutputTaken`, `Cycle`, `NoSuchPort`.

### 3.3 Cables de audio [D]

- **Una entrada toma un cable** y **una salida da un cable**: la señal se reparte solo con el
  Splitter. Es lo que hacen hoy los cables de CV (`CvPatch::plug`, uno por jack) y lo que
  pide tener un Splitter (task-201): con salidas que alimentan varias entradas no haría falta.
  La interacción de la parte de atrás (apretar un jack con cable levanta esa punta) sigue
  igual para el audio.
- Un cable va de una salida a una entrada, de cualquier módulo a cualquiera (MASTER IN y
  MASTER OUT incluidos), salvo que **cierre un ciclo**: al enchufar `from → to` se busca (DFS
  sobre los cables, sin reservar memoria: arreglos fijos de 27 módulos) un camino de `to.module`
  a `from.module`; si lo hay, o si es el mismo módulo, `Cycle`.
- Los cables de CV siguen como hoy, pero direccionados por instancia (7.3).

### 3.4 Orden de proceso [D]

- Orden topológico (Kahn) del grafo de audio; entre módulos listos, primero el de menor nodo
  (tipo y copia, `ModuleRef::node`), no el que está más arriba en el rack (task-258). Así el
  orden es determinista, en el *patch* por defecto es el de hoy, y mover un módulo sin tocar
  sus cables da el mismo plan: el reproductor no cambia nada ni atenúa.
- MASTER IN va primero; METERS y MASTER OUT al final.
- Un módulo sin cables **corre igual**, en el orden que le toca (su estado y sus medidores siguen
  vivos; su salida no va a ningún lado).
- Los `Lfo` corren al empezar cada bloque de control, como hoy (`control_block`), no en el
  orden de audio.

## 4. Auto-ruteo (task-201 punto 2) [U el principio; D las reglas]

**Vecinos.** Para una posición del rack, `A` es el módulo más cercano **arriba** con salida de
audio (MASTER IN cuenta; los `Lfo` se saltan) y `B` el más cercano **abajo** con entrada de
audio (MASTER OUT cuenta). **Puertos principales:** la salida 0 (`out`, `out_a` del Splitter,
`mix` de MASTER IN) y la entrada 0 (`in`, `in1` del Mixer). Un módulo que solo alimenta KEY INs se
salta, y el cable que va a uno no se abre (15.5).

**Insertar `M` entre `A` y `B`** (después de comprobar los límites). Un módulo con audio entra
siempre en la cadena en el lugar donde se suelta (task-259); vale la primera regla que se
pueda:

1. Si hay un cable `A.salida0 → B.entrada0`, `M` entra en él: se quita y se ponen
   `A.salida0 → M.in` y `M.out → B.entrada0`.
2. Si no, y `A.salida0` va a alguna entrada `X`: `M` entra en ese cable, `A → M → X` (justo
   después del módulo de arriba).
3. Si no, y a `B.entrada0` la alimenta alguna salida `Y`: `M` entra en ese cable,
   `Y → M → B`.
4. Si no, `A.salida0` y `B.entrada0` están libres: se ponen `A.salida0 → M.in` y
   `M.out → B.entrada0`.

Un `Lfo` no tiene audio: no se cablea nada. Entrar en un cable que ya existe (reglas 1 a 3) no
puede cerrar un ciclo (`Y → M → X` sería un ciclo solo si `Y → X` ya lo fuera) y no toca ningún
otro cable. Las reglas miran los puertos principales: con un Splitter arriba, `out_a`; con
`out_a` libre y solo `out_b` cableado, siguen la regla 3 o la 4.

**Ciclos** [D]. En la regla 4 cada cable pasa por la misma prueba de ciclo que un cable a mano
(3.3). Un cable que cerraría un ciclo **no se pone** (se salta ese cable, no se rechaza la
operación): el módulo queda insertado o movido, con ese puerto libre, y la UI lo avisa en la
barra de estado. Solo puede pasar con la salida de `M`, cuando cables hechos a mano ya llevan
de `B` a `A`. Ejemplo: el usuario cableó a mano `limiter.out → splitter.in` y
`splitter.out_a → eq.in` con ORB-EQ1 arriba de ORB-LIMAX, y la entrada de ORB-LIMAX quedó
libre; insertar un SATURATION entre ORB-EQ1 (`A`) y ORB-LIMAX (`B`) con `eq.out` libre pone
`eq.out → saturation.in` y salta `saturation.out → limiter.in`, que cerraría
`limiter → splitter → eq → saturation → limiter`. El orden de las pruebas es fijo: primero el
cable de entrada (`A → M`), después el de salida (`M → B`).

**Lo que se ve al arrastrar** (task-259). La UI aplica la misma operación a una copia del
*patch* (`column.rs`, `preview`): la tarjeta del módulo en la mano dice entre quiénes queda por
los cables que tendrá (`ORB-EQ1 > new > STEREO`; `here` para un módulo movido), una línea marca
el lugar en el rack y, de atrás, el cable que se va a abrir queda resaltado.

**Quitar `M`:**

1. `X` = la salida que alimenta `M.in`, `Y` = la entrada que alimenta `M.out` (si hay).
2. Se quitan todos los cables de audio de `M` y todos sus cables de CV (de sus entradas y, si
   es un `Lfo`, de sus salidas), con los trims de sus entradas.
3. Si había `X` y `Y`, se pone `X → Y` (curar el hueco; no puede cerrar un ciclo porque
   `X → M → Y` ya existía).

**Mover `M`** de una posición a otra: quitar con curación **solo los cables de audio** del
puerto principal y del resto de sus puertos de audio, e insertar en la nueva posición con las
reglas de insertar, incluida la regla 4 (un cable que cerraría un ciclo se salta). Conserva
instancia, ajustes, estado y **sus cables de CV**. La curación de la salida vieja (`X → Y`)
nunca cierra un ciclo; si en la nueva posición se salta un cable, el módulo queda movido con
ese puerto libre.

**Cables hechos a mano.** No hay marca de "cable automático": las reglas miran los cables que
hay en ese momento, sean de quien sean, y solo tocan (a) el cable que abren y cierran a través
de `M`, (b) los cables del propio `M` y (c) el cable de curación `X → Y`. Nunca otro cable. Con
las flechas de atrás (task-258) un módulo cambia de lugar sin cambiar cables, así que los
vecinos en pantalla pueden no estar cableados entre sí: valen las reglas 2 y 3.

Ejemplos con el *patch* por defecto:

- Insertar ORB-EQ1 #2 entre ORB-Vinyl y F38-BCSH: el cable `vinyl.out → bitcrush.in` se
  reemplaza por `vinyl.out → eq#2.in` y `eq#2.out → bitcrush.in`.
- El usuario sacó `vinyl.out` a un Splitter a mano (`vinyl.out → splitter.in`,
  `splitter.out_a → bitcrush.in`, `splitter.out_b → mixer.in2`) e inserta un EQ entre el vinilo
  y el Splitter en el rack: `A` es ORB-Vinyl, `B` el Splitter, y como existe
  `vinyl.out → splitter.in`, el EQ entra en medio. Los cables del Splitter no se tocan.
- Quitar ORB-Rotary del *patch* por defecto: `bitcrush.out → saturation.in` cura el hueco.

## 5. Compensación de latencia

### 5.1 La regla [D]

Para cada módulo `m`, en orden topológico:

- `L_in(m, i)` = `L_out` de la salida que alimenta su entrada `i` (0 sin cable).
- `A(m)` = el máximo de `L_in(m, i)` sobre sus entradas con cable (0 si no tiene).
- Cada entrada `i` se retrasa `d(m, i) = A(m) − L_in(m, i)` antes de entrar (una línea de
  compensación). Solo hace falta donde se juntan caminos: las entradas del Mixer, la llave de
  ORB-ClassComp y su KEY IN con cable (15); un módulo de una entrada tiene `d = 0`.
- `L_out(m)` = `A(m) + lat(m)`, con `lat(m)` = su `LATENCY` si está en el camino (5.3), si no 0.
  Las dos salidas del Splitter tienen la misma `L_out`.
- `L_out(MasterIn) = 0` para sus tres salidas.
- **La latencia del rack** (`latency_samples`) es `L_in(MasterOut)` (0 sin cable), y 0 en bypass.
  La exportación la compensa como hoy (`process_interleaved_f32_keyed`: descarta las primeras
  `latency_samples` muestras y rellena la cola con silencio).

### 5.2 La llave de ORB-ClassComp [D]

La llave (808 o 909) sale de MASTER IN con `L = 0`, así que se retrasa `d_key = A(cc)`: la
latencia del audio en la entrada de esa instancia. Es la generalización de `key_delay` de hoy
(vinilo + rotativo antes del compresor). La línea guarda los dos buses (808 y 909) como hoy
`key_line`, y se escribe en cada muestra aunque KEY sea MIX.

### 5.3 Una unidad conmutada por CV no mueve la línea de tiempo [D]

Generaliza la regla de hoy (`delay_paths`, revisión 1 de task-194) a instancias.

`MasterRackSettings::delay_paths` se generaliza por instancia: `in_path(m)` = su ON encendido
en el banco **o** un cable de CV en su ON (`vinyl.enabled`, `rotary.enabled`,
`limiter.enabled` de esa instancia: `vinyl#2.enabled` para la #2). Mientras el cable la apaga,
sigue en el camino con la señal seca por el mismo retardo (como hoy: vinilo con MIX a 0,
ORB-Rotary con DRY/WET a 0 y VOLUME a 0 dB, el limitador sin ganancia). Así `L_out`, las `d` y
la latencia del rack no cambian al conmutar. Conmutar el ON desde el **panel** (o enchufar y
desenchufar un cable en un ON apagado) sí cambia la latencia. Desde task-270 la línea de tiempo
no salta: el rack guarda la que corre (`Crossing`) y pasa de la vieja a la nueva con un fundido de
10 ms (441 muestras, `t²(3 − 2t)`; `latency_samples` ya informa la nueva), a la vez en los tres
lugares que esperan: el módulo (seco contra retrasado), las líneas de compensación del Mixer y la
llave de cada ORB-ClassComp. No hay *duck*: medido con ruido blanco en ventanas de 64 muestras, el
nivel baja a lo sumo 2,3 dB más que en la señal quieta, y con el *duck* de 6.3 baja 12 dB. Lo que
se oye es un peine de 10 ms. Un cambio que llega durante un cruce espera a que termine. Un cambio
de plan, `reset()` y el bypass olvidan la línea de tiempo: la siguiente se toma en el acto.

### 5.4 Dónde se calcula [D]

Las `L` y las `d` se calculan **en el hilo de audio al empezar cada trozo**, desde el orden del
plan y los ajustes efectivos del trozo: unas 27 sumas y máximos sobre arreglos fijos, sin
reservar memoria. Es lo que hace hoy `run` con `key_delay` en cada llamada. El plan (6) lleva
solo la topología.

### 5.5 Ejemplo [D: aplica las reglas de 5.1 a 5.3]

*Patch* por defecto con vinilo, ORB-Rotary, ORB-ClassComp (KEY 909) y el limitador encendidos:

| Módulo | `A` | `lat` | `L_out` |
|---|---|---|---|
| MASTER IN | 0 | 0 | 0 |
| ORB-EQ1 (con SUB CLEAN), STEREO | 0 | 0 | 0 |
| ORB-Vinyl | 0 | 192 | 192 |
| F38-BCSH | 192 | 0 | 192 |
| ORB-Rotary | 192 | 40 | 232 |
| SATURATION, ORB-VCA200 | 232 | 0 | 232 |
| ORB-ClassComp | 232 (llave: `d_key = 232`) | 0 | 232 |
| ORB-LIMAX | 232 | 64 | 296 |
| MASTER OUT | 296 | | |

`d_key = 232 = VINYL_DELAY + ROTARY_DELAY` es el `key_delay` de hoy, y 296 es el
`latency_samples` de hoy (64 + 192 + 40): el *patch* por defecto da los mismos números.

Dos caminos paralelos que se juntan en el Mixer, y la llave:

```
MASTER IN.mix → SPLITTER.in
SPLITTER.out_a → ORB-Vinyl (192) → MIXER.in1
SPLITTER.out_b → ORB-LIMAX #1 (64) → ORB-Rotary (40) → MIXER.in2
MIXER.out → ORB-ClassComp (KEY 909) → ORB-LIMAX #2 (64) → MASTER OUT.in
```

| Punto | Cuenta | Valor |
|---|---|---|
| `L_out(Splitter)` | 0 + 0 | 0 |
| `L_out(Vinyl)` | 0 + 192 | 192 |
| `L_out(LIMAX #1)` | 0 + 64 | 64 |
| `L_out(Rotary)` | 64 + 40 | 104 |
| `A(Mixer)` | máx(192, 104) | 192 |
| `d(Mixer, in1)` | 192 − 192 | 0 |
| `d(Mixer, in2)` | 192 − 104 | **88** |
| `L_out(Mixer)` | 192 + 0 | 192 |
| `d_key(ClassComp)` | `A` = 192, la llave llega con 0 | **192** |
| `L_out(LIMAX #2)` | 192 + 64 | 256 |
| `latency_samples` | `L_in(MASTER OUT)` | **256** |

Un impulso en MASTER IN llega a las dos entradas del Mixer y sale en la muestra 192 como un solo
impulso (las dos copias alineadas), sin peine; el golpe del 909 que ve el ClassComp está en
tiempo con ese audio; la exportación descarta 256 muestras al principio y agrega 256 de silencio
al final. Si un cable de CV maneja el ON de ORB-LIMAX #1, al apagarlo `d(Mixer, in2)` sigue en
88 (5.3).

### 5.6 Tamaño de las líneas [D]

El camino más largo posible es 4 × (192 + 40 + 64) = 1184 muestras (cuatro vinilos, cuatro
rotativos y cuatro limitadores en serie) sin módulos de terceros, y 8000 con ellos
(`MAX_PATH_LATENCY`; un *patch* que pasa de ahí se rechaza con `PatchError::LatencyFull`,
`docs/third_party_modules.md` 2.5). Las líneas de compensación tienen `COMP_LINE = 8192`
muestras (2048 hasta task-250; potencia de 2, sobra para un trozo), en f64 estéreo: 128 KiB cada
una. Hay una por entrada de Mixer (4 × 4 = 16) y una de llave por ClassComp (4, reemplaza
`KEY_LINE = 256`): 20 líneas, 2,5 MiB, reservadas al crear el rack. Desde task-283 cada ClassComp
tiene dos más, la del audio y la de KEY IN: 28 líneas, 3,5 MiB. Un reset limpia solo las que
se usaron.

## 6. Tiempo real: el plan y el cambio de *patch*

### 6.1 La entrega que existe hoy (código de main `e4fcb4f`; se conserva [D])

Los ajustes del rack ya llegan al hilo de audio sin cerrojos ni reservas, por la cola de
comandos de orb-player (`crates/orb-player/src/lib.rs`):

1. La UI llama `Player::set_master_rack(settings)` (desde `menu.rs`, `send_rack` y dos lugares
   más), que hace `Box::new` **en el hilo de la UI** y empuja `Command::MasterRack(Box<..>)` a
   la cola `rtrb` (`COMMANDS` = 1024, reservada al crear el `Player`).
2. `Audio::call`, al empezar cada llamada de 1024 cuadros, saca comandos mientras queden
   `GARBAGE_PER_COMMAND` huecos libres en la cola de basura, y `Audio::apply` hace
   `self.master_rack.settings = *settings; self.master_rack.recalculate_filters();
   self.throw(Garbage::MasterRack(settings))`: copia, y devuelve la caja.
3. La caja vuelve por la cola `rtrb` de basura (`GARBAGE` = 64) y la UI la libera en
   `Player::collect_garbage` (lo llama `Player::send`). El hilo de audio solo mueve punteros.

### 6.2 El plan y el comando nuevo [D]

```rust
/// Lo compilado de un `RackPatch`: fijo, `Copy`, sin `Vec`.
#[derive(Clone, Copy, PartialEq)]
pub struct RunPlan {
    steps: [Step; MAX_STEPS],   // MAX_STEPS = 24 + MASTER IN + METERS + MASTER OUT
    len: u8,
    lfos: [ModuleRef; MAX_COPIES], lfo_len: u8,
    occupied: u128,             // bit por hueco (tipo, instancia): quién está en el rack
}   // u64 hasta task-250, que también agrega qué módulo de terceros hay en cada hueco
#[derive(Clone, Copy, PartialEq)]
struct Step {
    module: ModuleRef,
    /// Por entrada: de qué paso y qué salida viene (índice en los búferes del plan), o nada.
    inputs: [Option<(u8, u8)>; 4],
    out_base: u8,               // su primer búfer de salida
}

// desde task-250 no es `Copy`, lleva también las instancias que entran y sus campos son privados
pub struct RackUpdate { settings: RackSettings, plan: RunPlan, ext: ExtSlots }
// orb-player: Command::MasterRack(Box<RackUpdate>), Garbage::MasterRack(Box<RackUpdate>)
```

- `RunPlan::compile(&RackPatch) -> Result<RunPlan, PatchError>` corre **fuera del hilo de
  audio**: en la UI antes de `set_master_rack`, y en la exportación al empezar
  (`process_interleaved_*`). El ciclo ya se rechazó al enchufar (3.3); `compile` lo vuelve a
  comprobar.
- El comando sigue siendo uno: la caja lleva ajustes y plan juntos, así nunca llega un plan
  sin sus ajustes ni al revés.

### 6.3 En el hilo de audio [D]

- **Cada comando reemplaza a `next`.** Al sacar la cola, `Audio::apply` no aplica un
  `Command::MasterRack` en el acto: lo guarda en `next: Option<Box<RackUpdate>>`, y si ya había
  uno, el nuevo lo **reemplaza** y el viejo va a la basura en el acto (cubierto por la reserva
  de su propio comando). Como la UI manda siempre ajustes y plan juntos, lo que dice el último
  comando es el estado completo que quiere la UI: un comando solo de ajustes que llega
  mientras espera un cambio de plan lleva ese plan nuevo y no se pierde, y uno viejo nunca
  pisa a uno más nuevo (la cola es FIFO). Así vale "el último gana" para ajustes y plan a la
  vez.
- Después de sacar la cola, si hay `next`, se compara con lo que corre:
  - **Mismo plan** (`next.plan == self.plan`): solo ajustes, exactamente como hoy (copiar,
    recalcular filtros, devolver la caja). Los suavizadores evitan los clics. Vale también si
    un cambio de plan y su vuelta atrás llegaron en la misma tanda: no hay *duck*.
  - **Plan distinto**: en la llamada que empieza:
  1. las primeras `SWAP_FADE` = 64 muestras corren con el plan y los ajustes **viejos**, con la
     salida multiplicada por una rampa de coseno de 1 a 0;
  2. cambia: `mem::swap` del plan y los ajustes con los de la caja; **resetea los huecos que
     entran** (`plan.occupied & !viejo.occupied`, reset de arreglos fijos, sin reservar); los
     que salen solo dejan de correr;
  3. el resto corre con el plan nuevo, las primeras 64 muestras con la rampa de 0 a 1;
  4. la caja (que ahora tiene lo viejo) va a la basura y `next` queda vacío.

  El cambio se termina dentro de la misma llamada de 1024 cuadros (64 < 1024), antes de que se
  saque la cola otra vez, así que nunca hay un cambio a medias cuando llega el comando
  siguiente: ese comando vuelve a la regla de arriba.

  **Regla de no-clic:** un cambio de topología hace un *duck* de 2 × 64 muestras (unos 2,9 ms)
  en la salida del rack; un cambio solo de ajustes no atenúa nada. El *duck* tapa también el
  salto de la línea de tiempo cuando cambia la latencia. (Si la cambia un ON, sin cambio de
  plan, la línea de tiempo cruza sin *duck*: 5.3, task-270.)
- **La basura.** La caja guardada en `next` se tira después de sacar la cola (como lo de hoy,
  o en el paso 4): mientras hay un `next`, `Audio::call` deja libre un hueco más en la cola de
  basura (deja de sacar comandos con menos de `GARBAGE_PER_COMMAND + 1` libres). Un comando que
  reemplaza a `next` tira el anterior en el acto, con la reserva de su propio comando.
  (task-204 no guardaba la caja, sección 11; task-250 sí, dentro del rack, y la devuelve por
  `MasterRack::take_spent`. El hueco de más está en `GARBAGE_PER_COMMAND`, que es 4.)
- **Sin cerrojos ni atómicos nuevos:** la entrega es la cola `rtrb` de hoy.

### 6.4 El estado sobrevive [D]

El estado está en el hueco `(tipo, instancia)` (1.3), no en la posición del plan: un módulo que
sigue en el rack, aunque se mueva o cambien sus cables, conserva su estado, sus suavizadores y
sus líneas. Un módulo que entra empieza de cero (y se ceba en su primer trozo); uno que sale se
resetea cuando vuelva a usarse.

### 6.5 La memoria [D]

Todo se reserva al crear el rack (`MasterRack::new`, en `Player::new`, en el hilo de la UI):
los 4 huecos de cada uno de los 13 tipos (menos de 100 KiB, la mayor parte vinilo y rotativo), las
28 líneas de compensación (3,5 MiB, 5.6) y los búferes de los trozos (`StereoBuf` de 512 B,
uno por salida de cada paso: menos de 64, 32 KiB). `Audio` guarda el rack en una caja, y los
arreglos grandes se crean directamente en el heap (`vec![..].into_boxed_slice()` y
`try_into`): hoy `MasterRack::default()` arma el valor en la pila, y con un rack de este
tamaño eso no se puede.

**Medido** (task-213, 2026-12-13, `crates/orb-player/tests/reserved.rs`, que imprime lo que
reserva `Player::new`): 4 708 900 B, de los que 4 × 800 000 B son las cuatro reservas de eventos
del secuenciador y **1 508 900 B el resto** (dispositivos, colas, instantáneas y el rack). De ese
resto, **524 288 B** son las 16 líneas de compensación de los cuatro Mixer (4 × 4 × 2048 × 16 B,
12) y unos **984 612 B** lo que ya reservaba `Player::new` con la parte 1 (task-204: los huecos,
las líneas de llave de ORB-ClassComp, los búferes y lo de antes del rack modular). Así que el
total pasa de 1 MB, que era la estimación de este diseño antes de medir; el límite del test
`a_song_reserves_one_pool` era 4 reservas + 1 600 000 B, con margen sobre lo medido.

**Desde task-250** (2026-12-26): 6 750 988 B, **3 550 988 B** sin las reservas de eventos, de los
que 2 621 440 B son las 20 líneas de 8192 muestras. El límite del test es 4 reservas +
3 700 000 B. La memoria de un módulo de terceros viene con él y no está en esa cuenta.

**Desde task-283** (2026-12-26): 7 837 012 B, **4 637 012 B** sin las reservas: 1 048 576 B más por
las líneas del audio y de KEY IN de los cuatro ORB-ClassComp y el resto por los búferes de los
*taps* (15.3). El límite del test es 4 reservas + 4 800 000 B.

### 6.6 El test `no_alloc` [U la regla (sin reserva en el hilo de audio); D cómo se prueba]

Hoy `crates/orb-player/tests/no_alloc.rs` no manda `Command::MasterRack` y deja el rack en
bypass: no prueba el rack. task-203 lo agrega con el rack activo (cada unidad encendida y un
cable de CV), task-204 con cambios de *patch* (insertar, mover, quitar, cables a mano) durante
la reproducción.

### 6.7 Offline [U renders deterministas; D cómo]

La exportación compila un plan, crea un rack y no cambia de plan: determinista como hoy.

## 7. Claves por instancia

### 7.1 Los bancos [D]

La instancia `n` de un tipo usa los ajustes de ese tipo en `banks[n − 1]` (un
`MasterRackSettings`). Por qué así: el registro (`Param` con
`fn(&MasterRackSettings) -> &f32`), `apply_cv`, los lectores de tablas del `.rbr` y los widgets
de la UI quedan como están, aplicados a otro banco. Un banco sin uso para un tipo (sin
instancia) no cuesta nada más que su tamaño (unos cientos de bytes por banco).

### 7.2 Las claves [U el formato; D los detalles]

- Instancia 1: la clave de hoy, sin cambios (`eq.band3.freq`): los `.rbr` v1/v2 y
  la lista congelada del test `keys_never_change` siguen valiendo.
- Instancia `n` = 2..4: `<unidad>#n.<control>`: `eq#2.band3.freq`, `eq#3.sub_clean.cutoff_hz`
  (era `sub_clean#3.cutoff_hz` hasta task-235),
  `lfo#2.lfo1.rate_hz`, `mixer#2.ch1.pan`.
- Al leer, `eq#1.x` se acepta como `eq.x`; al escribir siempre `eq.x`.
- `input.trim_db` es de MASTER IN (decisión task-212, opción A) y no tiene instancias.
- `ParamRef { id: ParamId, inst: u8 }` (task-205): `ParamId` sigue siendo el índice de la tabla
  (por control), `inst` elige el banco. `ParamRef::key` / `ParamRef::from_key` imprimen y leen
  la forma con `#n`.

**Implementado (task-205,** `master_rack/params.rs`**).** Como arriba, con estas precisiones:

- Los campos de `ParamRef` son privados (`id()`, `inst()`): `ParamRef::new(id, inst)` da
  `None` fuera de `Unit::copies` (4, o 1 para `Unit::Input`), así un `ParamRef` nunca apunta a
  un banco que no existe ni a `input#2.trim_db`. `ParamRef::first(id)` (y `From<ParamId>`) es
  la instancia #1. `ParamRef::get`/`set` leen y escriben `banks[inst]`.
- La clave se escribe con `Display` (`ParamRef::key` da un `String`, fuera del hilo de audio).
  El número de `#n` es un solo dígito de 1 a 4; la unidad de la clave tiene que ser la del
  control. `docs/master_rack.md` 3b tiene la lista de lo que se rechaza.
- `params::refs()` y `params::refs_of(unit, inst)` recorren las instancias; el test de
  cobertura (`every_control_of_every_instance_has_a_key_and_reaches_its_bank`) prueba cada
  control de cada instancia: 550 claves únicas que se leen de vuelta, las 139 de #1 las de
  `FROZEN_KEYS`, y que los controles de la instancia `n` escriben solo el banco `n` y alcanzan
  todos sus campos (salvo `NOT_CV_TARGETS`, y `input_trim_db` e `input_pad` fuera del banco 1,
  que no lee nadie: MASTER IN lee el banco 1).

### 7.3 CV por instancia [D]

- Salidas: `CvOutput` por instancia de `Lfo`. Claves: `lfo1.out1` (instancia 1, como hoy) y
  `lfo#2.lfo1.out1` para la #2.
- ~~`CvPatch` pasa a `[Option<CvCable>; MAX_COPIES * CvOutput::COUNT]` (68 huecos, uno por
  salida), con `CvCable { from: (inst, CvOutput), to: ParamRef, trim }`~~ **Reemplazado por
  task-205** (ver "Implementado" abajo): el `CvPatch` del panel queda como está y el rack usa
  un tipo nuevo, `RackCvPatch` de 68 huecos con `RackCvCable { from: CvSource, to: ParamRef,
  trim }`. Lo demás vale: uno por salida y uno por entrada, `Copy`, un `CvHold` por hueco.
- La copia efectiva de cada bloque de control copia los cuatro bancos (unos pocos KB) y aplica
  `apply_cv(&banks[inst], id, ...)` y `Param::set(&mut eff.banks[inst], v)` por cable.

**Implementado (task-205,** `master_rack/lfo.rs`**,** `master_rack.rs`**).** Diferencias y
precisiones (desde task-250 el destino, `RackCvCable::to` y `CvMeter::to`, es un `CvTarget`: un
`ParamRef` o un control de un módulo de terceros, `docs/third_party_modules.md` 5.1):

- **El `CvPatch` del panel no cambia; el rack tiene uno nuevo.** `CvPatch` y `CvCable` (17
  huecos, salidas de ORB-LFO2000 #1 hacia controles #1) siguen siendo lo que edita orb-ui y
  guardaba el `.rbr` v2 (`MasterRackSettings::cables`; `ui.toml` ya no guarda cables, task-215). `RackSettings::cv` es un
  `RackCvPatch`: `[Option<RackCvCable>; 68]`, con `RackCvCable { from: CvSource, to: ParamRef,
  trim }` y `CvSource { inst, out: CvOutput }` (el hueco es `inst · 17 + out`). Sigue siendo
  uno por salida y uno por entrada, y `Copy`; `plug`, `unplug_*`, `set_trim`, `cable_*` como
  los del `CvPatch`, más `retain`. `RackSettings::from_panel` pasa los cables del panel con
  instancia #1 (`RackCvPatch::from_panel`, `From<CvCable>`). Por qué: cambiar `CvCable` en el
  lugar obliga a reescribir los jacks, los colores y los lectores de orb-ui y del `.rbr`, que
  son de task-206/207; con dos tipos esas tareas pasan al de 68 cuando la UI y el archivo
  tengan instancias.
- **Claves de las salidas**: `CvSource::key`/`Display` y `CvSource::from_key`: `lfo1.out1` y
  `sum` para la #1, `lfo#2.lfo1.out1` y `lfo#2.sum` para la #2; `lfo#1.sum` se lee como `sum`.
- **Un cable corre mientras la instancia de ORB-LFO2000 de la que sale está en el rack**
  (antes: todos los cables, mientras ORB-LFO2000 #1 estaba). Uno que sale de una instancia
  ausente no hace nada (ni muestras, ni medidor, ni la línea de tiempo de 5.3), y vuelve a
  correr cuando la instancia entra.
- **El bloque de control**: cada ORB-LFO2000 del plan da sus dos salidas; después cada cable
  vivo, por hueco, aplica `apply_cv(&banks[to.inst], to.id, ...)` y escribe
  `eff[to.inst]`. El `CvHold` de cada cable está en el módulo de la instancia de la que sale
  (`LfoModule::cv_hold`, uno por salida), así que un ORB-LFO2000 que entra empieza con sus
  entradas frescas.
- **Qué banco espera un bloque** (generaliza la regla de la parte 1, sección 11): un banco al
  que entra algún cable vivo es "modulado". Un banco modulado conserva la copia efectiva del
  bloque hasta el bloque siguiente cuando llegan ajustes nuevos (a lo sumo `LFO_BLOCK`
  muestras), y su ORB-LFO2000 corre con los controles efectivos del bloque anterior (así un
  cable de un LFO a sus propios controles actúa un bloque después, como siempre); los bancos
  no modulados toman los ajustes nuevos en el acto. En la parte 1 todos los cables iban al
  banco 1, así que la regla da lo mismo que antes: la equivalencia de la sección 9 sigue bit
  a bit.
- **Un ORB-LFO2000 que entra al rack** empieza solo: su hueco se resetea (las LFO, y el estado
  de las entradas de sus cables) y toma los controles del panel de su banco; sus cables corren
  desde el bloque de control siguiente. Los ORB-LFO2000 que siguen en el rack conservan su
  estado, sus cables y la rejilla de bloques (6.4): insertar la #2 mientras la #1 modula no
  cambia nada de la #1 (test `inserting_an_lfo_keeps_the_running_lfos_state`). La parte 1
  hacía `eff_valid = false` cuando entraba la #1; con una sola fuente era lo mismo (sin la #1
  no había cables vivos), pero con varias habría reseteado las que siguen.
- **Cuando los cables empiezan** (`eff_valid` falso: recién enchufados después de un tramo sin
  cables vivos, o al empezar a renderizar) todos los ORB-LFO2000 del plan toman los controles
  del panel y olvidan el estado de sus entradas, como hacía la #1; ninguno tenía cables vivos
  antes, así que no se pierde nada.
- **La línea de tiempo** (5.3): un cable vivo sobre el ON de la instancia `n` de ORB-Vinyl,
  ORB-Rotary u ORB-LIMAX deja **esa** instancia en el camino (`on_cabled` por tipo e
  instancia).
- **Quitar un módulo** (`RackSettings::remove`) quita los cables que entran a los controles de
  **esa** instancia y, si es un ORB-LFO2000, los que salen de **esa** instancia; los de las
  otras copias quedan.
- **Medidores**: `ModuleMeters::lfo[i].cv` lleva, por salida de la instancia `i`, el control
  de su cable (`CvMeter::to`, ahora un `ParamRef`) y su posición efectiva. Los campos de
  siempre (`MasterRackMeters::cv`) son los de la instancia de número más bajo en el rack.
  orb-ui dibuja el anillo en la placa de cada instancia (`ModuleMeters::lfo`, task-207).
- Tests: `the_outputs_of_every_instance_and_their_keys`,
  `the_rack_patch_takes_one_cable_per_output_and_input_of_every_instance`
  (`master_rack/lfo/tests.rs`); `a_cable_drives_the_control_of_its_instance_only` (dos ORB-EQ1
  y dos ORB-LFO2000: el cable de la #2 mueve solo `eff[1]`, con trims opuestos las dos
  ganancias son opuestas, un cable de una instancia ausente da las mismas muestras que sin
  cable), `a_cable_on_an_instances_on_switch_keeps_it_in_the_path` y
  `remove_takes_the_cv_cables_of_that_instance_only` (`master_rack/patch/tests.rs`).

### 7.4 Migración [U que v1/v2 suenen igual (task-201 punto 1); D cómo]

Nada que reescribir: todo lo guardado antes de m-9 usa claves de la instancia 1, que van al
banco 1 (los `.rbr` v1/v2). Un `ui.toml` de antes con `rack_lfo`, `rack_cv` o `rack_cv_trim`
ya no se lee (8.3).

## 8. `.rbr` versión 3 y `ui.toml`

### 8.1 Esquema [D]

**Versión 4 (task-235, decisión task-234).** Igual que la 3 sin el tipo `sub_clean`: SUB
CLEAN es una tabla `sub_clean` (`enabled`, `cutoff_hz`) dentro de la de cada EQ (`[eq.sub_clean]`,
`["eq#2".sub_clean]`) y sus entradas CV son `eq.sub_clean.*`. Es una versión nueva porque un
lector de la 3 perdería los SUB CLEAN sin avisar; ese lector la rechaza ("reads up to 3"). Lo
viejo se convierte al leer (`crates/orb-ui/src/rack_file/migrate.rs`), con el mismo sonido:

- Sin `rack` (v1, v2): la tabla `sub_clean` es la del EQ #1, y los cables y trims CV de
  `sub_clean.*` van a `eq.sub_clean.*`.
- Con `rack` (v3): un SUB CLEAN cuyo único cable de salida entra a un EQ se funde en ese EQ (su
  tabla pasa a la del EQ, su cable de entrada entra al EQ). Cualquier otro se reemplaza en su
  lugar, con sus cables, por la copia libre más baja de ORB-EQ1 con el EQ apagado
  (`enabled = false`: un EQ apagado da su entrada exacta) y ese SUB CLEAN. Los demás EQ quedan
  con SUB CLEAN apagado, como no lo tenían. Los cables y trims CV siguen al SUB CLEAN. Un `rack`
  sin `audio` se cablea antes en serie, como lo hacía el lector.
- Con las cuatro copias del EQ ocupadas, el SUB CLEAN que necesitaría una quinta se descarta y
  se cuenta, y lo que lo alimentaba alimenta a lo que él alimentaba (decisión del usuario,
  task-236, 2026-12-19, opción A; el informe de carga lo dice). Con cables de más en sus
  puertos (a mano: un puerto toma un cable), se une cada fuente al primer destino y la primera
  fuente a cada destino, en el lugar de su primer cable: el lector se queda con el mismo par
  que el lector de antes y descarta y cuenta los demás.

Verificado bit a bit contra renders de los mismos archivos con el código de antes (las notas de
task-235); los tests de `migrate.rs` comparan cada caso con su archivo v4 escrito a mano.

Lo de la versión 2 sigue igual para la instancia 1 (una tabla por unidad, `[lfo]`, `[[cv]]`,
`[cv_trim]`), y se agrega:

- `active` (task-220, decisión task-219): `true` si el rack está encendido y `false` si se guardó
  en bypass; el archivo guarda el rack entero igual en los dos casos y el rack reabre como estaba.
  Sigue siendo la versión 3: un archivo sin la clave (v1, v2 o una v3 anterior) se carga
  encendido, como antes, y una versión 1 o 2 ignora la clave. La canción guarda `NOMBRE.rbr` en
  bypass también, salvo que el rack sea el de por defecto y no exista el archivo; `Load .rbr…`
  enciende el rack salvo que el archivo diga `active = false`.
- `rack`: la lista de los módulos movibles de arriba abajo, por clave de instancia (`"eq"`,
  `"eq#2"`, `"splitter"`, `"mixer#2"`, ...).
- Una tabla por instancia con la forma de la tabla v2 de su unidad: `[eq]` para la #1,
  `["eq#2"]` para la #2. El Mixer: `[mixer]` con `ch1`..`ch4` (`level_db`, `pan`). El
  Splitter no tiene tabla.
- `[[audio]]`: un cable de audio por tabla, `from` y `to` como `<instancia>.<puerto>`.
  Puertos: `master_in.mix`, `master_in.key808`, `master_in.key909`, `master_out.in`,
  `<m>.in`, `<m>.out`, `splitter.out_a`, `splitter.out_b`, `mixer.in1`..`mixer.in4`.
- En `[[cv]]` y `[cv_trim]`, las claves con instancia (7.2, 7.3).

```toml
format = "OpenRB-F38 Master Rack"
version = 3
input_trim_db = 0.0                  # MASTER IN (decisión task-212)

rack = ["lfo", "sub_clean", "eq", "stereo", "splitter", "vinyl", "eq#2", "mixer",
        "compressor", "classcomp", "limiter"]

[sub_clean]
enabled = true
cutoff_hz = 30.0

[eq]                                 # instancia 1: la tabla de la versión 2
enabled = true
output_db = 0.0
# ...low_cut, high_cut, [[eq.bands]] como en la versión 2...

["eq#2"]                             # instancia 2: las mismas claves
enabled = true
output_db = -2.0

[mixer]
ch1 = { level_db = 0.0, pan = 0.0 }
ch2 = { level_db = -6.0, pan = 0.0 }
ch3 = { level_db = -60.0, pan = 0.0 }
ch4 = { level_db = -60.0, pan = 0.0 }

# ...[stereo], [vinyl], [compressor], [classcomp], [limiter], [lfo] como en la versión 2...

[[audio]]
from = "master_in.mix"
to = "sub_clean.in"
[[audio]]
from = "sub_clean.out"
to = "eq.in"
[[audio]]
from = "eq.out"
to = "stereo.in"
[[audio]]
from = "stereo.out"
to = "splitter.in"
[[audio]]
from = "splitter.out_a"
to = "vinyl.in"
[[audio]]
from = "splitter.out_b"
to = "eq#2.in"
[[audio]]
from = "vinyl.out"
to = "mixer.in1"
[[audio]]
from = "eq#2.out"
to = "mixer.in2"
[[audio]]
from = "mixer.out"
to = "compressor.in"
[[audio]]
from = "compressor.out"
to = "classcomp.in"
[[audio]]
from = "classcomp.out"
to = "limiter.in"
[[audio]]
from = "limiter.out"
to = "master_out.in"

[[cv]]
from = "lfo1.out1"
to = "eq#2.band3.freq"
trim = 0.5

[cv_trim]
"eq#2.band3.freq" = 0.5
```

### 8.2 Reglas de lectura [D]

- **Versión 1 o 2** (sin `rack`): el *patch* por defecto (2.1) con los cables de la cadena de
  hoy, y las tablas al banco 1 con las reglas de hoy (una unidad sin su tabla queda apagada, los
  LFO apagados en la versión 1, etc.). Suena igual que antes de m-9 (test de task-206).
- **`rack`**: una entrada de tipo desconocido, repetida, con instancia mayor que 4, de un tipo
  fijo o pasado el número 24 se descarta y se cuenta (`CableReport` suma `modules_dropped`).
  Una tabla de una instancia que no está en `rack` se ignora y se cuenta.
- **`audio` ausente** (un archivo escrito a mano): cadena en serie en el orden de `rack`, de
  `master_in.mix` a `master_out.in`, saltando los `Lfo`. **`audio` presente** (aunque vacío):
  exactamente esos cables; uno con un puerto desconocido, a una entrada o salida ya ocupada o
  que cierre un ciclo se descarta y se cuenta, en el orden del archivo (vale el primero).
- Los números se limitan a su rango y los `NaN` se ignoran, como en la versión 2. Una versión
  mayor que 3 se rechaza.
- **Implementado (task-206).** Un cable de CV (`[[cv]]`) cuyo ORB-LFO2000 de origen o cuyo
  módulo de destino no está en el *patch* se descarta y se cuenta (`CableReport::dropped`),
  como lo hace `RackSettings::remove`; las claves de `cv_trim` valen para cualquier instancia
  y no se descartan por no estar en el rack. Una instancia sin tabla toma los valores por
  defecto de su tipo (ORB-LFO2000 sin tabla, apagado, como en la versión 2). La barra de
  estado dice `N modules dropped` y `N audio cables dropped` (`CableReport::modules_dropped`,
  `audio_dropped`). Un `rack` que no es un arreglo es el *patch* por defecto; un `audio` que no
  es un arreglo cuenta como un cable descartado y deja el *patch* sin cables de audio. Una
  versión 1 o 2, o un archivo sin `rack`, da exactamente `RackSettings::from_panel` del panel
  que leía antes (test `older_files_and_the_factory_presets_load_as_the_default_patch`).
- El escritor siempre escribe `version = 3`, `rack`, todas las tablas de las instancias de
  `rack` y todos los cables.

### 8.3 `ui.toml` [D]

**Reemplazada por task-215** (decisión del usuario, 2026-12-15; la regla [D] anterior guardaba
`rack_patch`, `rack_lfos`, `rack_cv` y `rack_cv_trim`). `ui.toml` **no guarda nada del
rack**: ni módulos, ni cables de audio ni de CV, ni trims, ni los controles de ninguna unidad
ni del LFO. Solo quedan las preferencias de ventana: `rack_texture`, `rack_zoom` y
`rack_cable_anim`. El rack arranca (y vuelve, con File > New o una canción sin `.rbr`,
task-215) al estado por defecto de una instalación nueva, `rack_file::default_rack` (por
`App::reset_rack`, menu.rs): el *patch* por defecto sin copias, sin CV, los trims de todas las
instancias en 50 %, todo en bypass y con los dos LFO encendidos (task-266: sin cables de CV no
mueven nada); el cableado se conserva solo
en el `NOMBRE.rbr` que se escribe junto a una canción guardada (con el rack activo o en bypass, 8.1) o en un `.rbr` guardado a mano. Las claves `rack_lfo`,
`rack_cv` y `rack_cv_trim` de un `ui.toml` de antes se ignoran al leer y desaparecen en la
siguiente escritura de los ajustes.

### 8.4 Presets de fábrica [D]

Un preset (`masterrack.rs`, `factory_presets`) pasa a ser *patch* por defecto + banco 1 con sus
ajustes, y se guarda con el escritor de la versión 3. Cargar un preset de fábrica reemplaza el
*patch* entero por el por defecto (igual que cargar un `.rbr` v1/v2). Los presets de EQ y de
vinilo (`eq_presets`, `vinyl_presets`) actúan sobre la instancia de la placa donde se eligen.

## 9. El test de equivalencia [D]

**Qué se compara.** El rack modular con el *patch* por defecto contra una **copia congelada del
rack fijo de hoy**: el código de `master_rack.rs` y de `master_rack/{classcomp,lfo,rotary}.rs`
de main `e4fcb4f` (con `Biquad`, `Vinyl`, `apply_cv` y lo demás que usa), en un módulo solo de
test, `crates/orb-engine/src/master_rack/legacy/` (`#[cfg(test)]`), **sin dependencias del
código vivo** (sus propias copias de los ayudantes y su propio tipo de ajustes), con una
conversión de `RackSettings` (banco 1 y cables de la instancia 1) a sus ajustes. Única excepción
(task-265): el rango de `input.trim_db` en el registro de la copia es el del código vivo (-24 a
+3 dB, antes ±12), para que un escenario ponga el mismo TRIM en los dos lados; el procesamiento de
la copia no cambió. Los controles que la copia no tiene (los del mixer y `input.pad`, task-268)
quedan fuera de los escenarios, en su posición por defecto.

**Por qué una copia y no renders capturados antes.** Hashes capturados (como hace
`the_rack_without_cables_sounds_as_before_cv`) cubren solo los casos elegidos ese día. Con el
código congelado, un generador con semilla prueba cualquier ajuste, y cualquier cambio futuro
del *patch* por defecto se sigue comparando. Los tests de hashes de hoy se quedan como segunda
guarda.

**Casos.** Un generador xorshift con semilla fija arma 200 escenarios de 3 s:

- cada control del registro en una posición al azar (`Param::set_norm`), con todas las unidades
  encendidas en la mitad de los escenarios y al azar en la otra (los de `HELD`, que desde
  task-269 se deslizan en el rack y saltan en la copia, no se mueven dentro de un escenario);
- de 0 a 17 cables de CV al azar con trims al azar (incluido el ON del vinilo, del rotativo y del
  limitador, para `delay_paths`);
- KEY en MIX, 808 y 909 con buses de llave sintéticos distintos de la mezcla;
- transporte tocando y parado, dos tempos, reproducción desde el principio;
- llamadas de 1024, 333 y 4096 cuadros, y ajustes nuevos entre llamadas (como el reproductor);
- y la exportación (`process_interleaved_f32_keyed` y `_i16_keyed`) contra la de la copia.

**Igualdad.** Cada muestra de salida igual bit a bit (`f32::to_bits`), todos los campos de
`MasterRackMeters` iguales después de cada llamada, y `latency_samples` igual.
`corpus_golden` en release sigue pasando (bypass).

**Vida.** La copia se queda hasta el final de m-9 por lo menos; quitarla es una decisión de
después (task-208 en adelante).

## 10. Revisión del reparto en tareas [D]

Se confirma el reparto task-203 a task-208 con estos ajustes (aplicados en el backlog; la
lista está en las notas de task-202):

- **task-212** (`Decide:`, **decidida** por el usuario el 2026-12-12: opción A, [U], 1.2): la
  placa de entrada. Dependen de ella task-202, task-203 y task-207.
- **task-203**: sigue las reglas de 1.4, crea la copia congelada de la sección 9 y agrega el
  rack activo al test `no_alloc` (6.6), que hoy no lo prueba.
- **task-204**: `RackSettings` con bancos y `active`/`cables` fuera de `MasterRackSettings`
  (3.1), una salida da un cable (3.3), MASTER OUT sin cable da silencio (2.2), las claves del
  Mixer en el registro (1.5), el *duck* de 6.3, la reserva de memoria de 6.5.
- **task-205**: `ParamRef` sobre bancos (7.1 a 7.3); las claves del Mixer ya las agrega task-204.
- **task-206**: el esquema y las reglas de 8 (`rack`, `[[audio]]`, `audio` ausente; `ui.toml` no
  guarda nada del rack por task-215, 8.3). Implementado en `rack_file.rs` (`to_text_rack`,
  `from_text_rack`, `RackCvTrims`) y `RackPatch::place_unrouted` (el motor); `docs/master_rack.md`
  sección 2 tiene el formato. Desde task-207 la UI lee y escribe el rack entero (`read_rack`,
  `write_rack`) en las cuatro rutas: la canción al abrir y al guardar, `Load .rbr…` y
  `Save .rbr…`.
- **task-204**, además: los saltos de cable por ciclo del auto-ruteo (4, regla 4) y la regla
  "cada comando reemplaza a `next`" (6.3), cada uno con un test.
- **task-207**: SUB CLEAN y STEREO en placas propias y el trim en MASTER IN (task-212,
  opción A); el orden fijo de 2.1; la columna de módulos de 2.1.
- **task-208**: un cable por jack en las dos puntas; las salidas de llave de MASTER IN son jacks
  de audio comunes; la llave interna del ClassComp no se dibuja como cable (2.3).

Fuera de m-9 (ideas, sin tarea): un jack KEY IN en ORB-ClassComp (hecho en task-283, 15);
deshacer en el rack; un test de carga con 24 módulos encendidos en el peor caso de CPU; quitar la
copia congelada.

## 11. Lo que implementa la parte 1 (task-204)

task-204 implementa el modelo del *patch* sin el Splitter ni el Mixer (task-213): las
secciones 3, 4, 5.1 a 5.3 y 6 para *patches* sin caminos paralelos, y los medidores por
instancia. El código está en `crates/orb-engine/src/master_rack/patch.rs` (modelo, plan) y
`crates/orb-engine/src/master_rack.rs` (`MasterRack`, `Timeline`, el *duck*); los tests en
`master_rack/patch/tests.rs`, la equivalencia de la sección 9 sin cambios y `no_alloc` con
cambios de *patch* (6.6).

**Implementado como dice el diseño.** `RackSettings { active, banks, patch, cv }` y
`RackUpdate { settings, plan }` (3.1, 6.2); los límites y errores de 3.2; un cable por entrada
y por salida, la prueba de ciclo por DFS sobre arreglos fijos (3.3); Kahn con desempate por
nodo (3.4; un módulo sin cables corre igual); las reglas de insertar,
quitar (curación `X → Y`, y los cables de CV del módulo) y mover de 4, con la regla 4 (el
cable que cerraría un ciclo se salta y la operación sigue; `Routed::skipped_in/out` lo dice
para la barra de estado); la latencia `L_out = A + lat` y la llave de cada ORB-ClassComp
retrasada `A` (5.1, 5.2), con la línea de tiempo de 5.3; el *duck* de 2 × 64 muestras (6.3);
los huecos `[M; 4]` por tipo reservados en el heap al crear el rack, el reset de los que
entran y el estado de los que siguen (6.4, 6.5); `Command::MasterRack(Box<RackUpdate>)`.
MASTER OUT sin cable da silencio (2.2).

**Diferencias con el diseño** (de la parte 1; las que siguen abiertas las cierran las tareas
nombradas):

- **`active` y `cables` siguen en `MasterRackSettings`**, pero solo como el panel de un banco:
  `RackSettings::from_panel` los pasa a `RackSettings::active` y `RackSettings::cv` (y deja
  los del banco 0 en `false` y vacío), y el motor no los lee de los bancos. Desde task-207
  orb-ui ya no usa ese panel para el rack: solo lo arman los presets de fábrica (un banco por
  definición, `MasterRack::apply`), la lectura de un `.rbr` v1/v2 (el *patch* por defecto) y
  `rack_file::default_rack`; los quitará la tarea que saque esos campos del banco (3.1).
- **CV solo para la instancia #1** (cerrado por task-205, 7.3): `cv` era el `CvPatch` de hoy,
  las salidas de ORB-LFO2000 #1 hacia controles del banco 1, y los cables solo actuaban si
  ORB-LFO2000 #1 estaba en el rack. Quitar un módulo #1 quitaba los cables de CV que llegaban
  a su unidad (y todos si era ORB-LFO2000 #1); quitar otra instancia no tocaba cables. Desde
  task-205 `cv` es un `RackCvPatch` por instancia y quitar cualquier instancia quita sus
  cables.
- **`ModuleKind` incluye `MasterIn` y `MasterOut`** (13 tipos, `ModuleKind::COUNT`), con
  instancia 0 y `is_fixed`; METERS no es un paso: lo mide MASTER OUT. `MAX_STEPS` = 26 (24 +
  MASTER IN + MASTER OUT) y `MAX_INPUTS` = 1 hasta que el Mixer traiga sus cuatro entradas
  (task-213 lo hizo: 15 tipos, `MAX_INPUTS` = 4, sección 12).
- **`PatchError::NoSuchModule`** se agrega para mover o quitar un módulo que no está.
  `insert` y `move_to` recortan la posición al largo del rack.
- **`next` dentro del rack, sin caja guardada** (hasta task-250, que la guarda: 6.3).
  `Audio::apply` llama
  `MasterRack::update(&RackUpdate)` y tira la caja en el acto (la reserva de basura de su
  propio comando; no hace falta el hueco extra de 6.3). El rack copia la actualización en
  `next: Option<RackUpdate>` (un valor fijo, sin reservar) y la regla "el último gana" es la
  misma: el nuevo reemplaza a `next`; si su plan es el que corre, se aplica en el acto como
  hoy y un *duck* empezado se da vuelta por simetría (el tramo de bajada pasa a la subida
  con la misma ganancia), así que un cambio y su vuelta atrás en la misma tanda no atenúan.
  La vuelta es `Out(k) → In(63 − k)` e `In(k) → Out(63 − k)` (`duck_turn`): como
  `1 − g(63 − k) = g(k − 1)`, la primera muestra después de la vuelta repite la última
  ganancia aplicada, sin escalón (con `64 − k`, que tuvo la primera versión, había un escalón
  de una muestra: 0,5 → 0,5245 en `k` = 32). Una bajada ya terminada y sin cambiar
  (`Out(64)`) pasa a `In(0)`. Test `a_duck_turned_around_has_no_step`.
- **El *duck* no depende del tamaño de la llamada**: se lleva en `Duck::Out(k)` / `Duck::In(k)`
  y se reparte en trozos de cualquier largo (la exportación y los tests llaman con 333 o 1
  cuadros), en vez de suponer llamadas de 1024. Ganancia `g = 0,5·(1 + cos(π(j+1)/64))` de
  bajada y `1 − g` de subida, aplicada como `(x as f64 * g) as f32`.
- **Sin *duck* con el rack apagado**: si el rack está en bypass antes o después del cambio,
  el plan se cambia en el acto (no suena).
- **La línea de tiempo de 5.3 usa los cables del bloque de control**: el rack guarda con la
  copia efectiva de los bancos (`eff`) los cables con que se hizo (`eff_cv`), y el bloque
  calcula qué está en el camino con esos; la pasada sin cables no usa ninguno. Es lo que hace
  la cadena fija (`DelayPaths` salía de la copia efectiva): un cable enchufado a mitad de
  bloque sobre `vinyl.enabled` cuenta desde el bloque siguiente. Con los cables del momento la
  equivalencia (semilla 13, llamada 133, llamadas de 333 cuadros) difería en la muestra 64.
- **Ajustes nuevos a mitad de un bloque con cables**: el banco #1 sigue con la copia efectiva
  del bloque hasta el bloque siguiente (a lo sumo `LFO_BLOCK` = 32 muestras), como hizo
  siempre la cadena fija con un cambio de ajustes; también con un cambio de plan, cuyo
  módulo nuevo #1 corre esas muestras dentro de la subida del *duck*. Los cables solo
  modulan el banco #1, así que las copias efectivas de los bancos #2 a #4 pasan a ser los
  bancos nuevos en el acto (`MasterRack::take_settings`). task-205 lo generaliza a cualquier
  banco al que entre un cable (7.3).
- **El reset de un módulo que entra** corre en el hilo de audio. El de por defecto arma el
  módulo en la pila y lo mueve: a lo sumo 8960 bytes (ORB-Vinyl; ORB-Rotary 4440, ORB-LIMAX
  2520, los demás menos de 1,3 KiB), lo que la cadena fija ya arma ahí cuando se enciende un
  vinilo o un rotativo. ORB-ClassComp (unos 32 KiB, su línea de llave) se resetea en el
  lugar.
- **Sin líneas de compensación de caminos paralelos**: en un *patch* en serie cada entrada
  tiene un solo camino, así que no hacen falta. Se reservan solo las líneas de llave de cada
  ORB-ClassComp, de `COMP_LINE` = 2048 (`KEY_LINE` de task-203 era más corta; 4 × (vinilo +
  rotativo + limitador) < 2048); 8192 y en el heap desde task-250. Las líneas de
  5.6 y la latencia de caminos paralelos son de task-213 (sección 12).
- **Los bancos de las instancias #2 a #4** se usan tal como vienen; quitar una instancia no
  resetea su banco (lo decide la UI, task-207).
- **Medidores**: `MasterRackMeters::modules` (`ModuleMeters`) lleva por instancia la reducción
  de ganancia de los compresores y del limitador, el pico del F38-BCSH, el giro del vinilo,
  el rotativo y las salidas de cada ORB-LFO2000 (los medidores de CV, en la #1 hasta task-205;
  desde entonces en cada instancia, 7.3). Los campos de
  siempre salen de la instancia de número más bajo que está en el rack, y de su valor por
  defecto si no hay ninguna.

## 12. Lo que implementa la parte 2 (task-213)

task-213 agrega el Splitter y el Mixer (1.5) y la compensación de latencia donde se juntan
caminos (5.1, 5.2, 5.6), para cualquier *patch*. El código está en `master_rack/patch.rs`
(tipos y puertos), `master_rack/modules.rs` (`SplitterModule`, `MixerModule`),
`master_rack.rs` (`MixerSettings`, `MixerChannel`, `Timeline::delay`, los huecos) y
`master_rack/params.rs` (`Unit::Mixer`); los tests en `master_rack/patch/routing_tests.rs`, la
lista congelada en `master_rack/params/tests.rs` y `no_alloc` de orb-player.

**Implementado como dice el diseño.**

- `ModuleKind::Splitter` (1 entrada, 2 salidas, sin unidad ni controles) y `ModuleKind::Mixer`
  (4 entradas, 1 salida, `Unit::Mixer`), movibles, 4 copias de cada uno y dentro de los 24. Van
  antes de `MasterOut` en el `enum`: `ModuleKind::COUNT` = 15, `NODES` = 60 (cabe en el `u64`
  de `RunPlan::occupied`), `MOVABLE` tiene 13 tipos. `MAX_INPUTS` = 4 (las del Mixer) y
  `MAX_BUFS` = 3 + 24 + 4 = 31 (las tres salidas de MASTER IN, una por movible y la segunda de
  cada Splitter). `SPLITTER_OUT_A` = 0 y `SPLITTER_OUT_B` = 1. Desde task-250, con los 24 huecos
  de terceros, `NODES` = 84 (`u128`) y `MAX_BUFS` = 3 + 24 × 2 = 51.
- Auto-ruteo (4) por los puertos principales, sin casos aparte: `out_a` del Splitter e `in1`
  del Mixer. Quitar un Mixer cura `X → Y` desde lo que alimenta `in1` hacia lo que alimenta su
  salida y suelta `in2`..`in4`; quitar un Splitter cura desde su `in` hacia lo que alimenta
  `out_a` y suelta `out_b`. La señal va a dos sitios solo por el Splitter (3.3): un cable por
  salida (`OutputTaken`).
- Kahn con caminos paralelos (3.4): el plan da a cada paso sus hasta cuatro entradas (paso y
  salida) y un búfer por salida.
- **Mixer** (1.5): `MixerSettings { ch: [MixerChannel { level_db, pan }; 4] }` es el campo
  `mixer` del banco. `MixerChannel::gains` da la ganancia izquierda y derecha: el nivel
  (`10^(dB/20)`, `0.0` exacto con `level_db <= -60`, `MIXER_OFF_DB`) por el balance
  `min(1, 1 − p)`, `min(1, 1 + p)`; a 0 dB y al centro las dos valen 1,0 exacto. Las ocho
  ganancias (izquierda y derecha de cada canal) se suavizan por muestra con `SMOOTH_SECONDS` y
  se ceban en el primer trozo. La salida es `x1·g1 + x2·g2 + x3·g3 + x4·g4` por lado, en f64 y
  en ese orden, guardada en f64 (el puerto); MASTER OUT redondea a f32 como siempre.
- Registro: `Unit::Mixer` (clave `mixer`, placa `MIXER`) con `mixer.ch1.level_db` (−60 a +6
  dB, lineal), `mixer.ch1.pan` (−1 a 1, lineal), ... `mixer.ch4.pan`, etiquetas `1 LEVEL`,
  `1 PAN`, ...; agregadas al final de la tabla y de `FROZEN_KEYS`. Un cable de CV puede ir a
  ellas como a cualquier control (banco 1, el Mixer #1, como el resto de la parte 1; desde
  task-205 también a las de las otras copias, `mixer#2.ch1.pan`, 7.2).
- **Compensación** (5.1): `Timeline` guarda por paso y por entrada `d = A − L_in` (0 sin
  cable) y se la pasa al módulo en `SliceCtx::in_delay`. Solo el Mixer la usa: un módulo de una
  entrada tiene siempre `d = 0`. La llave de ORB-ClassComp sigue esperando `A` (5.2), que con
  caminos paralelos es el máximo de sus entradas; `latency_samples` sigue siendo
  `L_in(MASTER OUT)` y la exportación la compensa sin cambios. 5.3 vale igual: un módulo con
  cable de CV en su ON sigue en el camino, así que `d` no cambia al conmutarlo.
- **Líneas** (5.6; las medidas de este punto son las de task-213, desde task-250 son de 8192
  muestras, cuatro veces más): cada Mixer tiene cuatro líneas de `COMP_LINE` = 2048 muestras
  estéreo f64 (128 KiB por Mixer, 512 KiB los cuatro), una sola posición de escritura,
  escritas en cada muestra con cable o sin él; la entrada `c` lee `(pos + COMP_LINE − d_c) % COMP_LINE` (con
  `d = 0`, la muestra recién escrita). Con las cuatro líneas de llave de ORB-ClassComp (32 KiB
  cada una) son las 20 líneas y los 640 KiB de 5.6. Lo que reserva el rack en total está medido
  en 6.5 (1 508 900 B fuera de las reservas de eventos, 524 288 B de ellos las líneas del Mixer).

**Diferencias y precisiones.**

- **Las líneas del Mixer están en el heap** (`Box<[[f64; 2]]>` de `4 × COMP_LINE`, hecho con
  `vec!` en `MixerModule::default`), no en el módulo como la línea de llave de ORB-ClassComp:
  un módulo de 128 KiB armado en la pila por `Default` (y copiado por `vec![M::default(); 4]`)
  es demasiado para la pila del hilo de la UI. `MixerModule::reset` las limpia en el lugar (el
  `reset` por defecto del *trait* reservaría memoria en el hilo de audio); `no_alloc` lo prueba
  con un Mixer que entra al *patch* mientras suena.
- **El suavizador de las ganancias del Mixer termina en el objetivo exacto**: además de la
  regla de 1.5 (por debajo de `1e-30` de un objetivo 0,0 se pone en 0,0), se pone en el
  objetivo cuando el paso `cur + k·(t − cur)` ya no mueve el valor. El paso de un polo se
  traba unos `5e-14` antes de un objetivo distinto de cero (`(t − cur)·k` queda por debajo de
  media ulp), así que sin esta regla un canal que vuelve a 0 dB no sería 1,0 exacto y el Mixer
  dejaría de ser la suma exacta. Los demás suavizadores del rack no cambian (el *patch* por
  defecto sigue igual muestra a muestra).
- **El Splitter siempre está en el camino** (`in_path` verdadero) y el Mixer también: no tienen
  ON ni latencia.
- **La copia congelada no tiene Mixer.** El test de equivalencia (9) deja fuera los controles
  `Unit::Mixer` al armar los escenarios, los cables de CV y la conversión a la copia, así los 200
  escenarios son los mismos de task-203, y compara las formas `Debug` sin el campo `mixer`.
- **orb-ui**: los controles del Mixer todavía no tienen jack de CV en ninguna placa (el Mixer
  no se dibuja hasta task-208). Los tests de la UI que cuentan un jack por control del registro
  (`every_control_has_one_jack` en `orb-ui/src/masterrack/patch.rs`, que fija **cero** jacks
  para cada control `Unit::Mixer`, y los conteos de agujeros y de jacks encendidos en
  `orb-ui/src/masterrack.rs`) los dejan fuera: **task-208 tiene que darles su jack y dar vuelta
  esos tests** (un jack por control, el Mixer incluido). El `.rbr` v2 no guarda el Mixer (lo hace la versión 3, task-206).
  **Hecho en task-208**: la placa del Mixer tiene sus 8 jacks y `every_control_has_one_jack`
  pide uno por control con un Mixer en el rack (el *patch* por defecto no tiene Mixer).
- **Medidores**: el Splitter y el Mixer no tienen; `ModuleMeters` no cambia.

**Tests** (`master_rack/patch/routing_tests.rs`): los tipos y sus límites, y un rack lleno con
cuatro Splitter y cuatro Mixer en serie que da la entrada bit a bit; el auto-ruteo por los
puertos principales, la curación al quitar, un cable por salida y los ejemplos de 4 con un
Splitter (el EQ entre el vinilo y el Splitter, y el de la regla 4 tal como está escrito); el
orden de Kahn con dos caminos y su sonido (dos caminos a 0 dB, el doble exacto); el Mixer como
suma exacta, −60 dB como cero exacto (también después de bajar y volver a subir), el balance;
un camino seco y uno por ORB-LIMAX (64) que se juntan en el Mixer como **un solo impulso**, con
llamadas de 1024, 7, 32 y 333 cuadros, y la exportación que lo devuelve a su cuadro; dos
ORB-ClassComp en caminos paralelos con SOLO (`A` = 64 y 0) cuyo impulso de llave sale una sola
vez; y el ejemplo de 5.5: `A`, `d(Mixer, in2)` = 88, `d_key` = 192 y `latency_samples` = 256,
152 con ORB-LIMAX #1 apagado en el panel y otra vez 88 con un cable de CV en su ON, y la
exportación igual al render en vivo adelantado 256 cuadros.

## 13. Las cuatro máquinas (task-275)

Debajo de MASTER IN hay siempre cuatro módulos fijos, en este orden: **303 A**, **303 B**, **808**
y **909** (`ModuleKind::Machine`, instancias 0 a 3, `ModuleRef::machine(k)`). Cada uno tiene una
salida estéreo, `AUDIO OUT`, con su máquina limpia [U].

**Ejemplo: las cuatro máquinas a un MIXER.** Arrastrar un MIXER de la columna a cualquier lugar
del rack; dar vuelta el rack; sacar el cable que llega a su `IN 1`; llevar `AUDIO OUT` de 303 A,
303 B, 808 y 909 a `IN 1`..`IN 4`. Con la salida del MIXER en la cadena (`MASTER OUT`, o lo que
esté antes) se oyen las cuatro limpias, cada una con el LEVEL y el PAN de su canal, y se puede
poner un módulo entre una máquina y su entrada para tratarla sola. `MIX OUT` queda en silencio:
de la mezcla de ReBirth no queda nada, salvo la cola del delay que ya estaba sonando.

### 13.1 Qué lleva cada cosa

- **`AUDIO OUT` de una máquina**: el bus de su canal **antes** de los insertos y del envío (sin
  distorsión, PCF, compresor ni delay) [U], por el nivel, el paneo y el mute del panel [U] (las
  mismas rampas de ganancia del mixer) y por el **nivel master** de ReBirth, que es volumen y no
  efecto [D]. El compresor del master no puede actuar sobre una salida suelta: solo queda en
  `MIX OUT`. Es f32 sin límite: no recorta como la mezcla de 16 bits.
- **TRIM y PAD de MASTER IN** actúan sobre `MIX OUT`, no sobre las máquinas (ni sobre las llaves)
  [D]: MASTER IN es la entrada de la mezcla. Para bajar una máquina están su LEVEL y el MIXER.
- **`MIX OUT`**: la mezcla de ReBirth sin las máquinas cableadas. Conectar una saca **solo esa**
  [U], con sus insertos y su envío al delay. Con las cuatro cableadas es silencio.
- **`808 KEY OUT`, `909 KEY OUT` y el KEY de ORB-ClassComp**: lo mismo que antes, el canal
  **después** de sus insertos, esté la máquina en la mezcla o no. Los insertos de una máquina
  que está afuera siguen corriendo para eso, y para que al volver tengan el estado de ahora y no
  suelten un resto viejo. Con la máquina afuera, la llave no es entonces su `AUDIO OUT`.
- **Los LED y medidores del panel** siguen mostrando la máquina, igual que siempre (también se
  leen después de los insertos).
- **La cola del delay** de una máquina que sale termina de sonar en `MIX OUT`.

**POWER en bypass** da la mezcla clásica entera, haya lo que haya conectado [U]. Sin ningún cable
en las máquinas el motor corre el código original, muestra por muestra.

**Un cable que no llega a MASTER OUT** deja la máquina en silencio: está fuera de la mezcla y no
se oye por ningún lado. El tooltip de su luz lo dice. La excepción es un cable que solo llega a
un KEY IN: la máquina sigue en la mezcla (15.2).

### 13.2 El patch

- Los cuatro nodos están siempre: no se mueven, copian ni quitan (`PatchError::Fixed`), no cuentan
  entre los 24 y no están en la columna. `ModuleKind::COUNT` sigue en 15 y `NODES` en 60 (84 desde
  task-250): `Machine` usa las cuatro instancias de un tipo.
- **Vienen sin cable** [U] en el rack por defecto, New, los presets y los `.rbr` de antes. El
  auto-ruteo (4) empieza en MASTER IN y nunca las usa: insertar, mover y quitar no las conecta.
- **Quitar un módulo que alimenta una máquina** la devuelve a la mezcla. El caso aparte es quitar
  un Mixer con una máquina en `IN 1`: curar con ella (4) dejaría a las de `IN 2`..`IN 4` en la
  mezcla sin nadie que la lleve; si la mezcla termina en un puerto libre, es la mezcla la que toma
  el lugar del Mixer (`RackPatch::unplug_healing`). Con un módulo de una entrada, la máquina
  sigue a lo que venía después, como cualquier cadena.
- En el plan las máquinas no son pasos: una entrada que viene de una lleva `MACHINE_STEP` y su
  número. Un plan sin esos cables es el de siempre.
- **Latencia**: una máquina llega con 0, como la mezcla. El Mixer (5.1) espera a la rama más
  lenta, así que una máquina limpia y otra por ORB-Vinyl quedan en tiempo.
- **`.rbr`**: puertos `machine_303a.out`, `machine_303b.out`, `machine_808.out` y
  `machine_909.out` en `[[audio]]`. La versión sigue siendo la 4: un archivo sin ellos carga
  como antes, y una app anterior descarta esos cables con su aviso.

### 13.3 Un solo fundido, en el motor

El motor suena primero y el rack después, así que nada se decide en dos lados:

1. Antes de cada llamada el reproductor pregunta al rack qué máquinas quiere afuera
   (`MasterRack::direct`) y se lo dice al motor (`Engine::set_direct`).
2. El motor cruza cada canal entre la mezcla y su salida en `DIRECT_FADE` = 448 muestras (10 ms,
   curva suave). Lo que la salida tiene de una muestra le falta a la mezcla: la suma es siempre la
   máquina una vez (`frame/direct.rs`).
3. El rack recibe la mezcla y las salidas de esa misma llamada (`process_stereo_routed`).

Conectar: el rack toma el cable nuevo primero y pide la máquina; llega por el fundido. Un cambio
que solo toca cables de máquinas no atenúa el resto (`RunPlan::differs_in_machines_only`).
Desconectar, o un cambio que deja a una máquina sin su cable: el cable viejo se queda hasta que el
motor la devolvió a la mezcla, una llamada o dos, y recién ahí cambia el plan. **POWER** hace lo
mismo y además atenúa (64 muestras de salida y 64 de entrada, unos 3 ms en total) en vez de
cortar de golpe como antes. En los dos casos el cambio pendiente es uno: el último gana (6.1).
Al encender POWER con máquinas ya cableadas, la ruta directa empieza en la llamada siguiente: en la
del cambio siguen en `MIX OUT`, así que si `MIX OUT` no tiene cable hay hasta una llamada (23 ms) de
silencio antes de que entren por su fundido.

Sin cables el motor corre su camino de siempre. En el hilo de audio no se reserva nada: los
búferes de las cuatro salidas están en `Audio`. **Offline** (el Export de la app):
`export_song_routed` da la mezcla y las salidas de las máquinas cableadas, en `RackSettings::direct`.

### 13.4 Las placas

- **LEVEL y PAN** son el fader y la perilla de esa máquina en el mixer del panel, mostrados otra
  vez [U]: no son ajustes del rack. No van al `.rbr` ni tienen jack de CV. Mover uno mueve el
  otro; se graban, siguen la automatización y marcan la canción igual, y los gestos son los del
  panel. Actúan con la máquina en MASTER o en DIRECT y con POWER en bypass. La app copia las
  posiciones del panel a `MachineStrips` antes de dibujar el rack y le pasa al panel los
  movimientos después (`App::machine_moves`).
- **La luz**: MASTER (verde) si la máquina suena en la mezcla, también en bypass con un cable
  puesto o con uno que solo va a un KEY IN (15.2; el tooltip lo dice); DIRECT (roja) si está
  afuera.
- **El medidor** es el del canal en el mixer del panel.
- **El aspecto** es el de la sección de cada máquina en el panel por defecto [U], con todos los
  SKIN y con cualquier mod: caras y letras son piezas de `orb-ui-art` (`parts/machines.rs`).
  Las cuatro tienen la altura de MASTER IN y los controles en los mismos lugares. Atrás son placas
  comunes del rack, con una marca del color de la máquina junto al nombre.
- Idea para después: que la placa siga los dibujos del mod cargado.

**Costo** (release, un MIXER solo en el rack, llamadas de 1024): 91 µs sin máquinas cableadas y 125 µs
con las cuatro, 34 µs más, el 0,15 % de los 23,2 ms de la llamada.

**Tests**: `crates/orb-engine/tests/machines.rs` (salidas, silencio con las cuatro, nunca dos veces
ni ausente, cola del delay, clics, export), `master_rack/patch/routing_tests.rs` (el patch),
`no_alloc` de orb-player, `crates/orb-ui/src/masterrack/machine_test.rs` (las placas en la app).

## 14. Módulos de terceros en el motor (task-250)

El motor acepta módulos que no conoce al compilar. El modelo está en `docs/third_party_modules.md`
2.1 a 2.5 y 5.1; el código, en `master_rack/ext.rs`. Lo que cambia de lo dicho arriba:

- `ModuleKind::Ext`, fuera de `COUNT`, `ALL` y `MOVABLE`: 24 huecos más, y cada uno cuenta entre los
  24 movibles. El *patch* guarda qué módulo hay en cada hueco, su número de copia (hasta 4 del
  mismo), sus puertos y su latencia.
- Insertar, mover, quitar y enchufar siguen las reglas de 3 y 4. Un módulo sin entradas es una
  fuente: al insertarlo no se abre ningún cable.
- La latencia y las líneas de 5 valen igual, con las cifras de 5.6. Un módulo con varias entradas
  las alinea en líneas propias, como el Mixer.
- Sin módulos de terceros el audio es el mismo, bit por bit.

**Tests**: `master_rack/ext/tests.rs`, `crates/orb-engine/tests/ext_no_alloc.rs` y `no_alloc` de
orb-player.

## 15. KEY IN de ORB-ClassComp (task-283)

ORB-ClassComp tiene una segunda entrada estéreo, **KEY IN** (`CLASSCOMP_KEY_IN`, puerto 1), para
una llave desde cualquier salida del *patch* [U]. Lo que llega solo alimenta al detector: no se oye,
salvo con SOLO. MIX, 808 y 909 y los `KEY OUT` de MASTER IN siguen iguales [U].

**Ejemplo: una 303 que hace bajar la mezcla.** `AUDIO OUT` de 303 A a `KEY IN` de ORB-ClassComp. La
303 sigue en la mezcla (luz MASTER) y cada nota suya baja todo. Con `AUDIO OUT` de la 808 pasa lo
mismo con la 808 limpia, que obedece a su nivel y su mute; el KEY en 808 oye en cambio su canal con
los insertos y sin el fader.

### 15.1 El selector

- KEY tiene cuatro posiciones: MIX, 808, 909 e **IN** [U]. Enchufar un cable en KEY IN elige IN;
  sacarlo vuelve a la de antes; a mano se puede girar siempre [U]. Mover el cable a otra salida
  no toca el selector (`RackSettings::follow_key_ins`, por instancia).
- En los ajustes IN es `ClassCompSettings::key_in`, aparte de `key` [D]: `key` es así la posición a
  la que se vuelve, también después de guardar y abrir, y el CV de KEY sigue con el rango de tres
  pasos de antes. Con IN puesto ese CV no hace nada, e IN no tiene CV (`NOT_CV_TARGETS`).
- **IN sin cable** no oye nada: no comprime. La placa dice NO CABLE en el lugar de ACTIVE.
- El detector pasa de una llave a otra en el acto, como siempre; lo que SOLO deja oír se funde.

### 15.2 Una máquina que solo se escucha sigue en la mezcla [U]

`RackPatch::routes` lo decide, solo con los cables, para el motor, el export, la luz y su tooltip:

| `Route` | Cuándo | Dónde suena | Luz |
|---|---|---|---|
| `Mix` | sin cable | mezcla de ReBirth | MASTER |
| `Tap` | todos sus caminos terminan en un KEY IN (`only_feeds_keys`) | mezcla, y su copia limpia va a la llave | MASTER |
| `Direct` | algún camino termina en otra parte | su cable | DIRECT |

- **Máquina > ORB-EQ1 > KEY IN**: `Tap`. Los módulos del camino no cambian nada.
- **SPLITTER con una salida a KEY IN**: la salida libre no cuenta; si la otra va a audio, `Direct`.
- **Un camino que muere en un módulo sin cable de salida** es audio, `Direct`: la máquina queda en
  silencio y el tooltip lo dice, como en 13.
- **ACTIVE apagado, o KEY girado a mano a MIX, 808 o 909**: no cambian la ruta. Girar una
  perilla no debe mover una máquina de lugar. POWER en bypass sí: todo a la mezcla.
- **Módulos de terceros**: todas sus entradas son audio, porque su manifiesto no marca una llave.
  Si más adelante la marca, el lugar es `PortRef::is_key`.

### 15.3 El cambio sin clic

El motor da de cada máquina dos cosas con su propio fundido de `DIRECT_FADE` (`frame/direct.rs`): la
salida de 13.3 y una copia limpia, el **tap**, que no le saca nada a la mezcla
(`Engine::render_tapped`). Un KEY IN y los módulos que solo llevan a uno leen el tap
(`TAP_STEP` en el plan), también a través de Splitters, así que la llave sigue entera mientras la
máquina cruza entre la mezcla y un cable de audio. El rack pide la menor de las dos rutas, la del plan
que corre y la del que espera, y cambia de plan cuando el motor ya no da lo que el nuevo no usa.

- Entre la mezcla, KEY IN y una entrada de audio, si solo se mueven cables de máquinas, no hay *duck*
  y la máquina suena en un solo lugar en cada muestra (menos de 4/32768 de diferencia, 1:1).
- Si cambia otro cable (el de un Splitter), el *duck* de 6.3 cubre el cambio. Si la máquina llega al
  KEY IN y al audio por un módulo común que no es un Splitter (máquina > EQ > SPLITTER), la llave
  tiene además un hueco de hasta una llamada y un fundido, unos 33 ms, en ese cambio.

### 15.4 El tiempo

`A` (5.1) es la latencia mayor de las dos entradas, con cable, esté KEY donde esté. El audio y KEY IN
esperan cada uno en su línea (`SliceCtx::in_delay`) y la llave interna espera `A`. Sin cable en
KEY IN el audio espera 0 y no cambia ninguna muestra. Una llave que llega más tarde retrasa el audio:
sube la latencia del rack, que el export compensa. El límite es el de siempre
(`PatchError::LatencyFull`), y un ciclo por KEY IN se rechaza (`Cycle`).

### 15.5 Auto-ruteo

KEY IN se cablea solo a mano. Insertar y mover no lo conectan ni abren su cable, y un módulo que solo
alimenta KEY INs no es vecino de nadie (4). Al quitar un módulo que lo alimentaba, el cable pasa a lo
que entraba en ese módulo. El cable viaja con ORB-ClassComp al moverlo; si
en el lugar nuevo cerraría un ciclo, se saca y la barra de estado lo dice (`Routed::skipped_key`).

Un cable que solo escucha (a un KEY IN, o a módulos que solo llevan a uno) puede ocupar la salida
principal de `A`. Las reglas de 4 quedan así:

- **Insertar o mover a ese lugar.** Las reglas 1 y 2 no abren ese cable; la 3 vale igual. En la 4,
  `M` toma otra salida libre con el sonido de `A`: la de `A`, o la de un Splitter que `A` alimenta y
  que solo lleva a un KEY IN (`RackPatch::free_output`). Si no hay ninguna (OUT A al KEY IN y OUT B
  a un módulo que no es el de abajo), `M` queda sin cables, los vecinos no se tocan y la barra de
  estado lo dice (`Routed::no_output`). Los `KEY OUT` de MASTER IN no cuentan como salida de la
  mezcla.
- **Quitar o mover un Splitter** con OUT A en un KEY IN y OUT B en el audio: lo que lo alimentaba
  pasa al audio, no a la llave (`RackPatch::healed`). El KEY IN queda sin cable y KEY vuelve a su
  posición de antes.
- **Quitar un Mixer de máquinas**: el final de la mezcla se busca también más allá de un cable que
  solo escucha, por la otra salida del Splitter (`mix_end`).
- Lo que una de estas operaciones deja sin su cable, o una máquina que deja de oírse, se dice en la
  barra de estado (`MasterRack::say_lost` en `column.rs`).

### 15.6 `.rbr`

El cable es `to = "classcomp.key_in"` y la posición `key_in = true` en la tabla, junto a `key`; los
dos se escriben solo si se usan, y la versión no cambia. Una app anterior abre el rack, descarta el
cable, ignora la clave, avisa las dos cosas en la barra de estado y deja KEY en `key`. Un valor
nuevo en `key` le habría hecho rechazar el archivo entero. Un caso queda distinto ahí: con
máquina > SPLITTER > KEY IN, la app anterior conserva el primer cable y la máquina queda en
silencio (13.1); el cable descartado está en el aviso.

**Memoria**: dos líneas de 8192 muestras más por copia, 1 MiB en total, reservadas al crear el rack.

**Tests**: `crates/orb-engine/tests/key_in.rs` (detector, SOLO, tiempo, copias), `machines.rs` (los
cruces con el motor), `master_rack/patch/routing_tests.rs` (la regla y el auto-ruteo), `no_alloc` de
orb-player, `rack_file.rs` de orb-cli y `masterrack/machine_test.rs` y `masterrack.rs` de orb-ui.
