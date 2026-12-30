/* orb_module.h: ABI 1.0 of the modules of OpenRB-338's Master Rack, for C and C++.
 *
 * SPDX-License-Identifier: GPL-3.0-only
 * Copyright (C) 2026 the OpenRB-338 authors. A module built with this file is passed on under
 * the GNU GPL version 3 too, with its source. Its author may charge for it.
 *
 * The contract is docs/third_party_modules.md, section 3, and the module.toml that goes with
 * dsp.wasm is section 4. dsp.wasm imports nothing (no WASI), exports its memory as "memory",
 * and exports the six functions below. With clang:
 *
 *   clang --target=wasm32-unknown-unknown -O2 -nostdlib -Wl,--no-entry -o dsp.wasm module.c
 */
#ifndef ORB_MODULE_H
#define ORB_MODULE_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* What orb_abi returns: major << 16 | minor. */
#define ORB_ABI_VERSION 0x00010000

/* The results of orb_init and orb_process. The module's own are -100 and below. */
#define ORB_OK 0
#define ORB_E_SAMPLE_RATE (-1) /* orb_init: this sample rate is not supported */
#define ORB_E_BLOCK (-2)       /* orb_init: this max_block is not supported */
#define ORB_E_MEMORY (-3)      /* not enough memory */
#define ORB_E_INTERNAL (-4)    /* anything else */

#define ORB_MESSAGE_BYTES 256 /* of the text for errors, its zero included */
#define ORB_TICKS_PER_BEAT 192
#define ORB_PLAYING 1u /* a bit of OrbTransport.flags */

/* A pointer as the layout has it: an offset into the module's memory. */
#define ORB_PTR(p) ((uint32_t)(uintptr_t)(p))

/* What orb_layout points to. Every field but `size` is an ORB_PTR, 0 for what the module does
 * not have, and all but `message` point at a multiple of 8. orb reads it once, after orb_init. */
typedef struct OrbLayout {
    uint32_t size;      /* sizeof(OrbLayout) */
    uint32_t audio_in;  /* double[inputs][2][max_block]: left, then right */
    uint32_t audio_out; /* double[outputs][2][max_block] */
    uint32_t controls;  /* double[controls], in the order of module.toml */
    uint32_t meters;    /* double[meters] */
    uint32_t transport; /* OrbTransport */
    uint32_t message;   /* char[ORB_MESSAGE_BYTES], UTF-8, ended by a zero */
    uint32_t reserved[5]; /* 0 */
} OrbLayout;

/* orb writes it before each orb_process. */
typedef struct OrbTransport {
    uint32_t flags; /* ORB_PLAYING */
    uint32_t reserved0;
    double tempo; /* beats per minute */
    double ticks; /* the song's position at the first frame of the block */
    double reserved1;
} OrbTransport;

#if defined(__wasm__)
#define ORB_EXPORT(name) __attribute__((export_name(#name)))
#else
#define ORB_EXPORT(name)
#endif

/* The module defines these six. */

/* ORB_ABI_VERSION. */
ORB_EXPORT(orb_abi) int32_t orb_abi(void);

/* Prepares everything; the memory cannot grow later. max_block is the most frames orb_process
 * will ever get: every value up to 256 must be taken. ORB_OK, or an error. */
ORB_EXPORT(orb_init) int32_t orb_init(double sample_rate, int32_t max_block);

/* An ORB_PTR to the OrbLayout. After an error of orb_init it is called for the message only. */
ORB_EXPORT(orb_layout) int32_t orb_layout(void);

/* Back to the state right after orb_init. */
ORB_EXPORT(orb_reset) void orb_reset(void);

/* Control values changed: bit k of `changed` is control k. */
ORB_EXPORT(orb_controls) void orb_controls(int64_t changed);

/* One block of 1 to max_block frames. ORB_OK, or an error. */
ORB_EXPORT(orb_process) int32_t orb_process(int32_t frames);

#ifdef __cplusplus
}
#endif

#endif /* ORB_MODULE_H */
