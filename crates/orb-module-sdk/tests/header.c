/* What header.rs compares with Rust: a name and a number on each line. The six functions are here
 * too, so that their prototypes are checked against a definition. */
#include "orb_module.h"

#include <stddef.h>
#include <stdio.h>

static OrbLayout layout;

int32_t orb_abi(void) { return ORB_ABI_VERSION; }
int32_t orb_init(double sample_rate, int32_t max_block) {
    layout.size = (uint32_t)sizeof layout;
    layout.message = ORB_PTR(0);
    if (sample_rate != 44100.0) {
        return ORB_E_SAMPLE_RATE;
    }
    return max_block > 256 ? ORB_E_BLOCK : ORB_OK;
}
int32_t orb_layout(void) { return (int32_t)ORB_PTR(&layout); }
void orb_reset(void) {}
void orb_controls(int64_t changed) { (void)changed; }
int32_t orb_process(int32_t frames) { return frames > 0 ? ORB_OK : ORB_E_INTERNAL; }

#define SHOW(name, value) printf("%s %ld\n", name, (long)(value))
#define LAYOUT(field) SHOW("layout." #field, offsetof(OrbLayout, field))
#define TRANSPORT(field) SHOW("transport." #field, offsetof(OrbTransport, field))

int main(void) {
    SHOW("layout", sizeof(OrbLayout));
    LAYOUT(size);
    LAYOUT(audio_in);
    LAYOUT(audio_out);
    LAYOUT(controls);
    LAYOUT(meters);
    LAYOUT(transport);
    LAYOUT(message);
    LAYOUT(reserved);
    SHOW("transport", sizeof(OrbTransport));
    TRANSPORT(flags);
    TRANSPORT(reserved0);
    TRANSPORT(tempo);
    TRANSPORT(ticks);
    TRANSPORT(reserved1);
    SHOW("abi", orb_abi());
    SHOW("ok", orb_init(44100.0, 32));
    SHOW("sample_rate", orb_init(1.0, 32));
    SHOW("block", orb_init(44100.0, 257));
    SHOW("memory", ORB_E_MEMORY);
    SHOW("internal", orb_process(0));
    SHOW("message", ORB_MESSAGE_BYTES);
    return 0;
}
