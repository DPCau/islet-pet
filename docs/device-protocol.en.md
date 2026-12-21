# Islet Pet companion device protocol

[简体中文](device-protocol.md) · **English** · [繁體中文](device-protocol.zh-TW.md) · [日本語](device-protocol.ja.md)

[Home](../README.en.md)

v1 synchronizes pet state, active sessions and unread count through desktop DeviceManager. v2 uses TLS for pet assets and pending items; v3 adds eight sources, host preflight, filters and countdowns. Settings → Devices explicitly scans/selects/connects one device. P4 firmware provides GATT, fragment reception and ACK indication. v1 pairing, protected subscription, snapshot application and reconnect were validated on macOS and Waveshare ESP32-P4-WIFI6-Touch-LCD-4.3. See the [firmware guide](../firmware/esp32-p4-companion/README.en.md) for validation steps.

## GATT

Service UUID: `8ab13ae0-cb61-4d17-a3e1-3204e5c6ea45`; desktop write with response: `8ab13ae1-cb61-4d17-a3e1-3204e5c6ea45`; device indication: `8ab13ae2-cb61-4d17-a3e1-3204e5c6ea45`. Advertising contains service UUID, scan response name Islet Pet. Discoveries are unverified. First connection must be explicit; saved v2 trust allows automatic reconnect with fingerprint verification.

Require a unique service, unique WRITE characteristic and unique INDICATE characteristic, then subscribe. P4 requires encrypted LE Secure Connections with MITM on writes and indication CCCD, and requests bonding. The six-digit pairing code is shown on the board and entered in desktop OS dialog. v1 can then reach DeviceManager; v2 requires additional identity checks. Only one desktop at a time; disconnect before switching.

## v1 · Fragmentation and state

UTF-8 JSON messages up to 2048 bytes. Characteristic value limit is min(ATT MTU−3, 512), minimum 20 bytes. Header is 7 bytes:

| Offset | Content |
| --- | --- |
| 0 | Frame version 0xa1 |
| 1–4 | Nonzero transfer ID, u32 little-endian |
| 5 | Zero-based fragment index |
| 6 | Total fragments |
| 7 onward | Payload, at least 1 byte, last may be shorter |

Transmit all fragments of one message in order per direction. Non-final fragments of multi-frame messages have equal length, at least 20 bytes with header; last no longer than first. Max 158 fragments. First fragment resets assembly. Enforce negotiated limits, short frames need not fill the maximum. Invalid/out-of-order or disconnect clears partial state; desktop discards invalid sync link. UUID, link state and fragment checks are not identity proof; unverified links must not reach DeviceManager.

### Messages and synchronization

Envelope v, epoch, revision, message. v=1; epoch/revision are nonzero u64 JSON integers encoded as decimal, no quotes, fractions or exponents. Preserve full 64-bit precision; reject duplicate/unknown fields. Envelope, message and nested values must be named JSON objects, not positional arrays. message contains type and type-specific data; omitted fields cannot be null.

| Direction | type | data |
| --- | --- | --- |
| Desktop → device | state.snapshot | mood: idle, working, waiting, celebrating or failed; activeSessions:u16, unread:u32 |
| Device → desktop | state.ack | Omit; echo snapshot epoch and revision in envelope |
| Desktop → device | interaction.offer | nonzero offerId:u32, expiresInMs (1–120000), kind object; kind.type attention/permission/question; question carries optionCount (1–8) |
| Device → desktop | interaction.answer | offerId, choice object; choice.type confirm/dismiss/allow_once/deny/select; select carries zero-based index |

Desktop generates a fresh epoch per connection and sends full current snapshot. Revision grows when visible state changes. Device ACKs after applying and may ACK repeated revision. Desktop retries every second until matching ACK/disconnect, writing only to verified links. Offline receiver accepts epoch of first valid snapshot in verified connection; rejects different epoch, older revision, or altered same revision. ACK only on successful callback; duplicate does not rerun callback. Disconnect clears receiver and stale queued fragments. Receiver itself does not authenticate.

v1 interaction is tested only over memory/local calls, not BLE. Offer only after current snapshot ACK; at most one pending. dismiss works for all, confirm for attention, allow_once/deny for permission, select for valid question option. Match connection, revision and offer ID before desktop deadline. Successful answer removes offer; state change, expiry or disconnect invalidates it.

### Cross-language test vectors

Offline Rust DeviceManager and C receiver exchange actual fragments via memory and subprocess pipes. Coverage: 20/512-byte limits, ACK loss/retry, changes/reconnect, rejection of positional arrays, escaped duplicate fields and illegal numbers, then acceptance of valid shuffled JSON. No BLE/display access. The snapshot covers two integers outside IEEE 754 safe precision; C reassembles it and encodes the matching ACK.

```json
{"v":1,"epoch":18446744073709551615,"revision":9007199254740993,"message":{"type":"state.snapshot","data":{"mood":"waiting","activeSessions":65535,"unread":4294967295}}}
```

At 20-byte value limit, transfer ID 0x12345678, ACK has 8 frames. Header a1 78 56 34 12 ii 08, ii=00..07; first 7 carry 13 bytes each, last carries k"}}. No newline or NUL.

```json
{"v":1,"epoch":18446744073709551615,"revision":9007199254740993,"message":{"type":"state.ack"}}
```

## v2 · Trusted companion

Same GATT plus capability characteristic 8ab13ae3-cb61-4d17-a3e1-3204e5c6ea45. On cached old characteristic table, desktop sends byte 0xa3 after subscription; firmware replies [0xa3, 2]. Desktop with saved v2 trust rejects v1 reconnect.

GATT values beginning 0xa2 carry TLS bytes. TLS 1.3 proves private-key possession on both ends; first session displays the same derived six-digit confirmation code. After bilateral confirmation save SHA-256 peer certificate fingerprints and verify on reconnect. Device code is distinct from Bluetooth pairing code. Explicit disconnect disables automatic reconnect until manual connection; if untrusted offline, remove trust on the other end before reconnecting.

TLS messages: type u8, length little-endian u16, body up to 16384 bytes.

| Type | Content |
| --- | --- |
| 1,2,4 | Trust, ready, untrust |
| 3 | Lock flag, pet state, reduced motion, working/pending counts per platform |
| 10–14,16 | Asset SHA-256, total length, resume offset, CRC32 blocks, completion ACK/retry hint |
| 20–23 | Pending list/details/selection preview, submit confirmation and result |
| 24,25 | Device disconnect, heartbeat |

v2 has seven slots; Gemini CLI counts go into generic, desktop retains its host ID. Requests/replies use connection-local IDs. List assigns temporary tokens; submission needs current preview confirmation ID. Desktop rechecks connection, identity, expiry and selections. Native notifications only support viewing/opening the source app. On macOS lock clear pending UI and request state, keep idle pet. Pending sync and computer handoff currently macOS. Question/option/reason/pet name are desktop-rendered compressed bitmaps.

## v3 · Eight sources and preflight

Same GATT, probe 0xa3 → [0xa3, 2], mutual TLS 1.3 and header. Only ALPN islet-companion/3 enables v3. No ALPN falls back to v2, omitting new fields and types 26/27. Handshake/identity failure terminates. Unspecified integer widths are one byte, multi-byte little-endian. Types 20–23,26,27 begin with nonce:u32; device uses nonzero request nonce, synchronous response echoes it, stale nonce ignored. Async nonce 0.

| Type/direction | Body (nonce omitted for pending and preflight) |
| --- | --- |
| 3 desktop → board | locked, mood, reduced, then working,pending per source; 19 bytes v3, 17 v2 |
| 26 board → desktop | refresh 0 open, 1 explicit refresh |
| 27 desktop → board | eight mode,flags,issue triples, 28 bytes with nonce |
| 20 board → desktop | list 0,orientation,page,filter; detail 1,orientation,token:u32,question,page |
| 21 desktop → board | list 0,count,more then token:u32,remainingMs:u32 per item and page bitmap; max 5 |
| 21 desktop → board | detail 1,token:u32,kind,questionCount,question,optionCount,multi,custom,remainingMs:u32 and bitmap |
| 21 desktop → board | preview 2,token:u32,review:u32,remainingMs:u32 and bitmap |
| 22 board → desktop | v2 action,token:u32 and action fields below |
| 23 desktop → board | sync code; async code,token:u32; list-change code=12 only |

Sources 0–7: claude_code, codex, workbuddy, workbuddy_cli, antigravity, dsh, generic, gemini. Count max 255. On lock send idle and zero counts, clear interaction/preflight cache. filter = source ID or 255 all.

### Host preflight

Read-only on demand; one concurrent per link. Normal query may reuse result within 5 s, refresh within 1 s. Only fixed codes sent; paths, commands, tokens, raw errors remain on PC.

| Field | Encoding |
| --- | --- |
| mode | 0 not detected, 1 not integrated, 2 notify only, 3 per-request interaction, 4 bridge plugin, 5 config issue, 6 on request |
| flags | bitmask 1 answer, 2 approval, 4 pre-tool confirm, 8 Codex app-server enabled, 16 needs review |
| issue | 0 none, 1 hook disabled, 2 plugin disabled, 3 unreadable, 4 malformed, 5 unwritable, 6 check config/path, 7 ingress error, 8 old version, 9 verify trust in Codex /hooks |

Capabilities reflect current configuration. Codex proxy switch independent of hooks, only affects proxy sessions. Actual pending kind: 0 notify, 1 question, 2 one-time permission.

### Pending and confirmation

Pages/questions/options zero-based. Orientation 0 portrait, 1 landscape. Bitmap begins width:u16,height:u16,more, followed by zlib monochrome rows, high bit first. List sorted by expiry ascending. Board counts down remainingMs; desktop deadline authoritative. v2 omits filter and remainingMs.

Type 22 action 0 opens source, no extra fields; 1 handoff to desktop with question index and selections; 2 preview with orientation/page/selections. Each question selection u16 bitmask; max 16 questions and 16 options per question. Permission only 1 allow once or 2 deny. Action 3 only current review:u32. Desktop checks identity/source/options/review; cancelled, expired or duplicate cannot create a new reply.

Type 23 codes 1–8: opened app, continue on PC, submitted awaiting host, submitted, host confirmed, failed, return to original terminal, ended. v3 adds 9 cancelled, 10 expired, 11 handled on PC, 12 list changed. Match async token; 12 refreshes current list only. Host confirms delivery, not execution.

## v4 · Offline BLE OTA scaffold

Same GATT, probe and mutual TLS; ALPN islet-companion/4 enables v4. Order v4 → v3 → no ALPN v2. Supports all v3 messages plus firmware types 40–46. Unspecified integers u8; multi-byte little-endian. Logical blocks 2048 bytes except final; SHA-256 for block and full package. Checkpoint every 4096 bytes or completion.

| Type | Direction | Body |
| --- | --- | --- |
| 40 query | Desktop → board | `request:u8` |
| 41 start | Desktop → board | `schema:u8, reserved:u8, version_code:u32, package_size:u32, board_model[16], layout[16], version[32], package_digest[32]`，106 bytes，`schema=1`、`reserved=0`，no request ID, reply echoes 0 |
| 42 block | Desktop → board | `request:u8, block_index:u16, block_digest[32], data:1..2048`，max 2083 bytes |
| 43 confirm | Desktop → board | `request:u8, confirmed_bytes:u32` |
| 44 complete | Desktop → board | `request:u8, package_digest[32]` |
| 45 cancel | Desktop → board | `request:u8` |
| 46 result | Board → desktop | `result:u8, request:u8, ...` |

Result codes：`0 ok / 1 invalid / 2 failed / 3 unknown / 4 busy`。Reply body：

```text
40 query     -> [0, request, state:u8, confirmed_bytes:u32]
41 start     -> [0, 0, state:u8, confirmed_bytes:u32]
42 block     -> [0, request, confirmed_bytes:u32]
43 confirm   -> [0, request, confirmed_bytes:u32]
44 complete  -> [0, request, state:u8]
45 cancel    -> [0, request]
Other/unknown    -> [3, request]
```


Invalid field/length on known type returns invalid; unknown type returns unknown. Host test state machine idle → receiving → ready → activating → done. Disconnect pauses at saved checkpoint, or idle without checkpoint. Resume matches metadata and test callback verifies confirmed prefix; failure clears checkpoint. Package verification and activation blockers are also simulated callbacks.

Board accepts 40–45 only after mutual confirmation in v4; other sessions or inbound 46 end the secure session. Board currently supports query and rejects actual updates at start. Desktop Device connection offers an offline simulation storing simulated confirmed version in app data. Real signature verification, flash writing, partition migration and rollback are not implemented.
