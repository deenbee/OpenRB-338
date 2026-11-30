# Master Rack: cómo funciona (notas de diseño)

Resumen de la versión 2 del Master Rack de OpenRB-F38: DSP nuevo, ventana nueva, archivos
`.rbr` y exportación. Complementa a `docs/master_rack_dsp.md` (la especificación original). **Si
los dos difieren, manda este documento.**

## 1. Regla de oro

El motor original de ReBirth es la prioridad y no se toca. El rack es un proceso *posterior*:

- **Bypass** (el estado por defecto de toda canción): la salida es la del motor original, bit
  a bit, sin latencia. Vale para el sonido en vivo y para la exportación.
- **Activo**: el audio ya renderizado por el motor pasa por el rack ("sonido moderno"). Nunca se
  procesan los canales ni los efectos internos del motor.

## 2. Qué se guarda y dónde

| Archivo | Contenido | Cuándo |
|---|---|---|
| `NOMBRE.rbs` | La canción, en el formato original de ReBirth. **Nunca cambia.** | Siempre que se guarda |
| `NOMBRE.rbr` | El preset del rack ("ReBirth Rack"), texto TOML | Solo si el rack está **activo** al guardar |

Reglas:

- Al **guardar** una canción (Guardar o Guardar como) con el rack activo, se escribe
  `NOMBRE.rbr` en la misma carpeta y con el mismo nombre (`Path::with_extension("rbr")`, igual
  en Windows y Linux).
- Con el rack en bypass, o si nunca se usó, **no se crea ningún `.rbr`**. Un `.rbr` viejo que ya
  exista no se borra ni se modifica (ver "Preguntas abiertas").
- Al **abrir** una canción, el rack arranca en bypass; si junto a la canción hay un `NOMBRE.rbr`
  válido, se carga y el rack queda activo. Un `.rbr` roto no impide abrir la canción: suena en
  bypass y la barra de estado explica el motivo.
- Un error al escribir el `.rbr` no impide guardar la canción (solo se avisa en la barra de
  estado).
- Los mismos archivos sirven de **presets manuales**: en la ventana del rack, `Load .rbr…` y
  `Save .rbr…` abren el navegador de archivos (modos `OpenRack` y `SaveRack`). Cargar un `.rbr`
  enciende el rack. Los presets de fábrica y los de la lista ("Keep in list", solo durante la
  sesión) conviven con esto.

### Formato `.rbr`

TOML con `format = "OpenRB-F38 Master Rack"` y `version = 1`, una tabla por etapa
(`sub_clean`, `eq` con `eq.bands`, `stereo`, `saturation`, `compressor`, `limiter`). `active` no
se guarda: un preset cargado está encendido. El lector parte de los valores por defecto (una
clave que falta los conserva), limita cada número al rango de su control (un archivo editado a
mano no puede sacar el rack de rango) e ignora los `NaN`. Una versión mayor que la que conoce la
app se rechaza con un mensaje. Código: `crates/orb-ui/src/rack_file.rs` (con tests).

## 3. Cadena de señal (`crates/orb-engine/src/master_rack.rs`)

1. **Trim de entrada** ±12 dB.
2. **Sub Clean**: pasa-altos de 24 dB/oct a 20–40 Hz.
3. **EQ paramétrico de 6 bandas**: pasa-altos y pasa-bajos opcionales (12 o 24 dB/oct) → banda 1
   shelf grave, bandas 2–5 campanas, banda 6 shelf agudo → ganancia de salida del EQ. Cada banda
   tiene frecuencia (20 Hz–20 kHz), ganancia (±12 dB), Q (0,3–10; en los shelves es el Q del
   shelf), activa/inactiva y **a qué señal actúa: Estéreo, Mid o Side**. Las bandas estéreo se
   aplican primero (izquierda/derecha); luego las Mid/Side en el dominio M/S. Un filtro RBJ por
   banda; la curva de la ventana usa exactamente los mismos filtros que el audio.
4. **Estéreo**: ancho 0–200 % y *bass mono* (24 dB/oct sobre la señal Side, así que lo que hay
   debajo del cruce es mono de verdad y una señal mono pasa intacta).
5. **Saturación** cinta/transformador: tanh con antiderivada (ADAA, sin aliasing), asimetría
   para armónicos pares ("warmth"), compensación de nivel (subir el drive agrega armónicos pero
   no volumen), bloqueo de DC, mezcla seco/húmedo.
6. **Compresor de bus tipo VCA**: detector en dB, rodilla blanda (0–12 dB), release automático
   dependiente del programa (valor negativo = auto), sidechain pasa-altos con frecuencia
   ajustable (20–300 Hz), make-up y mezcla paralela.
7. **Limitador "lookahead" / maximizer**: 64 muestras de anticipación, ganancia suavizada (sin
   escalones), estimación de *true peak* con interpolación 4x (techo en dBTP; opcional) y techo
   de salida entre –3 y –0,1 dB.
8. **Medidores**: pico de entrada y salida, reducción de ganancia del compresor y del limitador,
   sonoridad momentánea y de corto plazo (LUFS, K-weighting BS.1770, 100 ms/3 s) y correlación
   de fase.

Todos los controles de ganancia se suavizan por muestra (sin clics). `process_stereo` no reserva
memoria (todo son arreglos de tamaño fijo): el test `no_alloc` del reproductor sigue siendo
válido.

**Latencia:** con el limitador activo el rack retrasa la salida 64 muestras (≈1,45 ms a
44,1 kHz). Con el rack en bypass es cero.

## 4. Exportación (WAV, FLAC, OGG)

`File > Export` renderiza la canción con el motor original (lo mismo que `orb render`) y:

- con el rack **en bypass**, escribe exactamente ese render (código sin cambios);
- con el rack **activo**, pasa el render por `process_interleaved_i16` (mismo DSP que el sonido
  en vivo) antes de codificar. La latencia del limitador se compensa: se descartan las primeras
  64 muestras y la cola se vacía con silencio, así que el archivo dura lo mismo, queda en
  tiempo y no se corta el final. Los tres formatos salen igual procesados.

## 5. La ventana (`crates/orb-ui/src/masterrack.rs`)

Consola de mastering de 19" en tema oscuro: placas con tornillos y, a los costados, **los mismos
SVG de madera del panel principal, en la madera que el usuario eligió en sus ajustes**
(`art::wood_part_names()`: original, roble, nogal, cerezo o ébano). Los controles son las
**perillas redondas del TB-303** del panel (`knob_303_body` + `knob_303_pointer` girado): arrastrar
arriba/abajo, `Shift` para ajuste fino, rueda del ratón, doble clic para el valor por defecto.

Unidades, de arriba abajo: cabecera (POWER, presets, `Load/Save .rbr`), medidores, entrada /
sub clean / estéreo, EQ (gráfico de respuesta con un punto arrastrable por banda: horizontal =
frecuencia, vertical = ganancia, doble clic = ganancia 0; panel de la banda elegida con GAIN /
FREQ / Q y Estéreo-Mid-Side; cortes y salida), saturación, compresor y limitador.

Si la skin es la moderna se usa la perilla `knob_22` en lugar de la 303.

**Rueda del ratón:** con el puntero sobre una perilla la rueda es de la perilla y la barra de
desplazamiento vertical de la ventana no se mueve (la entrada de scroll se consume en la perilla,
también si está bloqueada). Fuera de las perillas la rueda desplaza la ventana como siempre.

**Textura (`TEXTURE`, en la cabecera):** encendida, el fondo del rack usa la misma textura de
escritorio del panel principal, con el patrón y el tono que el usuario eligió en sus ajustes
(`backdrop::paint_surface`), y las placas son algo translúcidas. Apagada, fondo y placas lisos. Se
guarda en los ajustes (`rack_texture`, por defecto activada).

Presets de fábrica: Default (bypass), Console Glue (estilo TG), Acid Club Punch, 90s Warehouse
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

- Motor: 35 tests (`master_rack/tests.rs`): bypass exacto, rack neutro transparente, EQ (bandas,
  shelves, cortes 12/24 dB, Mid/Side, ganancia de salida), saturación (nivel, DC, armónicos),
  compresor (GR, rodilla, auto release), limitador (techo, true peak, retardo puro, rampas), LUFS
  contra la referencia EBU (–23 LUFS), correlación, sin clics al mover un control, cadena extrema
  finita y bajo el techo, procesado offline (duración, tiempo, cola).
- UI: `rack_file` (ida y vuelta, rangos, errores, ruta hermana, archivo real) y `masterrack`
  (presets en rango y exportables a `.rbr`, mapeo de perillas y del gráfico).

## 9. Notas de integración

- `Command` del reproductor creció (el rack lleva más parámetros): se añadió
  `#![allow(clippy::result_large_err)]` en `orb-player` con su explicación.
- Cambios en archivos existentes: `app.rs` (`paint_part_rotated` pasa a `pub(crate)`, la petición
  del rack al navegador), `menu.rs` (.rbr al guardar/abrir, exportación, modos del navegador),
  `browser.rs` (modos `OpenRack`/`SaveRack`), `lib.rs` (`pub mod rack_file`),
  `orb-player/src/lib.rs` (el `allow`).

## 10. Preguntas abiertas

- Si se guarda en bypass una canción que ya tiene un `.rbr`, hoy el `.rbr` viejo queda como
  está y volverá a activar el rack al reabrir la canción. Alternativa: borrarlo o preguntar.
- Los presets "Keep in list" se pierden al cerrar la app; se puede guardar un `.rbr` o añadir una
  carpeta de presets de usuario.
