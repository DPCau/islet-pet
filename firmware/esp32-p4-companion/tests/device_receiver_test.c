#include "device_receiver.h"

#include <assert.h>
#include <string.h>

#define SNAPSHOT(EPOCH, REVISION, MOOD, ACTIVE, UNREAD) \
    "{\"v\":1,\"epoch\":" EPOCH ",\"revision\":" REVISION ",\"message\":{\"type\":\"state.snapshot\",\"data\":{" \
    "\"mood\":\"" MOOD "\",\"activeSessions\":" ACTIVE ",\"unread\":" UNREAD "}}}"
#define ACK(EPOCH, REVISION) \
    "{\"v\":1,\"epoch\":" EPOCH ",\"revision\":" REVISION ",\"message\":{\"type\":\"state.ack\"}}"

typedef struct {
    unsigned calls;
    bool ready;
    islet_snapshot_t shown;
} screen_t;

static bool apply(void *context, const islet_snapshot_t *snapshot)
{
    screen_t *screen = context;
    ++screen->calls;
    if (!screen->ready) {
        return false;
    }
    screen->shown = *snapshot;
    return true;
}

static void ack_is(const islet_device_ack_t *ack, const char *expected)
{
    assert(ack->length == strlen(expected));
    assert(memcmp(ack->payload, expected, ack->length) == 0);
}

static islet_device_rx_result_t send(islet_device_rx_t *rx, const char *packet, size_t limit, uint32_t id,
                                     islet_device_ack_t *ack)
{
    uint8_t value[ISLET_FRAME_MAX_VALUE];
    size_t length = strlen(packet);
    uint8_t count = islet_frame_count(length, limit);
    assert(count > 0);
    for (uint8_t i = 0; i < count; ++i) {
        size_t n = islet_frame_encode((const uint8_t *)packet, length, id, limit, i, value, sizeof(value));
        assert(n > 0);
        islet_device_rx_result_t result = islet_device_rx_push(rx, value, n, ack);
        if (result != ISLET_DEVICE_RX_ACK) {
            assert(ack->length == 0);
        }
        if (i + 1u == count) {
            return result;
        }
        assert(result == ISLET_DEVICE_RX_MORE);
    }
    return ISLET_DEVICE_RX_MORE; // Unreachable for a nonzero frame count.
}

static void ordered_application_and_retry(void)
{
    islet_device_rx_t rx = {0};
    screen_t screen = {.ready = true};
    islet_device_ack_t ack;
    const size_t limit = 20;
    assert(islet_device_rx_open(&rx, limit, apply, &screen));
    const char *first = SNAPSHOT("18446744073709551615", "9007199254740993", "waiting", "65535", "4294967295");
    const char *next = SNAPSHOT("18446744073709551615", "18446744073709551615", "idle", "0", "0");
    assert(send(&rx, first, limit, 1, &ack) == ISLET_DEVICE_RX_ACK);
    ack_is(&ack, ACK("18446744073709551615", "9007199254740993"));
    assert(screen.calls == 1 && screen.shown.active_sessions == UINT16_MAX && screen.shown.unread == UINT32_MAX);
    assert(send(&rx, first, limit, 2, &ack) == ISLET_DEVICE_RX_ACK);
    assert(screen.calls == 1);
    ack_is(&ack, ACK("18446744073709551615", "9007199254740993"));

    screen.ready = false;
    assert(send(&rx, next, limit, 3, &ack) == ISLET_DEVICE_RX_RETRY);
    assert(screen.calls == 2 && screen.shown.mood == ISLET_MOOD_WAITING);
    assert(send(&rx, first, limit, 4, &ack) == ISLET_DEVICE_RX_REJECTED);
    assert(send(&rx, SNAPSHOT("12", "1", "working", "1", "0"), limit, 5, &ack) == ISLET_DEVICE_RX_REJECTED);
    assert(send(&rx, SNAPSHOT("18446744073709551615", "18446744073709551615", "idle", "0", "1"),
                limit, 6, &ack) == ISLET_DEVICE_RX_REJECTED);
    assert(screen.calls == 2);

    screen.ready = true;
    assert(send(&rx, next, limit, 7, &ack) == ISLET_DEVICE_RX_ACK);
    assert(screen.calls == 3 && screen.shown.revision == UINT64_MAX && screen.shown.mood == ISLET_MOOD_IDLE);
    assert(ack.length == ISLET_SNAPSHOT_ACK_MAX_BYTES);
    ack_is(&ack, ACK("18446744073709551615", "18446744073709551615"));
    assert(send(&rx, first, limit, 8, &ack) == ISLET_DEVICE_RX_REJECTED);
}

static void link_lifecycle(void)
{
    islet_device_rx_t rx = {0};
    screen_t screen = {.ready = true};
    islet_device_ack_t ack = {.length = 9};
    const uint8_t packet[] = SNAPSHOT("1", "99", "working", "1", "1");
    uint8_t first[20], second[20], oversized[21] = {0};
    assert(islet_frame_encode(packet, sizeof(packet) - 1, 1, 20, 0, first, sizeof(first)) == sizeof(first));
    assert(islet_frame_encode(packet, sizeof(packet) - 1, 1, 20, 1, second, sizeof(second)) == sizeof(second));
    assert(islet_device_rx_push(&rx, first, sizeof(first), &ack) == ISLET_DEVICE_RX_REJECTED);
    assert(!ack.length && screen.calls == 0);

    assert(islet_device_rx_open(&rx, 20, apply, &screen));
    assert(send(&rx, ACK("77", "1"), 20, 7, &ack) == ISLET_DEVICE_RX_REJECTED);
    assert(send(&rx, (const char *)packet, 20, 1, &ack) == ISLET_DEVICE_RX_ACK);
    assert(islet_device_rx_push(&rx, first, sizeof(first), &ack) == ISLET_DEVICE_RX_MORE);
    assert(islet_device_rx_push(&rx, oversized, sizeof(oversized), &ack) == ISLET_DEVICE_RX_REJECTED);
    assert(islet_device_rx_push(&rx, second, sizeof(second), &ack) == ISLET_DEVICE_RX_REJECTED);
    assert(islet_device_rx_push(&rx, first, sizeof(first), &ack) == ISLET_DEVICE_RX_MORE);
    islet_device_rx_close(&rx);
    assert(islet_device_rx_push(&rx, second, sizeof(second), &ack) == ISLET_DEVICE_RX_REJECTED);
    assert(islet_device_rx_open(&rx, 512, apply, &screen));
    assert(islet_device_rx_push(&rx, second, sizeof(second), &ack) == ISLET_DEVICE_RX_REJECTED);
    assert(send(&rx, SNAPSHOT("2", "1", "celebrating", "0", "2"), 512, 1, &ack) == ISLET_DEVICE_RX_ACK);
    ack_is(&ack, ACK("2", "1"));
    assert(screen.calls == 2 && screen.shown.epoch == 2 && screen.shown.revision == 1);

    assert(!islet_device_rx_open(&rx, 19, apply, &screen));
    assert(!islet_device_rx_open(&rx, 513, apply, &screen));
    assert(!islet_device_rx_open(&rx, 20, NULL, NULL));
    assert(islet_device_rx_push(&rx, first, sizeof(first), &ack) == ISLET_DEVICE_RX_REJECTED);
    assert(!ack.length && screen.calls == 2);
}

int main(void)
{
    ordered_application_and_retry();
    link_lifecycle();
    return 0;
}
