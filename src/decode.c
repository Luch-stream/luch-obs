/* The picture's decoder: FFmpeg, VA-API when there is one, the processor otherwise.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later */
#include "decode.h"

#include <libavcodec/avcodec.h>
#include <libavutil/hwcontext.h>
#include <libavutil/pixdesc.h>
#include <string.h>

struct luch_decoder {
	char mime[32];
	const AVCodec *codec;
	AVCodecContext *ctx;
	AVBufferRef *hw_device;
	enum AVPixelFormat hw_format;
	bool hw;
	bool waiting_key;
	AVPacket *pkt;
	AVFrame *frame;
	AVFrame *sw;
	bool warned_format;
};

static const AVCodec *find_codec(const char *mime, bool hw)
{
	if (strcmp(mime, "video/avc") == 0)
		return avcodec_find_decoder(AV_CODEC_ID_H264);
	if (strcmp(mime, "video/hevc") == 0)
		return avcodec_find_decoder(AV_CODEC_ID_HEVC);
	if (strcmp(mime, "video/av01") == 0) {
		/* FFmpeg's own AV1 decoder decodes only through a GPU: dav1d (or libaom) on the processor. */
		if (hw) {
			const AVCodec *c = avcodec_find_decoder_by_name("av1");
			if (c)
				return c;
		}
		const AVCodec *c = avcodec_find_decoder_by_name("libdav1d");
		return c ? c : avcodec_find_decoder_by_name("libaom-av1");
	}
	return NULL;
}

bool luch_decoder_available(const char *mime)
{
	return find_codec(mime, false) != NULL;
}

static enum AVPixelFormat pick_format(AVCodecContext *ctx, const enum AVPixelFormat *formats)
{
	struct luch_decoder *d = ctx->opaque;
	for (const enum AVPixelFormat *f = formats; *f != AV_PIX_FMT_NONE; f++) {
		if (d->hw && *f == d->hw_format)
			return *f;
	}
	/* No VA-API for this stream: the processor, in the first format offered that is not a GPU's. */
	for (const enum AVPixelFormat *f = formats; *f != AV_PIX_FMT_NONE; f++) {
		const AVPixFmtDescriptor *desc = av_pix_fmt_desc_get(*f);
		if (desc && !(desc->flags & AV_PIX_FMT_FLAG_HWACCEL))
			return *f;
	}
	return AV_PIX_FMT_NONE;
}

static bool open_context(struct luch_decoder *d, bool hw)
{
	if (d->ctx)
		avcodec_free_context(&d->ctx);
	d->hw = false;
	d->codec = find_codec(d->mime, hw);
	if (!d->codec)
		return false;
	d->ctx = avcodec_alloc_context3(d->codec);
	if (!d->ctx)
		return false;
	d->ctx->opaque = d;
	/* No picture held back: no frame threads (each adds a picture of delay), slices in parallel instead. */
	d->ctx->flags |= AV_CODEC_FLAG_LOW_DELAY;
	d->ctx->thread_type = FF_THREAD_SLICE;
	d->ctx->thread_count = 0;
	if (hw) {
		if (!d->hw_device &&
		    av_hwdevice_ctx_create(&d->hw_device, AV_HWDEVICE_TYPE_VAAPI, NULL, NULL, 0) < 0)
			d->hw_device = NULL;
		if (d->hw_device) {
			for (int i = 0;; i++) {
				const AVCodecHWConfig *c = avcodec_get_hw_config(d->codec, i);
				if (!c)
					break;
				if ((c->methods & AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX) &&
				    c->device_type == AV_HWDEVICE_TYPE_VAAPI) {
					d->hw_format = c->pix_fmt;
					d->hw = true;
					break;
				}
			}
		}
		if (!d->hw) {
			/* No VA-API for it: FFmpeg's own AV1 decoder would decode nothing, so the processor's is opened
			 * instead, by the caller. */
			avcodec_free_context(&d->ctx);
			return false;
		}
		d->ctx->hw_device_ctx = av_buffer_ref(d->hw_device);
		d->ctx->get_format = pick_format;
	}
	if (avcodec_open2(d->ctx, d->codec, NULL) < 0) {
		avcodec_free_context(&d->ctx);
		d->hw = false;
		return false;
	}
	d->waiting_key = true;
	return true;
}

struct luch_decoder *luch_decoder_open(const char *mime, bool hw, char *name, size_t name_len)
{
	struct luch_decoder *d = bzalloc(sizeof(*d));
	snprintf(d->mime, sizeof(d->mime), "%s", mime);
	d->pkt = av_packet_alloc();
	d->frame = av_frame_alloc();
	d->sw = av_frame_alloc();
	bool ok = (hw && open_context(d, true)) || open_context(d, false);
	if (!ok) {
		luch_decoder_close(d);
		return NULL;
	}
	if (name && name_len)
		snprintf(name, name_len, "%s%s", d->codec->name, d->hw ? " (VA-API)" : "");
	blog(LOG_INFO, "[luch-obs] %s decoded by %s%s", mime, d->codec->name, d->hw ? " on the GPU (VA-API)" : "");
	return d;
}

static enum video_format obs_format(int f)
{
	switch (f) {
	case AV_PIX_FMT_YUV420P:
	case AV_PIX_FMT_YUVJ420P:
		return VIDEO_FORMAT_I420;
	case AV_PIX_FMT_NV12:
		return VIDEO_FORMAT_NV12;
	case AV_PIX_FMT_YUV422P:
	case AV_PIX_FMT_YUVJ422P:
		return VIDEO_FORMAT_I422;
	case AV_PIX_FMT_YUV444P:
	case AV_PIX_FMT_YUVJ444P:
		return VIDEO_FORMAT_I444;
	case AV_PIX_FMT_P010LE:
		return VIDEO_FORMAT_P010;
	case AV_PIX_FMT_YUV420P10LE:
		return VIDEO_FORMAT_I010;
	default:
		return VIDEO_FORMAT_NONE;
	}
}

static enum video_colorspace obs_colorspace(const AVFrame *f)
{
	if (f->colorspace == AVCOL_SPC_BT2020_NCL || f->colorspace == AVCOL_SPC_BT2020_CL) {
		if (f->color_trc == AVCOL_TRC_SMPTE2084)
			return VIDEO_CS_2100_PQ;
		if (f->color_trc == AVCOL_TRC_ARIB_STD_B67)
			return VIDEO_CS_2100_HLG;
		return VIDEO_CS_709;
	}
	if (f->colorspace == AVCOL_SPC_BT709)
		return VIDEO_CS_709;
	if (f->colorspace == AVCOL_SPC_UNSPECIFIED)
		return f->height >= 720 ? VIDEO_CS_709 : VIDEO_CS_601;
	return VIDEO_CS_601;
}

/* One decoded picture to OBS: true when it went. */
static bool output(struct luch_decoder *d, const AVFrame *f, uint64_t ts, obs_source_t *source)
{
	enum video_format format = obs_format(f->format);
	if (format == VIDEO_FORMAT_NONE) {
		if (!d->warned_format) {
			blog(LOG_WARNING, "[luch-obs] pictures in %s cannot be shown yet",
			     av_get_pix_fmt_name(f->format));
			d->warned_format = true;
		}
		return false;
	}
	struct obs_source_frame frame = {0};
	for (int i = 0; i < MAX_AV_PLANES && i < AV_NUM_DATA_POINTERS; i++) {
		frame.data[i] = f->data[i];
		frame.linesize[i] = f->linesize[i] < 0 ? 0 : (uint32_t)f->linesize[i];
	}
	frame.width = (uint32_t)f->width;
	frame.height = (uint32_t)f->height;
	frame.format = format;
	frame.timestamp = ts;
	frame.trc = f->color_trc == AVCOL_TRC_SMPTE2084	  ? VIDEO_TRC_PQ
		    : f->color_trc == AVCOL_TRC_ARIB_STD_B67 ? VIDEO_TRC_HLG
							     : VIDEO_TRC_DEFAULT;
	bool full = f->color_range == AVCOL_RANGE_JPEG || f->format == AV_PIX_FMT_YUVJ420P ||
		    f->format == AV_PIX_FMT_YUVJ422P || f->format == AV_PIX_FMT_YUVJ444P;
	frame.full_range = full;
	video_format_get_parameters_for_format(obs_colorspace(f), full ? VIDEO_RANGE_FULL : VIDEO_RANGE_PARTIAL,
					       format, frame.color_matrix, frame.color_range_min,
					       frame.color_range_max);
	obs_source_output_video(source, &frame);
	return true;
}

int luch_decoder_push(struct luch_decoder *d, const uint8_t *data, size_t len, bool keyframe, uint64_t ts_ns,
		      obs_source_t *source)
{
	if (!d || !d->ctx)
		return -1;
	if (d->waiting_key && !keyframe)
		return LUCH_DECODER_WANTS_KEY;
	d->waiting_key = false;
	av_packet_unref(d->pkt);
	if (av_new_packet(d->pkt, (int)len) < 0)
		return -1;
	memcpy(d->pkt->data, data, len);
	d->pkt->pts = (int64_t)ts_ns;
	if (keyframe)
		d->pkt->flags |= AV_PKT_FLAG_KEY;
	int ret = avcodec_send_packet(d->ctx, d->pkt);
	if (ret < 0 && ret != AVERROR(EAGAIN)) {
		if (d->hw) {
			/* The GPU would not take it: the processor from the next key frame on. */
			blog(LOG_WARNING, "[luch-obs] VA-API failed on %s, decoding on the processor", d->mime);
			open_context(d, false);
		}
		return -1;
	}
	int shown = 0;
	bool failed = false;
	for (;;) {
		ret = avcodec_receive_frame(d->ctx, d->frame);
		if (ret == AVERROR(EAGAIN) || ret == AVERROR_EOF)
			break;
		if (ret < 0) {
			failed = true;
			break;
		}
		const AVFrame *pic = d->frame;
		if (d->hw && d->frame->format == d->hw_format) {
			av_frame_unref(d->sw);
			if (av_hwframe_transfer_data(d->sw, d->frame, 0) < 0) {
				av_frame_unref(d->frame);
				blog(LOG_WARNING, "[luch-obs] VA-API pictures cannot be read back, decoding on the processor");
				open_context(d, false);
				return -1;
			}
			av_frame_copy_props(d->sw, d->frame);
			pic = d->sw;
		}
		uint64_t ts = d->frame->pts != AV_NOPTS_VALUE ? (uint64_t)d->frame->pts : ts_ns;
		if (output(d, pic, ts, source))
			shown++;
		av_frame_unref(d->frame);
	}
	return failed && shown == 0 ? -1 : shown;
}

void luch_decoder_close(struct luch_decoder *d)
{
	if (!d)
		return;
	if (d->ctx)
		avcodec_free_context(&d->ctx);
	av_buffer_unref(&d->hw_device);
	av_packet_free(&d->pkt);
	av_frame_free(&d->frame);
	av_frame_free(&d->sw);
	bfree(d);
}
