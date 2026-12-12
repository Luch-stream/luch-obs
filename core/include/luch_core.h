/* luch-core: a Luch receiver's network side (luch-linux's luch-recv) behind a C ABI, for the OBS source.
 *
 * One luch_core is one receiver on the network: it announces itself (mDNS, `_luch._tcp`), pairs senders with a
 * code, takes one session at a time and hands its picture (access units) and its sound (16-bit PCM at 48 kHz, paced
 * 5 ms each 5 ms) to the callbacks. Timestamps are on CLOCK_MONOTONIC in ns: os_gettime_ns()'s clock on Linux.
 *
 * Callbacks come from the core's own threads, never after luch_core_stop() has returned.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later */
#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* What the receiver is doing, for the source's properties. */
enum luch_state {
	LUCH_STATE_IDLE = 0,    /* waiting for a sender */
	LUCH_STATE_CODE = 1,    /* `sender` wants to pair: `code` ("123 456") is to be typed on it */
	LUCH_STATE_SHOWING = 2, /* `sender` is showing its screen or playing its sound */
};

enum luch_log_level {
	LUCH_LOG_ERROR = 100, /* OBS's LOG_ERROR, LOG_WARNING, LOG_INFO, LOG_DEBUG */
	LUCH_LOG_WARNING = 200,
	LUCH_LOG_INFO = 300,
	LUCH_LOG_DEBUG = 400,
};

/* video_frame's answer for a unit skipped until a key frame. */
#define LUCH_WANTS_KEYFRAME (-2)

struct luch_core_events {
	void *ctx;
	/* A session's picture starts in `codec` ("video/avc", "video/hevc", "video/av01") at about `width` x `height`
	 * (what the sender said). `picture` names it in the calls below: one that comes for an older picture (its close
	 * can come after the next one opened) is to be left alone. Writes the decoder's name into `decoder` (at most
	 * `decoder_len` bytes with the NUL). Returns 0 when it can be decoded. */
	int (*video_open)(void *ctx, uint32_t picture, const char *codec, uint32_t width, uint32_t height,
			  char *decoder, size_t decoder_len);
	/* One access unit (Annex B; a temporal unit for AV1), `keyframe` when it holds an IDR, due at `ts_ns`.
	 * Returns the pictures it put out (0 or more), LUCH_WANTS_KEYFRAME when the decoder skipped it waiting for a
	 * key frame (the sender is then asked for one), or another negative number when the decoder failed. */
	int (*video_frame)(void *ctx, uint32_t picture, const uint8_t *data, size_t len, int keyframe,
			   uint64_t ts_ns);
	/* The picture ended (the session stopped, or the sender went). */
	void (*video_close)(void *ctx, uint32_t picture);
	/* 5 ms of sound: `frames` frames of `channels` interleaved 16-bit samples at 48 kHz, due at `ts_ns`. */
	void (*audio)(void *ctx, const int16_t *pcm, uint32_t frames, uint32_t channels, uint64_t ts_ns);
	/* The state changed; `sender` and `code` are "" when they do not apply. */
	void (*state)(void *ctx, enum luch_state state, const char *sender, const char *code);
	/* A line for the log (may be NULL: then stderr). */
	void (*log)(void *ctx, enum luch_log_level level, const char *msg);
};

struct luch_core_config {
	/* The name senders list ("OBS: Desk camera"); the announcement adds " · Luch". */
	const char *name;
	/* Where this receiver keeps its id, its certificate and the senders paired with it. */
	const char *dir;
	/* The codecs decoded, comma-separated MIME types ("video/avc,video/hevc,video/av01"). */
	const char *codecs;
	/* Those decoded in hardware (the welcome's hw.video), the same way; "" for none. */
	const char *hw_codecs;
	/* The largest picture asked for (the welcome's max). 0: 3840x2160. */
	uint32_t max_width, max_height;
	/* Announce on the network (mDNS); 0 for tests. */
	int announce;
	/* The address listened on: NULL or "" for all of them (IPv4 and IPv6 on the same ports). */
	const char *listen;
	/* The interface announced on: NULL or "" for the automatic choice (LAN interfaces, never Docker's or a VM's
	 * bridge, the default route's first). One that is gone or has no address is as if none was chosen. */
	const char *iface;
};

typedef struct luch_core luch_core;

/* Starts a receiver; NULL when it cannot listen (the reason is logged). */
luch_core *luch_core_start(const struct luch_core_config *config, const struct luch_core_events *events);
/* The TLS (pairing) port and the plain port it listens on. */
uint16_t luch_core_tls_port(const luch_core *core);
uint16_t luch_core_plain_port(const luch_core *core);
/* Stops it: the session ends, the announcement goes, and no callback runs after this returns. */
void luch_core_stop(luch_core *core);

/* Forgets every sender paired with the receiver kept in `dir`; the number forgotten. */
uint32_t luch_core_forget_all(const char *dir);
/* The senders paired with it, one name a line, in a string to free with luch_core_free_string. */
char *luch_core_paired(const char *dir);
/* The interfaces it may be announced on (luch_core_config.iface), one name a line, the default route's first, in a
 * string to free with luch_core_free_string. */
char *luch_core_interfaces(void);
void luch_core_free_string(char *s);

/* "luch-obs-core 0.1.1" */
const char *luch_core_version(void);

#ifdef __cplusplus
}
#endif
