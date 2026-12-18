#include "snapshot_demo.h"

#include <inttypes.h>
#include <stdio.h>

static const struct {
    const char *mood;
    unsigned sessions;
    uint32_t unread;
} samples[] = {
    {"idle", 0, 0},
    {"working", 2, 0},
    {"waiting", 3, 1},
    {"celebrating", 1, 0},
    {"failed", 1, 2},
};

bool islet_snapshot_demo_open(islet_snapshot_demo_t *demo, islet_snapshot_apply_fn apply, void *context)
{
    demo->revision = 1;
    demo->sample = 0;
    return islet_device_rx_open(&demo->receiver, ISLET_FRAME_MIN_VALUE, apply, context);
}

void islet_snapshot_demo_close(islet_snapshot_demo_t *demo)
{
    islet_device_rx_close(&demo->receiver);
    demo->revision = 0;
}

bool islet_snapshot_demo_next(islet_snapshot_demo_t *demo)
{
    if (!demo->revision || demo->revision == UINT64_MAX) {
        return false;
    }
    char payload[192];
    int length = snprintf(payload, sizeof(payload),
                          "{\"v\":1,\"epoch\":1,\"revision\":%" PRIu64 ",\"message\":{\"type\":\"state.snapshot\","
                          "\"data\":{\"mood\":\"%s\",\"activeSessions\":%u,\"unread\":%" PRIu32 "}}}",
                          demo->revision, samples[demo->sample].mood, samples[demo->sample].sessions,
                          samples[demo->sample].unread);
    if (length <= 0 || (size_t)length >= sizeof(payload)) {
        return false;
    }

    const uint8_t count = islet_frame_count((size_t)length, ISLET_FRAME_MIN_VALUE);
    if (!count) {
        return false;
    }
    for (uint8_t index = 0; index < count; ++index) {
        uint8_t value[ISLET_FRAME_MIN_VALUE];
        size_t n = islet_frame_encode((const uint8_t *)payload, (size_t)length, 1, sizeof(value),
                                      index, value, sizeof(value));
        islet_device_ack_t ack;
        islet_device_rx_result_t result = islet_device_rx_push(&demo->receiver, value, n, &ack);
        if (result != (index + 1u == count ? ISLET_DEVICE_RX_ACK : ISLET_DEVICE_RX_MORE)) {
            return false;
        }
    }
    ++demo->revision;
    demo->sample = (demo->sample + 1) % (sizeof(samples) / sizeof(samples[0]));
    return true;
}
