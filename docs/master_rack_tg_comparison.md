# Master Rack vs TG Mastering (Waves): comparación medida

Material: `TG_Mastering/dry_1file_4loops/test_4_loops_dry.wav` (16 s, 44,1 kHz, 24 bits, pico
-10,5 dBFS, RMS -29,6 dBFS) y 8 renders con TG Mastering ("AR TG Mastering Stereo", presets
`bright_and_open`, `clear_and_wide`, `glue_punch`, `hifi_vibe`, `pop_and_dance`,
`pop_m-s_widner`, `pump`, `warm_it_up`; `defaults` es idéntico al seco, bit a bit).
Scripts en `TG_Mastering/tools/` (`lib.py`, `sig.py`, `fit.py`, Python + numpy + scipy).

## 1. Qué hace TG con este material

- Es **casi lineal**: coherencia seco→TG ≈ 0,97–1,00 en todo el espectro en 7 de 8 presets. Lo
  que hace es una curva de EQ (distinta en Mid y en Side), ganancia de salida y ensanchado del
  Side. `pump` es la excepción (coherencia 0,77–0,93: ahí sí actúa el compresor: la variación
  de nivel a corto plazo baja 1,7 dB).
- Los loops son flojos (pico -10 dB), así que el limitador de TG casi no trabaja: **este material
  no sirve para comparar limitador ni saturación**. Para eso hace falta una segunda ronda con
  material caliente (ver §4).

## 2. Resultado: el EQ + estéreo del rack reproduce las curvas de TG

Se midió la función de transferencia Mid y Side (estimador H1, 1/6 de octava, 45 Hz–18 kHz) de
cada preset de TG y se ajustaron las 6 bandas del rack (con su destino Estéreo/Mid/Side), la
ganancia de salida y el ancho. Luego se procesó el seco con el motor real del rack y se midió
contra el render de TG:

| Preset TG | Error de curva del ajuste (dB RMS) | Diferencia espectral real (dB RMS) | S/M TG vs rack (dB) |
|---|---|---|---|
| hifi_vibe | 0,06 | 0,05 | -19,9 / -19,9 |
| clear_and_wide | 0,19 | 0,09 | -17,2 / -17,1 |
| pop_m-s_widner | 0,20 | 0,14 | -17,6 / -17,6 |
| bright_and_open | 0,20 | 0,17 | -17,5 / -17,4 |
| pop_and_dance | 0,21 | 0,13 | -14,9 / -15,9 |
| warm_it_up | 0,24 | 0,20 | -19,5 / -19,2 |
| glue_punch | 0,63 | 0,24 | -14,3 / -14,3 |
| pump (solo parte lineal) | 0,53 | 0,32 | -14,3 / -13,7 |

Es decir: **en timbre y en imagen estéreo el rack alcanza a TG con menos de 0,3 dB de diferencia**
en estos presets; las capacidades del EQ (Mid/Side por banda, shelves, Q) son suficientes. Los
ajustes están en `TG_Mastering/fitted_rbr/*.rbr` (cárgalos con `Load .rbr…`) y los renders del
rack en `TG_Mastering/rack_wav/`. Tienen compresor, saturación, limitador y sub clean apagados:
son el EQ/estéreo/ganancia puros, con la misma ganancia de salida que TG.

## 3. Lo que NO coincide (y por qué)

- **Forma de onda**: la resta rack - TG queda en -6 a -12 dB, no mucho más: TG no es de fase
  lineal y el rack tampoco copia su fase (solo la magnitud). No se oye como timbre, sí cambia
  los picos: el factor de cresta difiere 0,6–1,2 dB (hasta 2,5 en `pump`, que comprime).
- **Dinámica de `pump`**: el compresor/limitador de TG baja la dinámica corta 1,7 dB y sube la
  cresta 4,6 dB (efecto "pump"). El rack no se ha afinado contra eso todavía.
- **Saturación / cinta ("Tape Equalizer")**: no medible con este material.

## 4. Siguiente ronda (para afinar compresor, limitador y saturación)

Exportar de nuevo, desde Reason, **el mismo loop normalizado a pico ≈ -0,3 dBFS** (solo
ganancia: sin compresión ni clip) en seco y con TG en: `pump`, `glue_punch`, y uno con el
limitador en `LIMIT` y `RECOVERY` alto (más una captura de los knobs de cada uno). Con eso se
compara reducción de ganancia, tiempos y armónicos y se ajustan `compressor`, `limiter` y
`saturation`.

- **El RMS no es un objetivo**: el loop tiene un factor de cresta de 19,1 dB, así que con el
  pico en 0 dBFS su RMS no pasa de ≈ -19 dBFS; un RMS de -12 solo se alcanza comprimiendo, y
  entonces el seco ya no sería seco.
- **Lo que hace trabajar al limitador es TG**: en cada render con limitador, subir la entrada o
  el drive de TG hasta que su medidor marque **3–6 dB de reducción de ganancia**, y anotar ese
  ajuste en la captura.
- Intento del 29-11-2026: `dry_1file_4loops/test_4_loops_dry_(highgain).wav` es el mismo loop
  +8,05 dB (pico -2,43 dBFS, RMS -21,51 dBFS, cresta 19,1 dB, sin muestras a 0 dBFS). Es solo
  ganancia, bien hecho, pero le faltan ≈ 2,1 dB para llegar a -0,3 dBFS.

### 4.1 Segunda ronda, entregada el 30-11-2026

Seco: `dry_1file_4loops/test_4_loops_dry_(highgain).wav` = el seco original × +9,42 dB exacto
(residuo -136 dBFS RMS), pico -1,06 dBFS, true peak -0,88, sin clip. Renders en
`TG_Mastering/wet_highgain/` (int32, 44,1 kHz, 16 s, retardo 0 muestras respecto del seco, cada
uno con su captura `.bmp`). Ninguno tiene clip: la salida de TG pasaba de 0 dBFS y se bajó con los
faders de salida, una ganancia fija tras todo el proceso que hay que compensar al comparar.

| Render | Ajuste fuera del preset | Pico / TP (dBFS) | Cresta (dB) | Coherencia media (mín) | Compresión golpes vs zonas suaves |
|---|---|---|---|---|---|
| `tg_pump_-5.0_output` | salida -5,0 | -0,92 / -0,91 | 24,0 | 0,894 (0,73) | ≈ 7,3 dB |
| `tg_glue_punch_-5.0_output` | salida -5,0 | -1,59 / -1,34 | 21,4 | 0,958 (0,83) | ≈ 4,0 dB |
| `tg_warm_it_up_-7.5_output` | salida -7,5 | -0,16 / -0,14 | 22,0 | 0,956 (0,86) | ≈ 3,2 dB |
| `tg_limiter_(modern)_hot_in-14_out+7.1` | Factory Default + INPUT -14, LIMITER MODERN, RECOVERY 6, RATIO 100, MIX 100, MAKE UP 0, salida +7,1 | -1,00 / -0,89 | 20,5 | 0,987 (0,97) | ≈ 1,7 dB (el medidor GR marcaba -5 a -8: con RECOVERY 6 la reducción casi no se suelta entre golpes) |

La cresta sube en los cuatro respecto del seco (19,1 dB): los transitorios pasan y el cuerpo se
comprime (el "pump" de §3). La coherencia baja frente a la primera ronda: ahora sí hay acción no
lineal que medir (compresión y armónicos). Siguiente paso: ajustar `compressor`, `limiter` y
`saturation` del rack contra estos cuatro, compensando la ganancia de salida de cada uno.
