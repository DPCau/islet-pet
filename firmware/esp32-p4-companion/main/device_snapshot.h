#ifndef ISLET_DEVICE_SNAPSHOT_H
#define ISLET_DEVICE_SNAPSHOT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef enum {
    ISLET_MOOD_IDLE,
    ISLET_MOOD_WORKING,
    ISLET_MOOD_WAITING,
    ISLET_MOOD_CELEBRATING,
    ISLET_MOOD_FAILED,
} islet_mood_t;

typedef struct {
    uint64_t epoch;
    uint64_t revision;
    uint32_t unread;
    uint16_t active_sessions;
    islet_mood_t mood;
} islet_snapshot_t;

enum { ISLET_SNAPSHOT_ACK_MAX_BYTES = 99 };

/* Parses only v1 state.snapshot; does not inspect or change the link/UI.
 * On failure, out is unchanged. This is not an authentication check.
 */
bool islet_snapshot_decode(const uint8_t *payload, size_t length, islet_snapshot_t *out);

/* Encodes the applied epoch/revision. Returns payload length (no NUL), or
 * zero without writing on invalid identifiers or insufficient capacity.
 */
size_t islet_snapshot_ack(uint64_t epoch, uint64_t revision, uint8_t *out, size_t capacity);

#endif
