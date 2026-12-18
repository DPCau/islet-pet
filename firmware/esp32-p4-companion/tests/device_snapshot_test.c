#include "device_frames.h"
#include "device_snapshot.h"

#include <assert.h>
#include <string.h>

#define SNAPSHOT_VERSION(VERSION, EPOCH, REVISION, BODY) \
    "{\"v\":" VERSION ",\"epoch\":" EPOCH ",\"revision\":" REVISION ",\"message\":{" \
    "\"type\":\"state.snapshot\",\"data\":{" BODY "}}}"
#define SNAPSHOT(EPOCH, REVISION, BODY) SNAPSHOT_VERSION("1", EPOCH, REVISION, BODY)
#define DATA "\"mood\":\"waiting\",\"activeSessions\":65535,\"unread\":4294967295"

static void round_trip(void)
{
    static const uint8_t snapshot[] = SNAPSHOT("18446744073709551615", "9007199254740993", DATA);
    static const uint8_t ack[] =
        "{\"v\":1,\"epoch\":18446744073709551615,\"revision\":9007199254740993,\"message\":{\"type\":\"state.ack\"}}";
    uint8_t value[20];
    islet_frame_rx_t rx = {0};
    const uint8_t count = islet_frame_count(sizeof(snapshot) - 1, sizeof(value));
    for (uint8_t index = 0; index < count; ++index) {
        size_t len = islet_frame_encode(snapshot, sizeof(snapshot) - 1, 123, sizeof(value), index, value, sizeof(value));
        assert(islet_frame_push(&rx, value, len) == (index + 1 == count ? ISLET_FRAME_COMPLETE : ISLET_FRAME_MORE));
    }
    islet_snapshot_t parsed;
    assert(islet_snapshot_decode(rx.payload, rx.length, &parsed));
    assert(parsed.epoch == UINT64_MAX && parsed.revision == UINT64_C(9007199254740993));
    assert(parsed.active_sessions == UINT16_MAX && parsed.unread == UINT32_MAX && parsed.mood == ISLET_MOOD_WAITING);

    uint8_t output[sizeof(ack)];
    memset(output, 0x5a, sizeof(output));
    assert(islet_snapshot_ack(parsed.epoch, parsed.revision, output, sizeof(ack) - 2) == 0);
    assert(islet_snapshot_ack(0, parsed.revision, output, sizeof(output)) == 0);
    assert(islet_snapshot_ack(parsed.epoch, 0, output, sizeof(output)) == 0);
    for (size_t i = 0; i < sizeof(output); ++i) {
        assert(output[i] == 0x5a);
    }
    assert(islet_snapshot_ack(parsed.epoch, parsed.revision, output, sizeof(ack) - 1) == sizeof(ack) - 1);
    assert(memcmp(output, ack, sizeof(ack) - 1) == 0 && output[sizeof(ack) - 1] == 0x5a);
}

static void unordered_and_escaped(void)
{
    static const uint8_t packet[] =
        "\n { \"message\": {\"data\":{\"unread\":0,\"mood\":\"\\u0069dle\",\"activeSessions\":0},"
        "\"type\":\"state\\u002esnapshot\"},\"revision\":2,\"\\u0065poch\":1,\"v\":1 }\t";
    islet_snapshot_t parsed;
    assert(islet_snapshot_decode(packet, sizeof(packet) - 1, &parsed));
    assert(parsed.epoch == 1 && parsed.revision == 2 && parsed.mood == ISLET_MOOD_IDLE);
    assert(parsed.unread == 0 && parsed.active_sessions == 0);
}

static void rejected_packets(void)
{
    static const char *const invalid[] = {
        "", "[]", "{}", SNAPSHOT_VERSION("2", "1", "1", DATA),
        "{\"v\":1,\"epoch\":1,\"revision\":1,\"message\":{\"type\":\"state.ack\"}}",
        "{\"v\":1,\"epoch\":1,\"revision\":1,\"message\":{\"type\":\"interaction.offer\","
        "\"data\":{\"offerId\":1,\"expiresInMs\":1,\"kind\":{\"type\":\"permission\"}}}}",
        SNAPSHOT("18446744073709551616", "1", DATA), SNAPSHOT("1", "18446744073709551616", DATA),
        SNAPSHOT("0", "1", DATA), SNAPSHOT("1", "0", DATA), SNAPSHOT("01", "1", DATA),
        SNAPSHOT("1e0", "1", DATA), SNAPSHOT("1", "1.0", DATA), SNAPSHOT("\"1\"", "1", DATA),
        SNAPSHOT("-1", "1", DATA), SNAPSHOT("1", "1", DATA) "{}",
        SNAPSHOT("1", "1", DATA ",\"bubble\":\"x\""),
        SNAPSHOT("1", "1", DATA ",\"m\\u006fod\":\"idle\""),
        SNAPSHOT("1,\"epoch\":1", "1", DATA),
        SNAPSHOT("1", "1", DATA ","),
        SNAPSHOT("1", "1", "\"mood\":\"waiting\",\"unread\":0"),
        SNAPSHOT("1", "1", "\"mood\":\"waiting\",\"activeSessions\":65536,\"unread\":0"),
        SNAPSHOT("1", "1", "\"mood\":\"waiting\",\"activeSessions\":0,\"unread\":4294967296"),
        SNAPSHOT("1", "1", "\"mood\":\"idle\\u0000\",\"activeSessions\":0,\"unread\":0"),
        SNAPSHOT("1", "1", "\"mood\":\"\\u00X0\",\"activeSessions\":0,\"unread\":0"),
    };
    islet_snapshot_t parsed = {3, 7, 4, 2, ISLET_MOOD_FAILED};
    for (size_t i = 0; i < sizeof(invalid) / sizeof(invalid[0]); ++i) {
        assert(!islet_snapshot_decode((const uint8_t *)invalid[i], strlen(invalid[i]), &parsed));
        assert(parsed.epoch == 3 && parsed.revision == 7 && parsed.unread == 4 &&
               parsed.active_sessions == 2 && parsed.mood == ISLET_MOOD_FAILED);
    }

    static const uint8_t valid[] = SNAPSHOT("1", "1", DATA);
    assert(!islet_snapshot_decode(valid, sizeof(valid), &parsed)); // A trailing NUL is not JSON whitespace.
    for (size_t i = 0; i < sizeof(valid) - 1; ++i) {
        assert(!islet_snapshot_decode(valid, i, &parsed));
    }
    uint8_t padded[ISLET_FRAME_MAX_MESSAGE + 1];
    memset(padded, ' ', sizeof(padded));
    memcpy(padded, valid, sizeof(valid) - 1);
    assert(islet_snapshot_decode(padded, sizeof(padded) - 1, &parsed));
    assert(!islet_snapshot_decode(padded, sizeof(padded), &parsed));
}

int main(void)
{
    round_trip();
    unordered_and_escaped();
    rejected_packets();
    return 0;
}
