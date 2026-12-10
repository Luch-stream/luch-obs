/* The picture's decoder: FFmpeg (libavcodec), on the GPU through VA-API when there is one, each picture handed
 * to OBS as soon as it is decoded.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later */
#pragma once

#include <obs-module.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

struct luch_decoder;

/* Whether this FFmpeg decodes `mime` ("video/avc", "video/hevc", "video/av01") on the processor. */
bool luch_decoder_available(const char *mime);

/* A decoder for `mime`; `hw`: try VA-API first. Its name goes into `name`. NULL when there is none. */
struct luch_decoder *luch_decoder_open(const char *mime, bool hw, char *name, size_t name_len);

/* Returned for a unit skipped while the decoder waits for a key frame (at the start, or after it went from the GPU
 * to the processor mid-stream): the sender is then asked for one. */
#define LUCH_DECODER_WANTS_KEY (-2)

/* One access unit due at `ts_ns`: the pictures put out to `source` (0 or more), -1 when it did not decode, or
 * LUCH_DECODER_WANTS_KEY when it was skipped for want of a key frame. */
int luch_decoder_push(struct luch_decoder *d, const uint8_t *data, size_t len, bool keyframe, uint64_t ts_ns,
		      obs_source_t *source);

void luch_decoder_close(struct luch_decoder *d);
