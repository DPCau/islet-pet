#include "device_frames.h"

#include <assert.h>
#include <string.h>

static void golden_ack(void)
{
    static const uint8_t json[] =
        "{\"v\":1,\"epoch\":18446744073709551615,\"revision\":9007199254740993,\"message\":{\"type\":\"state.ack\"}}";
    // Same fixed wire vector as the desktop test, without a trailing NUL.
    const char *const chunks[] = {
        "{\"v\":1,\"epoch", "\":18446744073", "709551615,\"re", "vision\":90071",
        "99254740993,\"", "message\":{\"ty", "pe\":\"state.ac", "k\"}}",
    };
    islet_frame_rx_t rx = {0};
    uint8_t frame[20];
    uint8_t expected[20] = {0xa1, 0x78, 0x56, 0x34, 0x12, 0, 8};
    size_t n = 0;
    assert(islet_frame_count(sizeof(json) - 1, sizeof(frame)) == 8);
    for (uint8_t i = 0; i < 8; ++i) {
        expected[5] = i;
        size_t len = strlen(chunks[i]);
        memcpy(expected + ISLET_FRAME_HEADER, chunks[i], len);
        n = islet_frame_encode(json, sizeof(json) - 1, UINT32_C(0x12345678),
                               sizeof(frame), i, frame, sizeof(frame));
        assert(n == len + ISLET_FRAME_HEADER);
        assert(memcmp(frame, expected, n) == 0);
        assert(islet_frame_push(&rx, expected, n) == (i == 7 ? ISLET_FRAME_COMPLETE : ISLET_FRAME_MORE));
    }
    assert(rx.length == sizeof(json) - 1 && memcmp(rx.payload, json, rx.length) == 0);
    assert(islet_frame_push(&rx, frame, n) == ISLET_FRAME_OUT_OF_ORDER);
    assert(rx.length == 0);
}

static void round_trip(void)
{
    uint8_t data[ISLET_FRAME_MAX_MESSAGE];
    uint8_t value[ISLET_FRAME_MAX_VALUE];
    islet_frame_rx_t rx = {0};
    for (size_t i = 0; i < sizeof(data); ++i) {
        data[i] = (uint8_t)i;
    }
    const size_t lengths[] = {1, 13, 14, 505, 506, 2047, 2048};
    for (size_t limit = 20; limit <= 512; ++limit) {
        for (size_t i = 0; i < sizeof(lengths) / sizeof(lengths[0]); ++i) {
            const size_t length = lengths[i];
            const uint8_t count = islet_frame_count(length, limit);
            assert(count != 0);
            for (uint8_t index = 0; index < count; ++index) {
                const size_t n = islet_frame_encode(data, length, UINT32_MAX, limit,
                                                    index, value, sizeof(value));
                assert(n > ISLET_FRAME_HEADER && n <= limit);
                assert(islet_frame_push(&rx, value, n) ==
                       (index + 1 == count ? ISLET_FRAME_COMPLETE : ISLET_FRAME_MORE));
            }
            assert(rx.length == length && memcmp(rx.payload, data, length) == 0);
        }
    }
    assert(islet_frame_count(0, 20) == 0);
    assert(islet_frame_count(2049, 20) == 0);
    assert(islet_frame_count(1, 19) == 0);
    assert(islet_frame_count(1, 513) == 0);
    assert(islet_frame_encode(data, 14, 0, 20, 0, value, 20) == 0);
    assert(islet_frame_encode(data, 14, 1, 20, 2, value, 20) == 0);
    assert(islet_frame_encode(data, 14, 1, 20, 0, value, 19) == 0);
}

static void reject_and_recover(void)
{
    uint8_t first[20] = {0xa1, 1, 0, 0, 0, 0, 3};
    uint8_t middle[20] = {0xa1, 1, 0, 0, 0, 1, 3};
    uint8_t last[8] = {0xa1, 1, 0, 0, 0, 2, 3, 42};
    islet_frame_rx_t rx = {0};
    assert(islet_frame_push(&rx, middle, sizeof(middle)) == ISLET_FRAME_OUT_OF_ORDER);
    assert(islet_frame_push(&rx, first, sizeof(first)) == ISLET_FRAME_MORE);
    assert(islet_frame_push(&rx, last, sizeof(last)) == ISLET_FRAME_OUT_OF_ORDER);
    assert(islet_frame_push(&rx, first, sizeof(first)) == ISLET_FRAME_MORE);
    middle[1] = 2;
    assert(islet_frame_push(&rx, middle, sizeof(middle)) == ISLET_FRAME_OUT_OF_ORDER);
    middle[1] = 1;
    assert(islet_frame_push(&rx, first, sizeof(first)) == ISLET_FRAME_MORE);
    assert(islet_frame_push(&rx, middle, 19) == ISLET_FRAME_INVALID);
    assert(islet_frame_push(&rx, middle, sizeof(middle)) == ISLET_FRAME_OUT_OF_ORDER);
    assert(islet_frame_push(&rx, first, sizeof(first)) == ISLET_FRAME_MORE);
    assert(islet_frame_push(&rx, first, sizeof(first)) == ISLET_FRAME_MORE);
    assert(islet_frame_push(&rx, middle, sizeof(middle)) == ISLET_FRAME_MORE);
    assert(islet_frame_push(&rx, last, sizeof(last)) == ISLET_FRAME_COMPLETE);
    assert(rx.length == 27 && rx.payload[26] == 42);

    first[0] = 0;
    assert(islet_frame_push(&rx, first, sizeof(first)) == ISLET_FRAME_INVALID);
    first[0] = 0xa1;
    first[1] = 0;
    assert(islet_frame_push(&rx, first, sizeof(first)) == ISLET_FRAME_INVALID);
    first[1] = 1;
    first[6] = 159;
    assert(islet_frame_push(&rx, first, sizeof(first)) == ISLET_FRAME_INVALID);
    assert(islet_frame_push(&rx, first, 7) == ISLET_FRAME_INVALID);
    const uint8_t too_long[513] = {0xa1, 1, 0, 0, 0, 0, 1};
    assert(islet_frame_push(&rx, too_long, sizeof(too_long)) == ISLET_FRAME_INVALID);

    // A plausible first fragment can still overflow the total on its last frame.
    uint8_t oversized[512] = {0xa1, 1, 0, 0, 0, 0, 5};
    for (uint8_t i = 0; i < 4; ++i) {
        oversized[5] = i;
        assert(islet_frame_push(&rx, oversized, sizeof(oversized)) == ISLET_FRAME_MORE);
    }
    oversized[5] = 4;
    assert(islet_frame_push(&rx, oversized, 36) == ISLET_FRAME_INVALID);
    assert(rx.length == 0);
}

int main(void)
{
    golden_ack();
    round_trip();
    reject_and_recover();
    return 0;
}
