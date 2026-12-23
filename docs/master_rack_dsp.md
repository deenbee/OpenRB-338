# Master Rack DSP Specification & Design Guide (OpenRB-F38)

Este documento describe la arquitectura, la cadena de procesamiento de señal (DSP),
los módulos individuales, la integración en el motor de audio y la interfaz gráfica
del **Master Rack** para OpenRB-F38.

Cualquier agente, desarrollador o asistente que trabaje en esta funcionalidad
debe seguir estrictamente los principios aquí definidos.

> **Actualización (versión 2 del rack):** el DSP, la ventana, los archivos `.rbr` y la exportación
> se describen en `docs/master_rack.md`, que **prevalece** sobre este documento donde difieran
> (EQ paramétrico de 6 bandas con modo Estéreo/Mid/Side, limitador con true peak, medidores LUFS,
> `.rbr` junto al `.rbs` solo con el rack activo, y exportación procesada por el rack).
> La regla 1 de abajo ("toda canción inicia en bypass") sigue valiendo, con una excepción: una
> canción que tiene su `NOMBRE.rbr` al lado lo carga y arranca con el rack activo.

---

## 1. Principios Fundamentales y Reglas de Oro

1. **Bypass por defecto en la carga de canciones:**
   - Todo archivo `.rbs` cargado en OpenRB-F38 **inicia siempre con el Master Rack en Bypass**.
   - En estado Bypass, el motor de ReBirth 2.01 opera de forma 100% pura y bit-exacta
     a la emulación histórica original. Ningún proceso ni latencia extra se añade a la señal.
   - Los tests de regresión del motor (`cargo test`, tests de golden corpus) no deben verse afectados.

2. **Etapa Final Exclusiva (Post-Master):**
   - El Master Rack no altera los canales individuales ni los efectos internos (PCF, Compresor 
     clásico, Distortion, Delay de envío).
   - Su punto de inserción es estrictamente **la etapa final de salida estéreo**, después del 
     sumador y del fader maestro de ReBirth.
   - En lugar de enviar la salida flotante directamente al conversor entero de 16 bits 
     con recorte duro (`clamp` entre -32768 y 32767), cuando el Master Rack está activo,
     la señal en coma flotante (`f32`/`f64`) se procesa a través de la cadena moderna de
     remasterización.

3. **Activación Explícita:**
   - El Master Rack solo procesa audio si el usuario lo enciende explícitamente mediante
     el interruptor **Power / Bypass** en la ventana del rack, o si selecciona un preset 
     de masterización en el editor.

4. **Presets y Remasterización No Destructiva:**
   - La configuración del Master Rack es independiente del archivo `.rbs`.
   - Permite al usuario aplicar remasterizaciones contemporáneas (club punch, calidez de cinta,
     volumen comercial sin distorsión digital) conservando el archivo `.rbs` original 100% compatible.

---

## 2. Diagrama de Flujo de Señal DSP

```
                                  +------------------------------+
                                  |   Salida del Mezclador RBS   |
                                  |   (Canales + Delay + Fader)  |
                                  +--------------+---------------+
                                                 |
                                                 v
                                    +--------------------------+
                                    | Master Rack Power Switch |
                                    +------------+-------------+
                                                 |
                        +------------------------+------------------------+
                        | [Bypass = true]                                 | [Active = true]
                        v                                                 v
             +---------------------+                       +-------------------------------+
             | Conversor Clásico   |                       | 1. Sub-Clean High-Pass Filter |
             | Float a Int16 Clamp |                       |    (25-30 Hz Infrasonic HPF)  |
             +----------+----------+                       +---------------+---------------+
                        |                                                 |
                        |                                                 v
                        |                                  +-------------------------------+
                        |                                  | 2. 4-Band Mastering EQ        |
                        |                                  |    (Low / Low-Mid / Hi-Mid /  |
                        |                                  |     High Air Shelf)           |
                        |                                  +---------------+---------------+
                        |                                                 |
                        |                                                 v
                        |                                  +-------------------------------+
                        |                                  | 3. Stereo Management          |
                        |                                  |    (Bass Mono <100Hz + Width) |
                        |                                  +---------------+---------------+
                        |                                                 |
                        |                                                 v
                        |                                  +-------------------------------+
                        |                                  | 4. Vintage Tape / Saturation  |
                        |                                  |    (Harmonic Glue & Warmth)   |
                        |                                  +---------------+---------------+
                        |                                                 |
                        |                                                 v
                        |                                  +-------------------------------+
                        |      Sidechain HPF (80-120Hz) -> | 5. Master Bus Compressor      |
                        |                                  |    (SSL VCA style + Dry/Wet)  |
                        |                                  +---------------+---------------+
                        |                                                 |
                        |                                                 v
                        |                                  +-------------------------------+
                        |                                  | 6. Brickwall Limiter          |
                        |                                  |    (Lookahead + True Peak)    |
                        |                                  +---------------+---------------+
                        |                                                 |
                        |                                                 v
                        |                                  +-------------------------------+
                        |                                  | 7. Medidores Master           |
                        |                                  |    (VU / Peak / Gain Reduct.) |
                        |                                  +---------------+---------------+
                        |                                                 |
                        +------------------------+------------------------+
                                                 |
                                                 v
                                  +------------------------------+
                                  | Salida de Audio / Exportador |
                                  +------------------------------+
```

---

## 3. Especificación Detallada de los Módulos DSP

### Módulo 0: Master Power & Input Gain
- **Power Switch:** `Bypass` (Off) / `Active` (On).
- **Input Trim:** -24 dB a +3 dB (default: 0 dB; task-265).
- **LED Indicator:** Verde cuando está activo y procesando, apagado en Bypass.

### Módulo 1: Sub-Clean (Infrasonic High-Pass Filter)
- **Función:** Elimina frecuencias subgraves inaudibles (< 25-30 Hz) que consumen headroom
  y provocan que los compresores bombeen innecesariamente ante bombos graves de TR-808.
- **Topología:** Filtro Butterworth paso alto de segundo orden (12 dB/octava).
- **Parámetros:**
  - `enabled`: bool (default: true cuando el rack está activo).
  - `cutoff`: 20 Hz, 25 Hz, 30 Hz, 40 Hz (default: 25 Hz).
- **Hoy (task-235, decisión task-234 del 2026-12-18):** no es un módulo propio. Es la etapa de
  entrada de ORB-EQ1 (`EqModule` en `crates/orb-engine/src/master_rack/modules.rs`), una por
  copia del EQ, con su propio interruptor (funciona con el EQ apagado): dos secciones paso alto
  en cascada por canal (24 dB/oct), en f64, antes de los cortes y las bandas; los ajustes son el
  `sub_clean` del banco de la instancia, y sus claves `eq.sub_clean.enabled` y
  `eq.sub_clean.cutoff_hz` (20 a 40 Hz continuo). task-212 lo había hecho módulo aparte; el
  cambio revierte eso solo para SUB CLEAN (`docs/modular_rack.md` 1.2).

### Módulo 2: 4-Band Mastering EQ
- **Función:** Ajuste tonal analógico musical con curvas suaves.
- **Bandas:**
  1. **Low Shelf:** 60 Hz / 100 Hz conmutable, ganancia de -9 dB a +9 dB (default: 0 dB).
  2. **Low-Mid Bell:** Frecuencia central ajustable entre 200 Hz y 800 Hz, Q suave (~0.8 a 1.2),
     ganancia de -6 dB a +6 dB (ideal para limpiar el sonido acartonado de cajas y 303s).
  3. **High-Mid Bell:** Frecuencia central ajustable entre 1.5 kHz y 5 kHz, Q suave (~1.0),
     ganancia de -6 dB a +6 dB (presencia y mordida del TB-303).
  4. **High Shelf (Air Band):** 10 kHz / 12 kHz conmutable tipo Baxandall, ganancia de -9 dB a +9 dB
     (brillo sedoso para platillos de 909 y colas de delay).
- **Bypass por módulo:** Interruptor individual On/Off para la sección de EQ.

### Módulo 3: Stereo Management & Bass Mono
- **Función:** Control de imagen estéreo y coherencia de fase para clubes y sistemas de sonido.
- **Sub-procesadores:**
  - **Bass Mono Maker:** Filtro divisor (crossover Linkwitz-Riley o Butterworth a frecuencia `F_mono`, 
    típicamente 100 Hz). Toda la energía por debajo de esta frecuencia se suma a mono `(L+R)*0.5`,
    dejando intacto el campo estéreo por encima de ella.
  - **Stereo Width:** Matriz Mid/Side `M = (L+R)*0.5`, `S = (L-R)*0.5`. Ganancia del canal `S`
    ajustable de 0.0 (mono completo) a 2.0 (200% súper ancho), con 1.0 (100% original).
- **Parámetros:**
  - `mono_freq`: 60 Hz a 150 Hz (default: 100 Hz).
  - `mono_enabled`: bool (default: true).
  - `width`: 0% a 200% (default: 100%).

### Módulo 4: Vintage Tape / Tube Saturation
- **Función:** Generación de armónicos pares e impares suaves para compactar los transitorios
  agresivos de la batería 909 y la resonancia del 303 ("pegamento" analógico).
- **Algoritmo:** Función de transferencia de saturación no lineal suave tipo `tanh` o polinomio
  de soft-clipping con sobremuestreo interno ligero para evitar aliasing en frecuencias altas.
- **Parámetros:**
  - `enabled`: bool (default: true).
  - `drive`: 0.0 a 10.0 (ajusta el nivel de excitación no lineal).
  - `color`: Warm (predominio de armónicos pares) / Bright (armónicos impares).
  - `mix`: 0% a 100% (Dry/Wet).

### Módulo 5: Master Bus Compressor (VCA / SSL G-Master Style)
- **Función:** Dinámica de bus maestro con respuesta de consola analógica.
- **Sidechain High-Pass Filter (HPF):** La señal de detección pasa por un filtro paso alto a 90 Hz,
  evitando que el subgrave del bombo active excesivamente el detector y hunda toda la mezcla.
- **Parámetros:**
  - `enabled`: bool (default: true).
  - `threshold`: -30 dB a 0 dB (default: -10 dB).
  - `ratio`: 1.5:1, 2:1, 4:1, 10:1 (default: 2:1).
  - `attack`: 0.1 ms, 0.3 ms, 1 ms, 3 ms, 10 ms, 30 ms (default: 10 ms para preservar transitorios).
  - `release`: 100 ms, 200 ms, 400 ms, 800 ms, o Auto (default: Auto).
  - `sidechain_hpf`: bool (default: true a 90 Hz).
  - `makeup_gain`: 0 dB a +15 dB.
  - `mix`: 0% a 100% (Dry/Wet para compresión paralela "New York style").

### Módulo 6: Brickwall Lookahead Limiter & Maximizer
- **Función:** Prevenir absolutamente cualquier distorsión por recorte digital (0 dBFS) y permitir
  elevar la sonoridad competitiva si el usuario lo desea.
- **Características:**
  - Buffer de anticipación (*lookahead*) de 1 ms (44 muestras a 44.1 kHz).
  - Liberación inteligente dependiente del programa.
  - Techo de salida seguro (*True Peak Ceiling*): fijado en -0.1 dB o -0.3 dB.
- **Parámetros:**
  - `enabled`: bool (default: true).
  - `gain_boost`: 0 dB a +12 dB (eleva el nivel hacia el limitador).
  - `ceiling`: -1.0 dB a -0.1 dB (default: -0.1 dB).

### Módulo 7: Medición y Vúmetros
- **Visualización:**
  - Medidor de reducción de ganancia (GR) del compresor (0 dB a -12 dB).
  - Vúmetros analógicos con aguja balística estéreo (L/R) para nivel RMS / Peak.
  - Indicador de saturación / actividad del limitador (LED Clip/Limit).
  - Indicador de correlación de fase (-1.0 a +1.0).

---

## 4. Estructura de Datos y Modelo en Rust

Se recomienda estructurar los tipos en un módulo `master_rack` (por ejemplo en `crates/orb-engine`
o `crates/orb-player` según la integración):

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MasterRackSettings {
    pub active: bool,
    pub input_trim_db: f32,
    pub sub_clean: SubCleanSettings,
    pub eq: MasterEqSettings,
    pub stereo: StereoSettings,
    pub saturation: SaturationSettings,
    pub compressor: BusCompressorSettings,
    pub limiter: LimiterSettings,
}

impl Default for MasterRackSettings {
    fn default() -> Self {
        Self {
            active: false, // ¡SIEMPRE en Bypass por defecto!
            input_trim_db: 0.0,
            sub_clean: SubCleanSettings::default(),
            eq: MasterEqSettings::default(),
            stereo: StereoSettings::default(),
            saturation: SaturationSettings::default(),
            compressor: BusCompressorSettings::default(),
            limiter: LimiterSettings::default(),
        }
    }
}
```

---

## 5. Sistema de Presets

Los presets se definen en formato JSON o estructuras preconfiguradas:
1. **Default (Bypass):** Todo en bypass, sonido 100% ReBirth 2.01 clásico.
2. **Acid Club Punch:** EQ realzando 60Hz y 3kHz, compresión rápida 4:1 con sidechain HPF activo, saturación media, limitador a +3dB boost.
3. **90s Warehouse Rave:** Saturación de cinta alta, compresión gruesa estilo VCA, pegada en graves y ancho estéreo ampliado al 125%.
4. **Clean & Transparent Master:** Sub-clean activo a 30Hz, compresión suave 1.5:1, limitador con ceiling a -0.1 dBTP para distribución digital.
5. **Warm Analog Tape:** Calidez analógica redondeando la resonancia del TB-303 y la agresividad de los platillos del 909.

Los presets de usuario se guardan en el directorio de configuración o carpeta de presets del usuario como archivos `.json`.

---

## 6. Integración en la Interfaz de Usuario (`orb-ui`) y Compatibilidad con Assets SVG

- **Acceso:**
  - Menú principal: `View > Master Rack...`
  - Atajo rápido: Click en el medidor/fader master del panel principal.
- **Diseño Visual de Rack 19":**
  - Ventana flotante con estilo de rack analógico de estudio (19" rack mount).
  - Placas frontales metálicas cepilladas o anodizadas oscuras acordes a la estética de ReBirth.
  - Vúmetros analógicos iluminados en ámbar con agujas balísticas e indicadores de pico.

### Reutilización y Compatibilidad Total con Assets SVG del Skin
OpenRB-F38 cuenta con un sistema vectorial de renderizado de assets SVG en `assets/ui/` y `assets/modern_ui/`, gestionados a través de `orb-ui-art` y `art.rs`. La interfaz del Master Rack debe integrarse con estos assets existentes para conservar la coherencia estética del sintetizador:

1. **Perillas Giratorias (Knobs Vectoriales):**
   - El rack puede reutilizar las perillas existentes renderizando la base (`body`) y el puntero rotado (`pointer`) según el valor del parámetro:
     - `knob_gray_body.svg` / `knob_gray_pointer.svg`: Ideal para controles de frecuencias y ganancias de EQ y Make-up.
     - `knob_909_body.svg` / `knob_909_pointer.svg`: Ideal para controles de dinámica (Threshold, Ratio, Release).
     - `knob_808_red_body.svg` / `knob_808_red_pointer.svg`: Ideal para saturación analógica (Drive / Warmth).
     - `knob_808_white_body.svg` / `knob_808_white_pointer.svg`: Controles auxiliares y mezclas Dry/Wet.
     - `knob_303_body.svg` / `knob_303_pointer.svg`: Perillas clásicas metálicas del TB-303.
2. **Interruptores de Encendido y Conmutadores (Switches):**
   - Botón maestro Power / Bypass y activación por módulo:
     - `power_fx_on.svg` y `power_fx_off.svg`: Botón retroiluminado con LED verde/rojo para encendido general.
     - `switch_fx_0.svg` y `switch_fx_1.svg`: Conmutadores basculantes de palanca para selección de bandas (ej. 60Hz/100Hz, 10kHz/12kHz, Warm/Bright).
     - `mixsw_on.svg` y `mixsw_off.svg`: Pulsadores con indicador integrado.
3. **Medición, Vúmetros y LEDs de Reducción de Ganancia (GR):**
   - **Módulos de LEDs de Ganancia Reducida:**
     - `gr_led_green.svg`, `gr_led_amber.svg`, `gr_led_red.svg` y sus variantes apagadas (`gr_led_off_g.svg`, `gr_led_off_y.svg`, `gr_led_off_r.svg`) del compresor de ReBirth, permitiendo una escala idéntica de reducción de ganancia (1 dB, 2 dB, 4 dB, 6 dB, 9 dB, 12 dB).
   - **Vúmetros y Barras de Nivel Estéreo:**
     - La serie `meter_15x56_0.svg` hasta `meter_15x56_10.svg` (las 11 etapas de los vúmetros de barra de ReBirth) para monitoreo estéreo ultra-fiel.
4. **Texturas y Paneles de Fondo:**
   - Texturas de chasis modular: `desk_tile_brushed.svg`, `desk_tile_carbon.svg`, o placas frontales oscuras metálicas de `assets/ui/`.
5. **Compatibilidad con Mods y Skins:**
   - Si el usuario carga un Mod de ReBirth (`.rbm`) o cambia de tema/skin en el futuro, los componentes del Master Rack adaptan su aspecto automáticamente tomando los elementos vectoriales correspondientes.

---

## 7. Exportación de Audio

En el diálogo de exportación de audio ("Export Loop as Audio File..." o "Export Song to Audio..."):
- Debe existir una casilla de verificación:
  `[x] Apply Master Rack processing (remastered)`
- Por defecto, esta casilla reflejará el estado actual del Master Rack (si el usuario lo tiene activo en la sesión de reproducción, se exporta procesado; si está en bypass, se exporta el render clásico original).
