/* Test-only bridge. stdin: u16 LE length, then one Rust frame.
 * stdout: rejected flag, applied flag, ACK frame count (u8 each). If applied, write
 * mood (u8), active sessions (u16 LE), unread (u32 LE). Then write each C
 * ACK frame with its u16 LE length prefix. No hardware access.
 */
#include "device_receiver.h"

#include <stdio.h>
#include <stdlib.h>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

typedef struct {
    bool applied;
    islet_snapshot_t shown;
} screen_t;

static bool apply(void *context, const islet_snapshot_t *snapshot)
{
    screen_t *screen = context;
    screen->shown = *snapshot;
    screen->applied = true;
    return true;
}

static bool write_le(uint32_t number, size_t bytes)
{
    for (size_t i = 0; i < bytes; ++i) {
        if (putchar((int)(number & 0xff)) == EOF) {
            return false;
        }
        number >>= 8;
    }
    return true;
}

int main(int argc, char **argv)
{
    if (argc != 2) {
        return 1;
    }
    char *end;
    unsigned long requested = strtoul(argv[1], &end, 10);
    if (*end || requested < ISLET_FRAME_MIN_VALUE || requested > ISLET_FRAME_MAX_VALUE) {
        return 1;
    }
#ifdef _WIN32
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) {
        return 1;
    }
#endif
    size_t limit = (size_t)requested;
    islet_device_rx_t receiver = {0};
    screen_t screen = {0};
    if (!islet_device_rx_open(&receiver, limit, apply, &screen)) {
        return 1;
    }

    uint32_t ack_id = 1;
    uint8_t frame[ISLET_FRAME_MAX_VALUE];
    for (;;) {
        int lo = getchar();
        if (lo == EOF) {
            return ferror(stdin) ? 1 : 0;
        }
        int hi = getchar();
        if (hi == EOF) {
            return 1;
        }
        size_t length = (size_t)lo | ((size_t)hi << 8);
        if (length > sizeof(frame) || fread(frame, 1, length, stdin) != length) {
            return 1;
        }
        islet_device_ack_t ack;
        screen.applied = false;
        islet_device_rx_result_t result = islet_device_rx_push(&receiver, frame, length, &ack);
        uint8_t count = islet_frame_count(ack.length, limit);
        if (result == ISLET_DEVICE_RX_RETRY || (result == ISLET_DEVICE_RX_ACK) != (count != 0) ||
            putchar(result == ISLET_DEVICE_RX_REJECTED ? 1 : 0) == EOF ||
            putchar(screen.applied ? 1 : 0) == EOF || putchar(count) == EOF) {
            return 1;
        }
        if (screen.applied && (!write_le((uint32_t)screen.shown.mood, 1) ||
            !write_le(screen.shown.active_sessions, 2) || !write_le(screen.shown.unread, 4))) {
            return 1;
        }
        for (uint8_t i = 0; i < count; ++i) {
            size_t n = islet_frame_encode(ack.payload, ack.length, ack_id, limit, i, frame, sizeof(frame));
            if (!n || !write_le((uint32_t)n, 2) || fwrite(frame, 1, n, stdout) != n) {
                return 1;
            }
        }
        if (count && ++ack_id == 0) {
            ack_id = 1;
        }
        if (fflush(stdout) != 0) {
            return 1;
        }
    }
}
